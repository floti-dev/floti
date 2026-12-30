//! An engine's process: a program that has a model in it, and the frames that
//! go to it and come back ([`Frames`]). There is one for the speech model
//! (`crates/speech-engine`) and one for the language model
//! (`crates/cleanup-engine`).
//!
//! Each is a program of its own, so that the memory the model takes goes with
//! it, and a crash of it takes nothing else along.

use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

use floti_speech_engine::{FromEngine, ToEngine};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::mpsc::{Receiver, Sender, channel};

use crate::platform::process_tree::{self, Ending, ProcessTree};

/// The most frames that wait for the engine to read them, and the most it said
/// that wait to be heard. Each is [`floti_speech_engine::MOST_BYTES`] at most;
/// sound beyond them waits in its text, and an engine that says more waits.
const QUEUE: usize = 4;

/// What the host and an engine say to each other.
pub trait Frames: Send + 'static {
    type To: Send + 'static;
    type From: Send + 'static;
    /// What the log calls the engine.
    const NAME: &'static str;

    fn write(frame: &Self::To, to: &mut impl io::Write) -> io::Result<()>;
    fn read(from: &mut impl io::Read) -> io::Result<Option<Self::From>>;
    /// What an engine that could not be started says.
    fn unstarted(err: &io::Error) -> Self::From;
}

/// The speech engine's.
pub struct Speaking;

impl Frames for Speaking {
    type To = ToEngine;
    type From = FromEngine;
    const NAME: &'static str = "speech engine";

    fn write(frame: &ToEngine, to: &mut impl io::Write) -> io::Result<()> {
        frame.write(to)
    }

    fn read(from: &mut impl io::Read) -> io::Result<Option<FromEngine>> {
        FromEngine::read(from)
    }

    fn unstarted(err: &io::Error) -> FromEngine {
        FromEngine::Failed(format!("Speech dictation could not be started: {err}."))
    }
}

/// What can start an engine. The host's is [`Program`]; tests fake it.
pub trait Engines<F: Frames = Speaking>: Send + Sync {
    /// Starts one and answers at once, before it runs. One that cannot be
    /// started says why as an engine that cannot load its model does.
    fn start(&self) -> Running<F>;
}

/// What an engine does.
pub enum Next<F: Frames = Speaking> {
    Said(F::From),
    /// It takes another frame.
    Room,
    Exited,
}

/// A started engine. Dropped, it is ended.
pub struct Running<F: Frames = Speaking> {
    to: Sender<F::To>,
    said: Receiver<F::From>,
    end: Option<Box<dyn FnOnce() + Send>>,
}

impl<F: Frames> Running<F> {
    /// One that is sent what goes to `to`, answers on `said`, which closes
    /// once it has exited, and is ended with `end`.
    pub fn new(
        to: Sender<F::To>,
        said: Receiver<F::From>,
        end: impl FnOnce() + Send + 'static,
    ) -> Self {
        Self {
            to,
            said,
            end: Some(Box::new(end)),
        }
    }

    /// Sends `frame`, or gives it back when it has not read enough of what was
    /// sent before, or reads no more.
    pub fn send(&self, frame: F::To) -> Result<(), F::To> {
        self.to.try_send(frame).map_err(|err| match err {
            TrySendError::Full(frame) | TrySendError::Closed(frame) => frame,
        })
    }

    /// What happens next with it. With `waiting`, that it takes another frame
    /// is told too. Nothing is lost when the answer is not waited for.
    pub async fn next(&mut self, waiting: bool) -> Next<F> {
        // One that reads no more never has room, and is heard of by its exit.
        let waiting = waiting && !self.to.is_closed();
        tokio::select! {
            said = self.said.recv() => said.map_or(Next::Exited, Next::Said),
            Ok(_) = self.to.reserve(), if waiting => Next::Room,
        }
    }

    /// Ends it, and answers once it has exited.
    pub async fn ended(mut self) {
        self.end_now();
        while self.said.recv().await.is_some() {}
    }

    fn end_now(&mut self) {
        if let Some(end) = self.end.take() {
            end();
        }
    }
}

impl<F: Frames> Drop for Running<F> {
    fn drop(&mut self) {
        self.end_now();
    }
}

/// An engine as a program, which runs in the folder it is in.
pub struct Program {
    pub program: PathBuf,
    /// Its arguments, which say where its model is.
    pub given: Vec<PathBuf>,
}

impl<F: Frames> Engines<F> for Program {
    fn start(&self) -> Running<F> {
        let (to, orders) = channel(QUEUE);
        let (tell, said) = channel(QUEUE);
        let process = Arc::new(Process::default());
        let ending = Arc::clone(&process);
        let program = self.program.clone();
        let given = self.given.clone();
        // Starting it, reading it and waiting for it all block.
        std::thread::spawn(move || {
            if let Err(err) = run::<F>(&program, &given, orders, &tell, &process) {
                log_line!("floti host: the {} could not be started: {err}", F::NAME);
                let _ = tell.blocking_send(F::unstarted(&err));
            }
        });
        Running::new(to, said, move || {
            // Ending a tree waits for the OS.
            std::thread::spawn(move || {
                ending.end();
            });
        })
    }
}

/// The engine's process while it runs.
#[derive(Default)]
struct Process(Mutex<State>);

#[derive(Default)]
struct State {
    pid: Option<u32>,
    /// It is not wanted any more, started or not.
    over: bool,
}

impl Process {
    /// Ends it, and answers whether this is what ended it. Only the first
    /// does: after that its id may be another process's.
    fn end(&self) -> bool {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if std::mem::replace(&mut state.over, true) {
            return false;
        }
        if let Some(pid) = state.pid {
            // A tree that has already ended is not an error, and one the OS
            // would not end leaves nothing else to try.
            let _ = process_tree::Native.end_tree(pid, Ending::Forced);
        }
        true
    }
}

/// Runs the engine until it exits, on this thread.
fn run<F: Frames>(
    program: &Path,
    given: &[PathBuf],
    orders: Receiver<F::To>,
    tell: &Sender<F::From>,
    process: &Process,
) -> std::io::Result<()> {
    let folder = program.parent().unwrap_or(program);
    let mut command = Command::new(program);
    command
        .args(given)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Whatever a library in it prints is kept nowhere: it has heard what
        // the user said.
        .stderr(Stdio::null());
    process_tree::Native.prepare_root(&mut command);
    let mut child = {
        let mut state = process.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.over {
            return Ok(());
        }
        let child = command.spawn()?;
        state.pid = Some(child.id());
        process_tree::Native.tie_tree(child.id());
        child
    };
    if let Some(input) = child.stdin.take() {
        std::thread::spawn(move || write::<F>(orders, input));
    }
    if let Some(output) = child.stdout.take() {
        let mut output = BufReader::new(output);
        loop {
            match F::read(&mut output) {
                Ok(Some(frame)) => {
                    let _ = tell.blocking_send(frame);
                }
                Ok(None) => break,
                Err(err) => {
                    log_line!("floti host: the {} could not be understood: {err}", F::NAME);
                    break;
                }
            }
        }
    }
    // It has nothing more to say; one that runs on is ended.
    let by_itself = process.end();
    let status = child.wait();
    process_tree::Native.untie_tree(child.id());
    if by_itself && let Ok(status) = status {
        log_line!("floti host: the {} ended by itself: {status}", F::NAME);
    }
    Ok(())
}

/// Writes what goes to the engine until nobody sends any more, which closes
/// its input, or it stops reading.
fn write<F: Frames>(mut orders: Receiver<F::To>, input: ChildStdin) {
    let mut input = BufWriter::new(input);
    while let Some(frame) = orders.blocking_recv() {
        if F::write(&frame, &mut input).is_err() {
            return;
        }
    }
}
