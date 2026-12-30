//! What the program does, whatever model it has: one thread reads the frames,
//! another loads the model and writes.

#[path = "../draft.rs"]
pub mod draft;
#[path = "../read.rs"]
pub mod read;

use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};

use floti_cleanup_engine::{FromEngine, Request, ToEngine};

/// A language model.
pub trait Model {
    /// Reads the beginning of prompts to come. One it cannot read is read
    /// again with the prompt, which then says why.
    fn keep(&mut self, begins: &str);

    /// How the prompt goes on, or why not. It looks between two tokens whether
    /// it `is_stopped`, and gives up then.
    fn write(&mut self, request: &Request, is_stopped: &dyn Fn() -> bool)
    -> Result<String, String>;
}

/// Why there is no text when nobody wants it any more.
pub const STOPPED: &str = "it was stopped";

/// Loads a model with `load` and answers `input` on `output` until the input
/// ends, which is at once, whatever the model is at.
///
/// # Errors
///
/// When the model cannot be loaded, which `output` was told, or one of the two
/// cannot be read, written or understood. No message names what was in a prompt.
pub fn run<M: Model>(
    input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
    load: impl FnOnce() -> Result<M, String> + Send + 'static,
) -> io::Result<()> {
    let (order, orders) = mpsc::channel();
    let stopped = Arc::new(AtomicU32::new(0));
    let (ended, first) = mpsc::channel();
    let (stops, also) = (Arc::clone(&stopped), ended.clone());
    std::thread::spawn(move || {
        let _ = also.send(caught(|| read(input, &order, &stops)));
    });
    std::thread::spawn(move || {
        let _ = ended.send(caught(|| write(output, load, &orders, &stopped)));
    });
    first.recv().unwrap_or(Ok(()))
}

/// A panic ends the program, rather than leave the host waiting for a thread
/// that is gone.
fn caught(work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(io::Error::other("a panic")))
}

enum Order {
    Keep(String),
    Write(Request),
}

/// `stopped` is the last id nobody wants an answer to.
fn read(mut input: impl Read, order: &mpsc::Sender<Order>, stopped: &AtomicU32) -> io::Result<()> {
    while let Some(frame) = ToEngine::read(&mut input)? {
        let order = match frame {
            ToEngine::Keep(begins) => order.send(Order::Keep(begins)),
            ToEngine::Write(request) => order.send(Order::Write(request)),
            ToEngine::Stop(id) => {
                stopped.fetch_max(id, Ordering::Relaxed);
                Ok(())
            }
        };
        if order.is_err() {
            // The other thread has ended, and says why.
            loop {
                std::thread::park();
            }
        }
    }
    Ok(())
}

fn write<M: Model>(
    mut output: impl Write,
    load: impl FnOnce() -> Result<M, String>,
    orders: &mpsc::Receiver<Order>,
    stopped: &AtomicU32,
) -> io::Result<()> {
    let mut model = match load() {
        Ok(model) => model,
        Err(why) => {
            FromEngine::NotLoaded(why).write(&mut output)?;
            return Err(io::Error::other("the model could not be loaded"));
        }
    };
    FromEngine::Loaded.write(&mut output)?;
    for order in orders {
        let request = match order {
            Order::Keep(begins) => {
                model.keep(&begins);
                continue;
            }
            Order::Write(request) => request,
        };
        let id = request.id;
        let is_stopped = || stopped.load(Ordering::Relaxed) >= id;
        let written = if is_stopped() {
            Err(STOPPED.to_owned())
        } else {
            model.write(&request, &is_stopped)
        };
        match written {
            Ok(text) => FromEngine::Text { id, text },
            Err(why) => FromEngine::Failed { id, why },
        }
        .write(&mut output)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
