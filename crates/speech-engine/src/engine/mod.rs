//! What the program does, whatever model it has: one thread reads the frames,
//! another loads the model and writes down what is said.
//!
//! The sound of a text is heard while more of it comes in, in pieces of at
//! most [`sound::PIECE`]. So when the user stops talking only the rest is
//! left, and the memory a text takes does not grow with it.

pub mod sound;
pub mod text;
pub mod tokens;

use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use floti_speech_engine::{Form, FromEngine, ToEngine};

const WRONG_FORM: &str = "Voice typing cannot use this kind of sound.";
const NOT_HEARD: &str = "The speech model could not write this down.";
const OUT_OF_ORDER: &str = "a frame out of its order";

/// A speech model.
pub trait Model {
    /// What is said in `sound`, whose samples are from -1 to 1, 16,000 a
    /// second. Empty when nothing is, `None` when the model failed.
    fn hear(&mut self, sound: &[f32]) -> Option<String>;

    /// Whether `word`, given in lower case, is a common one that is written so
    /// in the middle of a sentence.
    fn common(&self, word: &str) -> bool;
}

/// How many threads a model gets on a computer with so many `cores`, of which
/// `fast` are its fast ones, where this process may use `allowed` logical ones.
///
/// It is slower with two threads for each core, with more than eight, and with
/// slow cores beside four fast ones. Where there are fewer fast ones, slow ones
/// make up the four.
pub fn threads(cores: usize, fast: usize, allowed: usize) -> usize {
    fast.max(4).min(cores).min(allowed).clamp(1, 8)
}

/// Loads a model with `load` and answers `input` on `output` until the input
/// ends, which is at once, whatever the model is at.
///
/// # Errors
///
/// When the model cannot be loaded, which `output` was told, or one of the two
/// cannot be read, written or understood. No message names what was said.
pub fn run<M: Model>(
    input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
    load: impl FnOnce() -> Result<M, String> + Send + 'static,
) -> io::Result<()> {
    let desk = Arc::new(Desk::default());
    let (ended, first) = mpsc::channel();
    let (reading, hearing) = (Arc::clone(&desk), desk);
    let also = ended.clone();
    std::thread::spawn(move || {
        let _ = also.send(caught(|| read(input, &reading)));
    });
    std::thread::spawn(move || {
        let _ = ended.send(caught(|| hear(output, load, &hearing)));
    });
    first.recv().unwrap_or(Ok(()))
}

/// A panic ends the program, rather than leave the host waiting for a thread
/// that is gone.
fn caught(work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(io::Error::other("a panic")))
}

/// The text the program is at.
#[derive(Default)]
struct Talk {
    /// Tells it from the ones before it.
    number: u64,
    /// What has come and nobody has heard yet.
    sound: Vec<i16>,
    /// The first byte of a sample whose second has not come.
    half: Option<u8>,
    finished: bool,
    text: String,
    /// Why there will be no text.
    lost: Option<&'static str>,
}

impl Talk {
    fn add(&mut self, bytes: &[u8]) {
        if self.lost.is_some() {
            return;
        }
        let mut bytes = bytes;
        if let (Some(first), [second, rest @ ..]) = (self.half, bytes) {
            self.sound.push(i16::from_le_bytes([first, *second]));
            self.half = None;
            bytes = rest;
        }
        let (samples, rest) = bytes.as_chunks();
        if let [first] = rest {
            self.half = Some(*first);
        }
        self.sound
            .extend(samples.iter().map(|two| i16::from_le_bytes(*two)));
    }

    fn lose(&mut self, why: &'static str) {
        self.lost = Some(why);
        self.sound = Vec::new();
    }
}

/// What is to be done next.
struct Piece {
    number: u64,
    sound: Vec<i16>,
}

/// Where the thread that reads leaves what the other one works on.
#[derive(Default)]
struct Desk {
    talk: Mutex<Option<Talk>>,
    changed: Condvar,
}

impl Desk {
    fn talk(&self) -> MutexGuard<'_, Option<Talk>> {
        self.talk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next piece, once there is one: all that is left of a finished text,
    /// or as much of a longer one as is heard at once.
    fn next(&self) -> Piece {
        let mut talk = self.talk();
        loop {
            if let Some(talk) = talk.as_mut() {
                let number = talk.number;
                if talk.sound.len() > sound::PIECE {
                    let rest = talk.sound.split_off(sound::cut(&talk.sound));
                    let sound = std::mem::replace(&mut talk.sound, rest);
                    return Piece { number, sound };
                }
                if talk.finished {
                    let sound = std::mem::take(&mut talk.sound);
                    return Piece { number, sound };
                }
            }
            talk = self
                .changed
                .wait(talk)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Adds what was heard in a piece of text `number`, and gives the answer
    /// when that was the last. A text cancelled meanwhile has none.
    fn heard(&self, number: u64, heard: Option<&str>, model: &impl Model) -> Option<FromEngine> {
        let mut desk = self.talk();
        let talk = desk.as_mut().filter(|talk| talk.number == number)?;
        match heard {
            Some(heard) => text::join(&mut talk.text, heard, |word| model.common(word)),
            None => talk.lose(NOT_HEARD),
        }
        if !talk.finished || !talk.sound.is_empty() {
            return None;
        }
        // Gone before it is answered: the answer is what the host waits for to
        // begin the next.
        let talk = desk.take()?;
        Some(match talk.lost {
            Some(why) => FromEngine::Failed(why.to_owned()),
            None => FromEngine::Text(talk.text),
        })
    }
}

fn read(mut input: impl Read, desk: &Desk) -> io::Result<()> {
    let mut last = 0;
    while let Some(frame) = ToEngine::read(&mut input)? {
        let mut talk = desk.talk();
        match (frame, talk.as_mut()) {
            (ToEngine::Begin(form), None) => {
                last += 1;
                *talk = Some(Talk {
                    number: last,
                    lost: (form != Form::SPEECH).then_some(WRONG_FORM),
                    ..Talk::default()
                });
            }
            (_, None) => return Err(io::Error::other(OUT_OF_ORDER)),
            (_, Some(talk)) if talk.finished => return Err(io::Error::other(OUT_OF_ORDER)),
            (ToEngine::Begin(_), Some(_)) => return Err(io::Error::other(OUT_OF_ORDER)),
            (ToEngine::Sound(bytes), Some(talk)) => talk.add(&bytes),
            (ToEngine::Finish, Some(talk)) => talk.finished = true,
            (ToEngine::Cancel, Some(_)) => *talk = None,
        }
        drop(talk);
        desk.changed.notify_one();
    }
    Ok(())
}

fn hear<M: Model>(
    mut output: impl Write,
    load: impl FnOnce() -> Result<M, String>,
    desk: &Desk,
) -> io::Result<()> {
    let mut model = match load() {
        Ok(model) => model,
        Err(why) => {
            FromEngine::Failed(why).write(&mut output)?;
            return Err(io::Error::other("the model could not be loaded"));
        }
    };
    FromEngine::Loaded.write(&mut output)?;
    loop {
        let piece = desk.next();
        let heard = sound::hear(&mut model, &piece.sound);
        if let Some(answer) = desk.heard(piece.number, heard.as_deref(), &model) {
            answer.write(&mut output)?;
        }
    }
}

#[cfg(test)]
mod tests;
