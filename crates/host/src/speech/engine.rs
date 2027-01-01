//! The speech engine's process (`crates/speech-engine`): a program that has the
//! models in it, and the frames that go to it and come back.
//!
//! It is a program of its own, so that the memory the models take goes with it,
//! and a crash of it takes nothing else along. The same program also lays the
//! models out for this computer once ([`Engines::pack`]), which spares every
//! later start of it that work.

use std::io::{BufReader, BufWriter, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

use floti_speech_engine::{FromEngine, ToEngine};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::mpsc::{Receiver, Sender, channel};
use tokio::sync::oneshot;

use super::packed::Packed;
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

    /// Has the models laid out for this computer, for the engines started
    /// after that. Answers at once.
    fn pack(&self) -> Packing;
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

/// The laying out of the models while it runs. Dropped, it is ended.
pub struct Packing {
    /// Closes without a word where it was ended.
    done: oneshot::Receiver<Result<(), String>>,
    end: Option<Box<dyn FnOnce() + Send>>,
}

impl Packing {
    /// One that says on `done` how it went, once it has exited, and is ended
    /// with `end`.
    pub fn new(
        done: oneshot::Receiver<Result<(), String>>,
        end: impl FnOnce() + Send + 'static,
    ) -> Self {
        Self {
            done,
            end: Some(Box::new(end)),
        }
    }

    /// How it went. Nothing is lost when the answer is not waited for.
    pub async fn done(&mut self) -> Result<(), String> {
        let done = (&mut self.done).await;
        // It has exited: there is nothing to end any more.
        self.end = None;
        done.unwrap_or_else(|_| Err("it was ended".to_owned()))
    }

    /// Ends it, and answers once it has exited.
    pub async fn ended(mut self) {
        self.end_now();
        let _ = self.done().await;
    }

    fn end_now(&mut self) {
        if let Some(end) = self.end.take() {
            end();
        }
    }
}

impl Drop for Packing {
    fn drop(&mut self) {
        self.end_now();
    }
}

/// The engine as a program, which runs in the folder it is in.
pub struct Program {
    pub program: PathBuf,
    /// The folder that has its models.
    pub model: PathBuf,
    /// Where it writes them laid out for this computer. Only an engine that can
    /// has ever made one of those, and it says itself whether what is in it fits.
    pub packed: Packed,
}

impl Engines for Program {
    fn start(&self) -> Running {
        let (to, orders) = channel(QUEUE);
        let (tell, said) = channel(QUEUE);
        let process = Arc::new(Process::default());
        let ending = Arc::clone(&process);
        let program = self.program.clone();
        let packed = self.packed.newest();
        let given: Vec<PathBuf> = [self.model.clone()].into_iter().chain(packed).collect();
        // Starting it, reading it and waiting for it all block.
        std::thread::spawn(move || {
            if let Err(err) = run(&program, &given, orders, &tell, &process) {
                log_line!("floti host: the speech engine could not be started: {err}");
                let why = format!("Speech dictation could not be started: {err}.");
                let _ = tell.blocking_send(FromEngine::Failed(why));
            }
        });
        Running::new(to, said, move || {
            // Ending a tree waits for the OS.
            std::thread::spawn(move || {
                ending.end();
            });
        })
    }

    fn pack(&self) -> Packing {
        let (tell, done) = oneshot::channel();
        let process = Arc::new(Process::default());
        let ending = Arc::clone(&process);
        let program = self.program.clone();
        let (model, packed) = (self.model.clone(), self.packed.clone());
        std::thread::spawn(move || {
            // One that was ended before it was done leaves what it wrote.
            if let Err(err) = packed.remove_unfinished() {
                log_line!("floti host: half a laid out speech model could not be deleted: {err}");
            }
            let packed = packed.another().map_err(|err| err.to_string());
            let _ = tell.send(
                packed.and_then(|packed| pack(&program, &["pack".into(), model, packed], &process)),
            );
        });
        Packing::new(done, move || {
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

    /// It ends by itself, and nobody is to end it any more.
    fn is_over(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).over = true;
    }

    /// Starts `command`, unless it is not wanted any more.
    fn start(&self, command: &mut Command) -> std::io::Result<Option<Child>> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.over {
            return Ok(None);
        }
        let child = command.spawn()?;
        state.pid = Some(child.id());
        process_tree::Native.tie_tree(child.id());
        Ok(Some(child))
    }
}

/// Runs the engine until it exits, on this thread.
fn run(
    program: &Path,
    given: &[PathBuf],
    orders: Receiver<ToEngine>,
    tell: &Sender<FromEngine>,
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
    let Some(mut child) = process.start(&mut command)? else {
        return Ok(());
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

/// The most of what a program that failed printed that is read.
const MOST_PRINTED: u64 = 64 * 1024;

/// Has the program lay the models out, on this thread. It has heard nothing, so
/// what it prints says only why it failed.
fn pack(program: &Path, given: &[PathBuf], process: &Process) -> Result<(), String> {
    let folder = program.parent().unwrap_or(program);
    let mut command = Command::new(program);
    command
        .args(given)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    process_tree::Native.prepare_background_root(&mut command);
    let started = process.start(&mut command).map_err(|err| err.to_string())?;
    let Some(mut child) = started else {
        return Err("it was ended".to_owned());
    };
    let mut printed = Vec::new();
    if let Some(output) = &mut child.stderr {
        let _ = output.by_ref().take(MOST_PRINTED).read_to_end(&mut printed);
        // One that prints more is not to wait for a reader.
        let _ = std::io::copy(output, &mut std::io::sink());
    }
    // It is at its end: once it is reaped its id may be another process's.
    process.is_over();
    let status = child.wait();
    process_tree::Native.untie_tree(child.id());
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => {
            let printed = String::from_utf8_lossy(&printed);
            let why = printed
                .lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty());
            Err(format!("{status}: {}", why.unwrap_or("it did not say why")))
        }
        Err(err) => Err(err.to_string()),
    }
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
