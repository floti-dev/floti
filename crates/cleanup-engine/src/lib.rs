//! What the Floti host and the program that runs a language model say to each
//! other: frames over the program's standard input and output, as the speech
//! engine has them ([`floti_speech_engine::frames`]).
//!
//! The program knows nothing of what it is for. It goes on with a prompt.
//!
//! How the two work together:
//!
//! - The host starts the program with one argument, the model's file. The
//!   program starts loading at once and reads its input meanwhile. It says
//!   [`FromEngine::Loaded`] once it can write, or [`FromEngine::NotLoaded`] and
//!   exits.
//! - [`ToEngine::Keep`] has it read the beginning of a prompt ahead, which has
//!   no answer. It keeps the last [`MOST_KEPT`] beginnings it has read, so a
//!   prompt that begins with one of them is answered sooner.
//! - Each [`ToEngine::Write`] has one answer with its id,
//!   [`FromEngine::Text`] or [`FromEngine::Failed`]. They are answered in
//!   their order.
//! - [`ToEngine::Stop`] ends the writing for that id and every one before it.
//!   What was not answered yet is answered with a failure.
//! - The end of its input ends the program, whatever it is doing.
//!
//! No prompt and no text is kept anywhere. The host throws away what the
//! program writes on its standard error, and the `Debug` of a frame says only
//! how long they are.

use std::fmt;
use std::io::{self, Read, Write};

use floti_speech_engine::frames::{self, broken};

/// How many beginnings of prompts the program keeps.
pub const MOST_KEPT: usize = 2;

const KEEP: u8 = 1;
const WRITE: u8 = 2;
const STOP: u8 = 3;

const LOADED: u8 = 65;
const NOT_LOADED: u8 = 66;
const TEXT: u8 = 67;
const FAILED: u8 = 68;

/// A prompt to go on with.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// Greater than that of every one before it.
    pub id: u32,
    /// How the prompt begins, with the marks of the model's own between who
    /// says what. The same for many requests: see [`ToEngine::Keep`].
    pub begins: String,
    /// What follows it, in which nothing is a mark of the model's, whatever it
    /// says.
    pub text: String,
    /// How the prompt ends, with the model's marks.
    pub ends: String,
    /// The most tokens to write. One that has not come to its end by then has
    /// failed.
    pub most: u32,
    /// It ends before any of these, as it does where the model ends it.
    pub stops: Vec<String>,
}

/// What the host sends.
#[derive(Clone, PartialEq, Eq)]
pub enum ToEngine {
    /// Read this beginning of prompts to come.
    Keep(String),
    Write(Request),
    /// Nobody wants the answer to this request, or to one before it.
    Stop(u32),
}

/// What the program answers.
#[derive(Clone, PartialEq, Eq)]
pub enum FromEngine {
    /// The model is loaded.
    Loaded,
    /// Why it could not be, as a sentence a person can read.
    NotLoaded(String),
    /// How the prompt goes on.
    Text { id: u32, text: String },
    /// Why there is no text. It names nothing of the prompt.
    Failed { id: u32, why: String },
}

impl ToEngine {
    /// Writes it, whole, and flushes.
    ///
    /// # Errors
    ///
    /// When it could not be written, or is too long for a frame.
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Keep(begins) => frames::write(to, KEEP, begins.as_bytes()),
            Self::Write(request) => {
                let mut bytes = Vec::new();
                bytes.extend(request.id.to_le_bytes());
                bytes.extend(request.most.to_le_bytes());
                let words = [&request.begins, &request.text, &request.ends];
                for word in words.into_iter().chain(&request.stops) {
                    let length = u32::try_from(word.len()).map_err(|_| broken("too long"))?;
                    bytes.extend(length.to_le_bytes());
                    bytes.extend(word.as_bytes());
                }
                frames::write(to, WRITE, &bytes)
            }
            Self::Stop(id) => frames::write(to, STOP, &id.to_le_bytes()),
        }
    }

    /// The next one, or `None` at the end of the input.
    ///
    /// # Errors
    ///
    /// When the input ends inside a frame, or is no such frame.
    pub fn read(from: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((kind, bytes)) = frames::read(from)? else {
            return Ok(None);
        };
        let mut bytes = bytes.as_slice();
        let frame = match kind {
            KEEP => Self::Keep(words(std::mem::take(&mut bytes))?),
            WRITE => Self::Write(Request {
                id: number(&mut bytes)?,
                most: number(&mut bytes)?,
                begins: word(&mut bytes)?,
                text: word(&mut bytes)?,
                ends: word(&mut bytes)?,
                stops: {
                    let mut stops = Vec::new();
                    while !bytes.is_empty() {
                        stops.push(word(&mut bytes)?);
                    }
                    stops
                },
            }),
            STOP => Self::Stop(number(&mut bytes)?),
            _ => return Err(broken("a kind of frame this side does not know")),
        };
        bytes
            .is_empty()
            .then_some(Some(frame))
            .ok_or_else(|| broken("a frame with more in it"))
    }
}

impl FromEngine {
    /// Writes it, whole, and flushes.
    ///
    /// # Errors
    ///
    /// When it could not be written, or is too long for a frame.
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        let with_id = |id: &u32, text: &str| [&id.to_le_bytes(), text.as_bytes()].concat();
        match self {
            Self::Loaded => frames::write(to, LOADED, &[]),
            Self::NotLoaded(why) => frames::write(to, NOT_LOADED, why.as_bytes()),
            Self::Text { id, text } => frames::write(to, TEXT, &with_id(id, text)),
            Self::Failed { id, why } => frames::write(to, FAILED, &with_id(id, why)),
        }
    }

    /// The next one, or `None` at the end of the output.
    ///
    /// # Errors
    ///
    /// When the output ends inside a frame, or is no such frame.
    pub fn read(from: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((kind, bytes)) = frames::read(from)? else {
            return Ok(None);
        };
        let mut bytes = bytes.as_slice();
        Ok(Some(match kind {
            LOADED => Self::Loaded,
            NOT_LOADED => Self::NotLoaded(words(bytes)?),
            TEXT => Self::Text {
                id: number(&mut bytes)?,
                text: words(bytes)?,
            },
            FAILED => Self::Failed {
                id: number(&mut bytes)?,
                why: words(bytes)?,
            },
            _ => return Err(broken("a kind of frame this side does not know")),
        }))
    }
}

/// Takes a number off the front of `bytes`.
fn number(bytes: &mut &[u8]) -> io::Result<u32> {
    let (number, rest) = bytes
        .split_first_chunk()
        .ok_or_else(|| broken("a frame cut short"))?;
    *bytes = rest;
    Ok(u32::from_le_bytes(*number))
}

/// Takes a length and as many bytes of text off the front of `bytes`.
fn word(bytes: &mut &[u8]) -> io::Result<String> {
    let length = number(bytes)? as usize;
    let (word, rest) = bytes
        .split_at_checked(length)
        .ok_or_else(|| broken("a frame cut short"))?;
    *bytes = rest;
    words(word)
}

fn words(bytes: &[u8]) -> io::Result<String> {
    String::from_utf8(bytes.to_vec()).map_err(|_| broken("a text that is not UTF-8"))
}

/// The prompt itself is never printed.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.begins.len() + self.text.len() + self.ends.len();
        write!(
            f,
            "Request({}, {bytes} bytes, {} tokens)",
            self.id, self.most
        )
    }
}

/// No prompt is ever printed.
impl fmt::Debug for ToEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keep(begins) => write!(f, "Keep({} bytes)", begins.len()),
            Self::Write(request) => write!(f, "Write({request:?})"),
            Self::Stop(id) => write!(f, "Stop({id})"),
        }
    }
}

/// The text itself is never printed.
impl fmt::Debug for FromEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Loaded => f.write_str("Loaded"),
            Self::NotLoaded(why) => write!(f, "NotLoaded({why:?})"),
            Self::Text { id, text } => write!(f, "Text({id}, {} bytes)", text.len()),
            Self::Failed { id, why } => write!(f, "Failed({id}, {why:?})"),
        }
    }
}

#[cfg(test)]
mod tests;
