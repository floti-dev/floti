//! What the Floti host and the program that runs the dictation models say to
//! each other: frames over the program's standard input and output.
//!
//! A frame is the length of its bytes (four bytes, little-endian), its kind
//! (one byte) and its bytes, at most [`MOST_BYTES`].
//!
//! How the two work together:
//!
//! - The host starts the program with one argument, the folder that holds the
//!   model's files, each under the name it was published with. The program
//!   starts loading at once and reads its input meanwhile, so nothing the host
//!   sends waits for the model. It goes on reading while it writes down what it
//!   heard: one that reads nothing for a minute is ended. It says
//!   [`FromEngine::Loaded`] once it can write down what it hears.
//! - A text is [`ToEngine::Begin`], any number of [`ToEngine::Sound`], and
//!   [`ToEngine::Finish`] or [`ToEngine::Cancel`]. One is begun at a time: the
//!   host begins the next once this one is answered or cancelled.
//! - Each finish has one answer, [`FromEngine::Text`] or
//!   [`FromEngine::Failed`]. A text in which nothing was said is an empty one,
//!   not a failure. A cancel has no answer, and never follows a finish.
//! - A [`ToEngine::Mark`] may be sent at any time, whatever a text is at, and
//!   has one answer, [`FromEngine::Tags`]. Several are answered in the order
//!   they came, but between the answers to texts anywhere. It waits for what is
//!   being heard. Only a program that says its version in [`FromEngine::Loaded`]
//!   knows it: to 0.1 it is a broken frame, which ends it.
//! - A program that cannot load its model says why with a
//!   [`FromEngine::Failed`] before any [`FromEngine::Loaded`], and exits. The
//!   host then looks whether the files are damaged.
//! - The end of its input ends the program, whatever it is doing.
//!
//! The limits: a frame carries [`MOST_BYTES`], and a text to mark is no longer
//! than [`MOST_TEXT`], so that the tags of any such text fit in a frame.
//!
//! Neither the sound nor the text is kept anywhere. The host throws away what
//! the program writes on its standard error, and the `Debug` of a frame says
//! only how long they are.

#[cfg(feature = "cores")]
pub mod cores;
pub mod frames;
mod tags;

use std::fmt;
use std::io::{self, Read, Write};

use floti_speech_cleanup::Tag;
pub use frames::MOST_BYTES;
use frames::{broken, read, write};

const BEGIN: u8 = 1;
const SOUND: u8 = 2;
const FINISH: u8 = 3;
const CANCEL: u8 = 4;
const MARK: u8 = 5;

const LOADED: u8 = 65;
const TEXT: u8 = 66;
const FAILED: u8 = 67;
const TAGS: u8 = 68;

/// The most bytes of a text to mark. Ten minutes of speech have a third of it.
pub const MOST_TEXT: usize = 256 * 1024;

/// How a sound's samples are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Signed 16-bit samples, little-endian.
    Pcm16,
}

/// The form a sound comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    pub encoding: Encoding,
    /// Samples a second, of each channel.
    pub rate: u32,
    pub channels: u8,
}

impl Form {
    /// 16 kHz, one channel, 16-bit samples: what the model takes as it is.
    pub const SPEECH: Self = Self {
        encoding: Encoding::Pcm16,
        rate: 16_000,
        channels: 1,
    };

    fn bytes(self) -> [u8; 6] {
        let encoding = match self.encoding {
            Encoding::Pcm16 => 0,
        };
        let [a, b, c, d] = self.rate.to_le_bytes();
        [encoding, self.channels, a, b, c, d]
    }

    fn read(bytes: &[u8]) -> io::Result<Self> {
        match bytes {
            [0, channels, a, b, c, d] => Ok(Self {
                encoding: Encoding::Pcm16,
                rate: u32::from_le_bytes([*a, *b, *c, *d]),
                channels: *channels,
            }),
            _ => Err(broken("a form of sound this side does not know")),
        }
    }
}

/// What the host sends.
#[derive(Clone, PartialEq, Eq)]
pub enum ToEngine {
    /// A text begins, whose sound comes in this form.
    Begin(Form),
    /// The next piece of its sound, cut anywhere, between two bytes of one
    /// sample too.
    Sound(Vec<u8>),
    /// That was all of it: answer with the text.
    Finish,
    /// Throw it away. Never after its finish.
    Cancel,
    /// Say of each word of this text what it is. Of [`MOST_TEXT`] at most.
    Mark(String),
}

/// What the program answers.
#[derive(Clone, PartialEq)]
pub enum FromEngine {
    /// The models are loaded. Says the program's version, as in "0.2.0"; 0.1
    /// says none, which is an empty one.
    Loaded(String),
    /// What was said, as the model wrote it down. Empty when nothing was.
    Text(String),
    /// Why there is no text, as a sentence a person can read.
    Failed(String),
    /// A tag for each word of the text to mark, split at white space as
    /// [`str::split_whitespace`] does. `None` when the words could not be
    /// marked: the model for it is not there, or failed.
    Tags(Option<Vec<Tag>>),
}

const LONG: &str = "a text longer than is marked at once";

fn words(bytes: Vec<u8>) -> io::Result<String> {
    String::from_utf8(bytes).map_err(|_| broken("a text that is not UTF-8"))
}

impl ToEngine {
    /// Writes it, whole, and flushes.
    ///
    /// # Errors
    ///
    /// When it could not be written, or holds more than [`MOST_BYTES`], or a text to
    /// mark more than [`MOST_TEXT`].
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Begin(form) => write(to, BEGIN, &form.bytes()),
            Self::Sound(sound) => write(to, SOUND, sound),
            Self::Finish => write(to, FINISH, &[]),
            Self::Cancel => write(to, CANCEL, &[]),
            Self::Mark(text) if text.len() > MOST_TEXT => Err(broken(LONG)),
            Self::Mark(text) => write(to, MARK, text.as_bytes()),
        }
    }

    /// The next one, or `None` at the end of the input.
    ///
    /// # Errors
    ///
    /// When the input ends inside a frame, or is no such frame.
    pub fn read(from: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((kind, bytes)) = read(from)? else {
            return Ok(None);
        };
        Ok(Some(match kind {
            BEGIN => Self::Begin(Form::read(&bytes)?),
            SOUND => Self::Sound(bytes),
            FINISH => Self::Finish,
            CANCEL => Self::Cancel,
            MARK if bytes.len() > MOST_TEXT => return Err(broken(LONG)),
            MARK => Self::Mark(words(bytes)?),
            _ => return Err(broken("a kind of frame this side does not know")),
        }))
    }
}

impl FromEngine {
    /// Writes it, whole, and flushes.
    ///
    /// # Errors
    ///
    /// When it could not be written, or holds more than [`MOST_BYTES`].
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Loaded(version) => write(to, LOADED, version.as_bytes()),
            Self::Text(text) => write(to, TEXT, text.as_bytes()),
            Self::Failed(why) => write(to, FAILED, why.as_bytes()),
            Self::Tags(tags) => write(to, TAGS, &tags::bytes(tags.as_deref())),
        }
    }

    /// The next one, or `None` at the end of the output.
    ///
    /// # Errors
    ///
    /// When the output ends inside a frame, or is no such frame.
    pub fn read(from: &mut impl Read) -> io::Result<Option<Self>> {
        let Some((kind, bytes)) = read(from)? else {
            return Ok(None);
        };
        Ok(Some(match kind {
            LOADED => Self::Loaded(words(bytes)?),
            TEXT => Self::Text(words(bytes)?),
            FAILED => Self::Failed(words(bytes)?),
            TAGS => Self::Tags(tags::read(&bytes)?),
            _ => return Err(broken("a kind of frame this side does not know")),
        }))
    }
}

/// The sound itself is never printed.
impl fmt::Debug for ToEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Begin(form) => f.debug_tuple("Begin").field(form).finish(),
            Self::Sound(sound) => write!(f, "Sound({} bytes)", sound.len()),
            Self::Finish => f.write_str("Finish"),
            Self::Cancel => f.write_str("Cancel"),
            Self::Mark(text) => write!(f, "Mark({} bytes)", text.len()),
        }
    }
}

/// The text itself is never printed, nor which of its words go.
impl fmt::Debug for FromEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Loaded(version) => f.debug_tuple("Loaded").field(version).finish(),
            Self::Text(text) => write!(f, "Text({} bytes)", text.len()),
            Self::Failed(why) => f.debug_tuple("Failed").field(why).finish(),
            Self::Tags(Some(tags)) => write!(f, "Tags({} words)", tags.len()),
            Self::Tags(None) => f.write_str("Tags(none)"),
        }
    }
}

#[cfg(test)]
mod tests;
