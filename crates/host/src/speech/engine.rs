//! The engine's process: the program that has the speech model in it, and
//! the frames that go to it and come back (`crates/speech-engine`).
//!
//! It is a program of its own, so that the memory the model takes goes with
//! it, and a crash of it takes nothing else along.

use std::io::{BufReader, BufWriter};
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

/// What can start an engine. The host's is [`Program`]; tests fake it.
pub trait Engines: Send + Sync {
    /// Starts one and answers at once, before it runs. One that cannot be
    /// started says why as an engine that cannot load its model does.
    fn start(&self) -> Running;
}

/// What an engine does.
pub enum Next {
    Said(FromEngine),
    /// It takes another frame.
    Room,
    Exited,
}

/// A started engine. Dropped, it is ended.
pub struct Running {
    to: Sender<ToEngine>,
    said: Receiver<FromEngine>,
    end: Option<Box<dyn FnOnce() + Send>>,
}

impl Running {
    /// One that is sent what goes to `to`, answers on `said`, which closes
    /// once it has exited, and is ended with `end`.
    pub fn new(
        to: Sender<ToEngine>,
        said: Receiver<FromEngine>,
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
    pub fn send(&self, frame: ToEngine) -> Result<(), ToEngine> {
        self.to.try_send(frame).map_err(|err| match err {
            TrySendError::Full(frame) | TrySendError::Closed(frame) => frame,
        })
    }

    /// What happens next with it. With `waiting`, that it takes another frame
    /// is told too. Nothing is lost when the answer is not waited for.
    pub async fn next(&mut self, waiting: bool) -> Next {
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

impl Drop for Running {
    fn drop(&mut self) {
        self.end_now();
    }
}

/// The engine as a program: `program`, given the folder it is in, where the
/// model's files are too.
pub struct Program {
    pub program: PathBuf,
}

impl Engines for Program {
    fn start(&self) -> Running {
        let (to, orders) = channel(QUEUE);
        let (tell, said) = channel(QUEUE);
        let process = Arc::new(Process::default());
        let ending = Arc::clone(&process);
        let program = self.program.clone();
        // Starting it, reading it and waiting for it all block.
        std::thread::spawn(move || {
            if let Err(err) = run(&program, orders, &tell, &process) {
                log_line!("floti host: the speech engine could not be started: {err}");
                let _ = tell.blocking_send(FromEngine::Failed(format!(
                    "Speech dictation could not be started: {err}."
                )));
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
fn run(
    program: &Path,
    orders: Receiver<ToEngine>,
    tell: &Sender<FromEngine>,
    process: &Process,
) -> std::io::Result<()> {
    let folder = program.parent().unwrap_or(program);
    let mut command = Command::new(program);
    command
        .arg(folder)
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
        std::thread::spawn(move || write(orders, input));
    }
    if let Some(output) = child.stdout.take() {
        let mut output = BufReader::new(output);
        loop {
            match FromEngine::read(&mut output) {
                Ok(Some(frame)) => {
                    let _ = tell.blocking_send(frame);
                }
                Ok(None) => break,
                Err(err) => {
                    log_line!("floti host: the speech engine could not be understood: {err}");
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
        log_line!("floti host: the speech engine ended by itself: {status}");
    }
    Ok(())
}

/// Writes what goes to the engine until nobody sends any more, which closes
/// its input, or it stops reading.
fn write(mut orders: Receiver<ToEngine>, input: ChildStdin) {
    let mut input = BufWriter::new(input);
    while let Some(frame) = orders.blocking_recv() {
        if frame.write(&mut input).is_err() {
            return;
        }
    }
}
