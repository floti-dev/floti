//! How long a phone's connections and its openings of a chat took
//! (`timings:wanted`, `timings:add`), for a user who asked their own host to keep
//! that by making a folder for it.
//!
//! **A timing holds numbers, booleans and the fixed words of this file alone.** No
//! field is free text and one with any other field is refused, so no session,
//! name, address or message can get into one.
//!
//! Times are in milliseconds by the phone's clock, but for
//! [`OpeningTiming::host_ms`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::channel::Catalogue;

/// The most timings one `timings:add` brings.
pub const TIMINGS_AT_ONCE: usize = 100;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue.request::<TimingsWanted>().request::<TimingsAdd>();
}

request_channel! {
    /// Whether the host keeps timings now. A phone asks once on each
    /// connection, and sends none until the answer was yes. Added in 4.51.
    TimingsWanted = "timings:wanted", () => bool
}

request_channel! {
    /// Timings for the host to keep, at most [`TIMINGS_AT_ONCE`]. It answers
    /// before it has written them, with whether it still keeps timings: where it
    /// does not, it dropped them, and the phone sends no more on this
    /// connection. Added in 4.51.
    TimingsAdd = "timings:add", Vec<SentTiming> => bool
}

/// A timing as it is sent. Added in 4.51.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SentTiming {
    /// How long ago it was over.
    pub ago_ms: u32,
    pub timing: Timing,
}

/// One timing. Added in 4.51.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Timing {
    /// A connection that was made, or failed.
    Connection(ConnectionTiming),
    /// A chat the user opened.
    Opening(OpeningTiming),
}

/// A connection, until the session list had come. Added in 4.51.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionTiming {
    /// Whether the session list came. One that failed was in the last of its
    /// steps.
    pub made: bool,
    pub steps: ConnectionSteps,
    /// What came from the host meanwhile.
    #[ts(type = "number")]
    pub bytes: u64,
    /// Unknown for one that failed before a way there was found.
    pub way: TimingWay,
    /// What the phone was on when it was made, or failed.
    pub network: TimingNetwork,
}

/// How long each step of a connection took, in the order they come. One it did
/// not come to is left out. Added in 4.51.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionSteps {
    /// Looking the host's name up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lookup: Option<u32>,
    /// Reaching the computer, over TCP or from anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tcp: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key_exchange: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sign_in: Option<u32>,
    /// The handshake with the host, over SSH with running `floti connect`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub floti: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub welcome: Option<u32>,
    /// From the welcome to the first session list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub list: Option<u32>,
}

/// A session's chat, from the user's tap on it until it was drawn or they left
/// it. Every time is from the tap. A step it did not come to, or did not need, is
/// left out. Added in 4.51.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpeningTiming {
    /// Whether the phone held a connection at the tap. It may have been a dead
    /// one that nothing had told of yet.
    pub connected: bool,
    /// Whether the phone had the chat already, from before.
    pub had: bool,
    /// Until the host was asked for it: it waits for a connection, and for its
    /// turn on it. 0 for one that was asked for before the tap. Where a
    /// connection ended before it came, this is of the last that it was asked
    /// for on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub asked_ms: Option<u32>,
    /// Until the first bytes of the message that carries it came. This, `wholeMs`
    /// and `bytes` are left out too where the phone's core does not know them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub first_ms: Option<u32>,
    /// Until all of that message had come.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub whole_ms: Option<u32>,
    /// Until its rows were on the screen, or what stands there for a chat with
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub drawn_ms: Option<u32>,
    /// Until the user left it, where it was not drawn by then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub left_ms: Option<u32>,
    /// How long the host took, by its own clock: what came as
    /// [`ConversationSnapshot::took_ms`](super::sessions::ConversationSnapshot::took_ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub host_ms: Option<u32>,
    /// The size of the message that carries it as it came, which is compressed on
    /// most connections, without the little that encryption adds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub bytes: Option<u64>,
    /// As it was when the chat came, or when this ended where it did not.
    pub way: TimingWay,
    /// What the phone was on at the tap.
    pub network: TimingNetwork,
}

/// How the host was reached. Added in 4.51.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum TimingWay {
    /// By its address from anywhere or its own door, with no relay between.
    Direct,
    /// The same, through a relay.
    Relayed,
    /// By SSH to the address the user gave.
    Ssh,
    Unknown,
}

/// The kind of network a phone is on. Added in 4.51.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum TimingNetwork {
    Wifi,
    /// Mobile data.
    Mobile,
    Other,
    Unknown,
}
