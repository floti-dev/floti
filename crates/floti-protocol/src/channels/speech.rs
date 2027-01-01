//! Voice typing: `speech:*`. A client sends what its microphone hears, and
//! the host answers the text, written down on the host's own computer.
//!
//! It is off until the user turns it on (`speech:turnOn`, or the `speech`
//! setting), which downloads the speech model once. `speech:status` says how
//! that goes.
//!
//! A text is `speech:start`, a `speech:sound` for each piece as it is spoken,
//! and `speech:finish`, which answers it, or `speech:cancel`. It belongs to
//! the connection that started it and is thrown away with it.
//!
//! No sound and no text of it is written to a disk or a log, and the `Debug`
//! of the types that carry them says only how long they are. Added in 4.45;
//! a host since 4.46 may have a cleanup that is turned on by itself.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bytes::Bytes;
use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .event::<SpeechStatus>()
        .request::<SpeechTurnOn>()
        .request::<SpeechTurnOff>()
        .request::<SpeechStart>()
        .request::<SpeechSound>()
        .request::<SpeechFinish>()
        .request::<SpeechCancel>();
}

event_channel! {
    /// Whether voice typing is ready, whole on every change. A download tells
    /// it at each step of a percent or less.
    SpeechStatus = "speech:status", state SpeechState
}

request_channel! {
    /// Turns a part on, as its setting does, and downloads what it needs.
    /// Asked again after a download failed, it goes on where that broke off.
    /// Answers once it is on, not once it is ready. Refused where it does not
    /// run on the host's computer.
    SpeechTurnOn = "speech:turnOn", SpeechTurnOnRequest => ()
}

request_channel! {
    /// Turns a part off, as its setting does: a download stops, and texts that
    /// are not done fail. What was downloaded stays unless `remove` is set.
    SpeechTurnOff = "speech:turnOff", SpeechTurnOffRequest => ()
}

request_channel! {
    /// Begins a text. A client has one it is speaking at a time: beginning
    /// another throws that one away. Refused while voice typing is not ready.
    SpeechStart = "speech:start", SpeechStartRequest => SpeechStarted
}

request_channel! {
    /// The next piece of a text's sound, in the order it was spoken. A piece
    /// is at most [`SPEECH_PIECE_MAX`] bytes, as `pcm16` too, and a text at most
    /// [`SPEECH_SECONDS_MAX`] of sound: a piece past that is refused, and what
    /// came before it stays.
    SpeechSound = "speech:sound", SpeechSoundRequest => ()
}

request_channel! {
    /// Nothing more was said: answers the text. Texts are written down one at
    /// a time, so it may wait for another client's.
    SpeechFinish = "speech:finish", SpeechTextRequest => SpeechText
}

request_channel! {
    /// Throws a text away. One that is gone already is done.
    SpeechCancel = "speech:cancel", SpeechTextRequest => ()
}

/// The most bytes in one `speech:sound`.
pub const SPEECH_PIECE_MAX: usize = 1024 * 1024;

/// The most sound in one text, in seconds.
pub const SPEECH_SECONDS_MAX: u32 = 600;

/// What is turned on by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum SpeechPartName {
    /// Writing down what is said.
    Speech,
    /// Cleaning it up, on a host whose state has it. One that has none takes
    /// this and does nothing.
    Cleanup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechState {
    pub speech: SpeechPart,
    /// Null on a host where it is not turned on by itself, which cleans up
    /// whatever it writes down, and on one that cannot.
    pub cleanup: Option<SpeechPart>,
}

/// How one part stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechPart {
    pub standing: SpeechStanding,
    /// The bytes it needs downloaded, all told. 0 where it is not available.
    #[ts(type = "number")]
    pub bytes: u64,
    /// How many of them are on the host's disk, on or off.
    #[ts(type = "number")]
    pub here: u64,
    /// What there is to know beside its standing, as a sentence: why it is not
    /// available, why it did nothing for the last text, or, while it is ready
    /// with fewer bytes here than it needs, why its newer files did not come. A
    /// host before protocol 4.46 sends none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SpeechStanding {
    /// It does not run on the host's computer, whatever its setting says.
    Unavailable,
    Off,
    /// On, and its files are still coming. One that works with older files
    /// meanwhile is `ready`, with fewer bytes here than it needs.
    Downloading,
    Ready,
    /// On, and cannot be used: why, as a sentence.
    Failed {
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechTurnOnRequest {
    pub part: SpeechPartName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechTurnOffRequest {
    pub part: SpeechPartName,
    /// Whether what was downloaded for it goes too.
    #[serde(default)]
    pub remove: bool,
}

/// How a sound's samples are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum SoundEncoding {
    /// Signed 16-bit samples, little-endian.
    Pcm16,
    /// IMA ADPCM, a quarter of the size, for a client that is far away. Each
    /// piece can be read by itself. It begins with 4 bytes: the sample before
    /// its first, as in `pcm16`; the index into IMA's 89 steps, 0 to 88; and 1
    /// where the last code is there only to fill its byte, or 0. The codes
    /// follow, one of 4 bits for each sample, the lower half of a byte first.
    /// Added in 4.46.
    ImaAdpcm,
}

/// The form a sound comes in. Hosts take 16 kHz with one channel, in either
/// encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundForm {
    pub encoding: SoundEncoding,
    /// Samples a second.
    pub rate: u32,
    pub channels: u8,
}

impl SoundForm {
    /// What the speech model hears.
    pub const SPEECH: Self = Self {
        encoding: SoundEncoding::Pcm16,
        rate: 16_000,
        channels: 1,
    };
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechStartRequest {
    pub form: SoundForm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechStarted {
    /// The text's id, for the requests that go on with it.
    #[ts(type = "number")]
    pub id: u64,
}

/// Its `Debug` says how long the sound is, and nothing of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechSoundRequest {
    #[ts(type = "number")]
    pub id: u64,
    pub sound: Bytes,
}

/// Names a text this connection began.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechTextRequest {
    #[ts(type = "number")]
    pub id: u64,
}

/// What was said. Both are empty when nothing was. Its `Debug` says how long
/// they are, and nothing of them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeechText {
    /// What was said, with the user's own words and the names Floti knows. A
    /// host before protocol 4.46 sends what the speech model wrote.
    pub heard: String,
    /// As the user would have typed it: the one to use. The same as `heard`
    /// where there was nothing to clean up.
    pub text: String,
}

impl fmt::Debug for SpeechText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SpeechText({} and {} bytes)",
            self.heard.len(),
            self.text.len()
        )
    }
}
