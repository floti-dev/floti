//! What the program does, whatever models it has: one thread reads the frames
//! and looks at the sound, another loads the models, hears and marks.
//!
//! A text is heard in pieces, and each pause is taken for its end: what was
//! said so far is heard then and there ([`ahead`]). So when the user stops
//! talking the text is there, or nearly. What turns out not to be the end is
//! given up, and the memory the model takes does not grow with the text.
//! Sound that waits because the computer is slower than the user talks does
//! add up, to the ten minutes the host lets a text have.

pub mod ahead;
pub mod bpe;
pub mod features;
pub mod greedy;
pub mod layout;
pub mod marks;
pub mod parts;
pub mod sound;
mod stop;
pub mod text;
pub mod tokens;

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use floti_speech_cleanup::Tag;
use floti_speech_engine::{Form, FromEngine, ToEngine};

use ahead::{Event, FRAME, PAUSE, Watcher};
pub use stop::Stop;

const WRONG_FORM: &str = "Voice typing cannot use this kind of sound.";
const NOT_HEARD: &str = "The speech model could not write this down.";
const OUT_OF_ORDER: &str = "a frame out of its order";

/// The models.
pub trait Model {
    /// What is said in `sound`, whose samples are from -1 to 1, 16,000 a
    /// second, and [`sound::MOST`] at most. Empty when nothing is, `None` when
    /// the model failed or `stop` was asked.
    fn hear(&mut self, sound: &[f32], stop: &Stop) -> Option<String>;

    /// A tag for each word of `text`, or `None` when there is no model for it
    /// or it failed.
    fn mark(&mut self, text: &str) -> Option<Vec<Tag>>;

    /// An answer was given, so they may have nothing to do for long.
    fn rest(&mut self) {}
}

/// Loads the models with `load` and answers `input` on `output` until the
/// input ends, which is at once, whatever they are at.
///
/// # Errors
///
/// When they cannot be loaded, which `output` was told, or one of the two
/// cannot be read, written or understood. No message names what was said.
pub fn run<M: Model>(
    input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
    load: impl FnOnce() -> Result<M, String> + Send + 'static,
) -> io::Result<()> {
    let desk = Arc::new(Desk::default());
    let (ended, first) = mpsc::channel();
    let (reading, working) = (Arc::clone(&desk), desk);
    let also = ended.clone();
    std::thread::spawn(move || {
        let _ = also.send(caught(|| read(input, &reading)));
    });
    std::thread::spawn(move || {
        let _ = ended.send(caught(|| work(output, load, &working)));
    });
    first.recv().unwrap_or(Ok(()))
}

/// A panic ends the program, rather than leave the host waiting for a thread
/// that is gone.
fn caught(work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(io::Error::other("a panic")))
}

/// Some sound of a text that is to be heard.
struct Piece {
    /// Tells it from every other, of other texts too.
    number: u64,
    stop: Stop,
    /// Whether there is more in it than a room, however faint it is.
    is_talk: bool,
    state: State,
}

enum State {
    Waits(Vec<i16>),
    IsHeard,
    /// `None` when the model failed.
    Heard(Option<String>),
}

/// The text the program is at.
#[derive(Default)]
struct Talk {
    watcher: Watcher,
    /// The sound of the piece that is not closed yet.
    sound: Vec<i16>,
    /// How much of it was looked at.
    looked: usize,
    /// The first byte of a sample whose second has not come.
    half: Option<u8>,
    /// Whether the piece begins after a cut.
    is_cut: bool,
    /// What is heard, in its order. What was heard ahead is the last one.
    pieces: VecDeque<Piece>,
    /// Whether the last one is ahead, and not yet known to be a piece.
    has_ahead: bool,
    /// How much of the sound that has.
    ahead: usize,
    finished: bool,
    text: String,
    /// Why there will be no text.
    lost: Option<&'static str>,
}

impl Talk {
    fn add(&mut self, bytes: &[u8], next: &mut u64) {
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
        while let Some(frame) = self.sound[self.looked..].first_chunk::<FRAME>() {
            let event = self.watcher.hear(frame);
            self.looked += FRAME;
            match event {
                None => {}
                Some(Event::Hear) => {
                    self.hear(self.looked, false, next);
                    self.has_ahead = true;
                    self.ahead = self.looked;
                }
                Some(Event::GoOn) => self.give_up(),
                Some(Event::Cut) => {
                    self.give_up();
                    let at = sound::cut(&self.sound[..self.looked]);
                    self.hear(at, false, next);
                    self.begin(at);
                    self.is_cut = true;
                    self.watcher.begin(at);
                }
            }
        }
    }

    /// Has the sound of this piece heard, up to `end`.
    fn hear(&mut self, end: usize, is_talk: bool, next: &mut u64) {
        *next += 1;
        self.pieces.push_back(Piece {
            number: *next,
            stop: Stop::default(),
            is_talk,
            state: State::Waits(self.sound[..end].to_vec()),
        });
    }

    /// What is heard ahead is not wanted any more.
    fn give_up(&mut self) {
        if std::mem::take(&mut self.has_ahead)
            && let Some(piece) = self.pieces.pop_back()
        {
            piece.stop.ask();
        }
    }

    /// The next piece begins at `at`.
    fn begin(&mut self, at: usize) {
        self.sound.drain(..at);
        self.looked -= at;
    }

    fn finish(&mut self, next: &mut u64) {
        self.finished = true;
        if self.has_ahead && !self.may_have_more() {
            self.has_ahead = false;
        } else if self.lost.is_none() {
            self.give_up();
            if !self.is_cut || self.watcher.may_have_words(&self.sound) {
                self.hear(self.sound.len(), self.is_cut, next);
            }
        }
        self.sound = Vec::new();
    }

    /// Whether a word may have been said since what was heard ahead.
    fn may_have_more(&self) -> bool {
        let (heard, since) = self.sound.split_at(self.ahead);
        let pause = &heard[heard.len().saturating_sub(PAUSE * FRAME)..];
        self.watcher.stands_out(pause, since)
    }

    fn lose(&mut self, why: &'static str) {
        self.lost = Some(why);
        self.stop();
        self.sound = Vec::new();
        self.looked = 0;
    }

    fn stop(&mut self) {
        self.has_ahead = false;
        for piece in self.pieces.drain(..) {
            piece.stop.ask();
        }
    }

    /// Adds to the text what was heard for sure, and gives the answer when that
    /// was all.
    fn settle(&mut self) -> Option<FromEngine> {
        while self.pieces.len() > usize::from(self.has_ahead) {
            let Some(State::Heard(heard)) = self.pieces.front().map(|piece| &piece.state) else {
                return None;
            };
            match heard {
                Some(heard) => text::join(&mut self.text, heard),
                None => {
                    self.lose(NOT_HEARD);
                    break;
                }
            }
            self.pieces.pop_front();
        }
        self.finished.then(|| match self.lost {
            Some(why) => FromEngine::Failed(why.to_owned()),
            None => FromEngine::Text(std::mem::take(&mut self.text)),
        })
    }
}

/// What is to be done next.
enum Work {
    Answer(FromEngine),
    Mark(String),
    Hear {
        number: u64,
        sound: Vec<i16>,
        is_talk: bool,
        stop: Stop,
    },
}

/// Where the thread that reads leaves what the other one works on.
#[derive(Default)]
struct Desk {
    now: Mutex<Now>,
    changed: Condvar,
}

#[derive(Default)]
struct Now {
    talk: Option<Talk>,
    marks: VecDeque<String>,
    /// The number of the last piece.
    last: u64,
}

impl Desk {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is next, once there is something: an answer before anything else,
    /// and a text to mark before any to hear, as somebody waits for it.
    fn next(&self) -> Work {
        let mut now = self.now();
        loop {
            if let Some(answer) = now.talk.as_mut().and_then(Talk::settle) {
                // Gone before it is answered: the answer is what the host waits
                // for to begin the next.
                now.talk = None;
                return Work::Answer(answer);
            }
            if let Some(text) = now.marks.pop_front() {
                return Work::Mark(text);
            }
            let pieces = now.talk.iter_mut().flat_map(|talk| &mut talk.pieces);
            for piece in pieces {
                if let State::Waits(sound) = &mut piece.state {
                    let sound = std::mem::take(sound);
                    piece.state = State::IsHeard;
                    return Work::Hear {
                        number: piece.number,
                        sound,
                        is_talk: piece.is_talk,
                        stop: piece.stop.clone(),
                    };
                }
            }
            now = self
                .changed
                .wait(now)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Keeps what was heard in a piece, unless that was given up meanwhile.
    fn heard(&self, number: u64, heard: Option<String>) {
        let mut now = self.now();
        let mut pieces = now.talk.iter_mut().flat_map(|talk| &mut talk.pieces);
        if let Some(piece) = pieces.find(|piece| piece.number == number) {
            piece.state = State::Heard(heard);
        }
    }
}

fn read(mut input: impl Read, desk: &Desk) -> io::Result<()> {
    while let Some(frame) = ToEngine::read(&mut input)? {
        let mut guard = desk.now();
        let now = &mut *guard;
        match (frame, now.talk.as_mut()) {
            (ToEngine::Mark(text), _) => now.marks.push_back(text),
            (ToEngine::Begin(form), None) => {
                now.talk = Some(Talk {
                    lost: (form != Form::SPEECH).then_some(WRONG_FORM),
                    ..Talk::default()
                });
            }
            (_, None) => return Err(io::Error::other(OUT_OF_ORDER)),
            (_, Some(talk)) if talk.finished => return Err(io::Error::other(OUT_OF_ORDER)),
            (ToEngine::Begin(_), Some(_)) => return Err(io::Error::other(OUT_OF_ORDER)),
            (ToEngine::Sound(bytes), Some(talk)) => talk.add(&bytes, &mut now.last),
            (ToEngine::Finish, Some(talk)) => talk.finish(&mut now.last),
            (ToEngine::Cancel, Some(talk)) => {
                talk.stop();
                now.talk = None;
            }
        }
        drop(guard);
        desk.changed.notify_one();
    }
    Ok(())
}

fn work<M: Model>(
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
    FromEngine::Loaded(env!("CARGO_PKG_VERSION").to_owned()).write(&mut output)?;
    loop {
        let answer = match desk.next() {
            Work::Hear {
                number,
                sound,
                is_talk,
                stop,
            } => {
                desk.heard(number, sound::hear(&mut model, &sound, is_talk, &stop));
                continue;
            }
            Work::Mark(text) => FromEngine::Tags(model.mark(&text)),
            Work::Answer(answer) => answer,
        };
        answer.write(&mut output)?;
        model.rest();
    }
}

#[cfg(test)]
mod tests;
