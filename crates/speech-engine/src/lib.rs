//! What the Floti host and the program that runs a speech model say to each
//! other: frames over the program's standard input and output.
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
//! - A program that cannot load its model says why with a
//!   [`FromEngine::Failed`] before any [`FromEngine::Loaded`], and exits. The
//!   host then looks whether the files are damaged.
//! - The end of its input ends the program, whatever it is doing.
//!
//! Neither the sound nor the text is kept anywhere. The host throws away what
//! the program writes on its standard error, and the `Debug` of a frame says
//! only how long they are.

use std::fmt;
use std::io::{self, Read, Write};

/// The most bytes one frame carries. A longer sound is sent in several, and a
/// text never comes near it: ten minutes of speech is some ten thousand
/// letters.
pub const MOST_BYTES: usize = 1024 * 1024;

const BEGIN: u8 = 1;
const SOUND: u8 = 2;
const FINISH: u8 = 3;
const CANCEL: u8 = 4;

const LOADED: u8 = 65;
const TEXT: u8 = 66;
const FAILED: u8 = 67;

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
}

/// What the program answers.
#[derive(Clone, PartialEq, Eq)]
pub enum FromEngine {
    /// The model is loaded.
    Loaded,
    /// What was said, as the model wrote it down. Empty when nothing was.
    Text(String),
    /// Why there is no text, as a sentence a person can read.
    Failed(String),
}

impl ToEngine {
    /// Writes it, whole, and flushes.
    ///
    /// # Errors
    ///
    /// When it could not be written, or holds more than [`MOST_BYTES`].
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Begin(form) => write(to, BEGIN, &form.bytes()),
            Self::Sound(sound) => write(to, SOUND, sound),
            Self::Finish => write(to, FINISH, &[]),
            Self::Cancel => write(to, CANCEL, &[]),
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
            Self::Loaded => write(to, LOADED, &[]),
            Self::Text(text) => write(to, TEXT, text.as_bytes()),
            Self::Failed(why) => write(to, FAILED, why.as_bytes()),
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
        let words =
            |bytes| String::from_utf8(bytes).map_err(|_| broken("a text that is not UTF-8"));
        Ok(Some(match kind {
            LOADED => Self::Loaded,
            TEXT => Self::Text(words(bytes)?),
            FAILED => Self::Failed(words(bytes)?),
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
        }
    }
}

/// The text itself is never printed.
impl fmt::Debug for FromEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Loaded => f.write_str("Loaded"),
            Self::Text(text) => write!(f, "Text({} bytes)", text.len()),
            Self::Failed(why) => f.debug_tuple("Failed").field(why).finish(),
        }
    }
}

fn write(to: &mut impl Write, kind: u8, bytes: &[u8]) -> io::Result<()> {
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|_| bytes.len() <= MOST_BYTES)
        .ok_or_else(|| broken("more than one frame carries"))?;
    let [a, b, c, d] = length.to_le_bytes();
    to.write_all(&[a, b, c, d, kind])?;
    to.write_all(bytes)?;
    to.flush()
}

fn read(from: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0; 5];
    // Ended between two frames is an end; inside one it is not.
    loop {
        match from.read(&mut head[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => return Err(err),
        }
    }
    from.read_exact(&mut head[1..])?;
    let [a, b, c, d, kind] = head;
    let length = usize::try_from(u32::from_le_bytes([a, b, c, d])).unwrap_or(usize::MAX);
    if length > MOST_BYTES {
        return Err(broken("a frame longer than any there is"));
    }
    let mut bytes = vec![0; length];
    from.read_exact(&mut bytes)?;
    Ok(Some((kind, bytes)))
}

fn broken(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests;
