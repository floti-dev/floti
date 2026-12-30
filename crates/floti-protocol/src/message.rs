//! The message envelope: everything that crosses a connection.
//!
//! Three kinds of traffic share one connection. Requests get a response or an
//! error. Subscriptions get a snapshot, when the channel carries state, and
//! then numbered events. Byte streams carry terminal input and output under
//! credit-based flow control. A channel's payload travels as an untyped CBOR
//! value here and is decoded against the channel's declared type by
//! [`crate::channel`], so a payload that does not fit costs one error reply,
//! not the connection.
//!
//! `hello` and `refused` are frozen across majors: their fields are never
//! renamed or removed, so any client, however old, can read why it was
//! refused. So are the restart frames (`restartAsk`, `restart` and their
//! answer `restartState`), which a client sends in place of `hello`: a client
//! can ask a host it is too new or too old for what restarting it would end,
//! and restart it.

use std::fmt;
use std::io;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::backend::{BackendDescriptor, BackendId, Support, feature_table};
use crate::bytes::Bytes;
use crate::capability::Capability;
use crate::version::{ProtocolVersion, UpdateSide};

/// A channel payload before it is decoded against the channel's type.
pub type Payload = ciborium::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Message {
    Hello(Hello),
    Welcome(Welcome),
    Refused(Refused),
    Request(Request),
    Response(Response),
    Error(ErrorReply),
    Subscribe(Subscribe),
    Unsubscribe(Unsubscribe),
    SubscriptionError(SubscriptionError),
    Snapshot(Snapshot),
    Event(Event),
    StreamOpen(StreamOpen),
    StreamData(StreamData),
    StreamCredit(StreamCredit),
    StreamClose(StreamClose),
    RestartAsk(RestartAsk),
    Restart(Restart),
    RestartState(RestartState),
    TerminalState(TerminalState),
    TerminalHistory(TerminalHistory),
}

/// Sent in place of `hello`: asks the host what restarting it for an update
/// would mean, answered with [`RestartState`], after which the host closes
/// the connection. It takes no protocol version, so a client on any version
/// the host would refuse can still ask. Frozen across majors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestartAsk {
    pub client: ClientInfo,
}

/// Sent in place of `hello`: the host lets go of its session keeper, leaving
/// every session and plain terminal running in it, answers with
/// [`RestartState`], closes the connection and exits, as a crash would leave
/// things, so the next host takes the keeper back. A host without a keeper
/// stops as a stop for an update does. Frozen across majors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Restart {
    pub client: ClientInfo,
}

/// The host's answer to [`RestartAsk`] and [`Restart`]. Frozen across
/// majors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestartState {
    /// The host program's own version, such as "2.4.1".
    pub host_version: String,
    /// The protocol version the host speaks.
    pub protocol: ProtocolVersion,
    /// How many sessions it runs.
    pub sessions: u32,
    /// The link version of the session keeper it holds them in, or none when
    /// it runs no keeper. A host built with this link version takes that
    /// keeper back.
    pub keeper_link: Option<u32>,
}

/// The client's first message. Frozen across majors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub protocol: ProtocolVersion,
    pub client: ClientInfo,
    /// Capability names. Names the host does not know are ignored.
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    /// What the client calls itself, such as "Floti desktop 3.0.0".
    pub name: String,
    pub kind: ClientKind,
    /// The name of the device it runs on, such as the computer's name, shown
    /// in every client's list of attached devices. Absent, the list shows
    /// `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub device_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClientKind {
    Desktop,
    Tui,
    Phone,
    Website,
    /// A kind this version does not know.
    #[serde(other)]
    Other,
}

/// The host's answer to an accepted `hello`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Welcome {
    /// The version this connection speaks.
    pub protocol: ProtocolVersion,
    /// The host program's own version, such as "0.4.1".
    pub host_version: String,
    /// The capabilities the host accepted: those the client declared that
    /// the host knows.
    pub capabilities: Vec<Capability>,
    /// Every backend the host can run, with the features it declares.
    pub backends: Vec<BackendDescriptor>,
    /// Whether this connection reached the host from another computer,
    /// through `floti connect`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub away: bool,
    /// The fingerprint of the device this connection proved, as
    /// `devices:attached` names it, so a client can tell its own row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub device: Option<String>,
    /// The name the user knows the host's computer by, such as "Build box".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub computer: Option<String>,
}

impl Welcome {
    pub fn backend(&self, id: &BackendId) -> Option<&BackendDescriptor> {
        self.backends.iter().find(|backend| &backend.id == id)
    }

    /// Whether `backend` declares `feature`. A backend the host did not
    /// describe declares nothing.
    pub fn support(&self, backend: &BackendId, feature: crate::backend::BackendFeature) -> Support {
        self.backend(backend)
            .map_or(Support::Unknown, |descriptor| descriptor.support(feature))
    }

    /// Every feature with its support for `backend`; see [`feature_table`].
    pub fn feature_table(
        &self,
        backend: &BackendId,
    ) -> [(crate::backend::BackendFeature, Support); 8] {
        feature_table(self.backend(backend))
    }
}

/// The host's answer to a `hello` it cannot accept. Frozen across majors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Refused {
    /// The host's version.
    pub host: ProtocolVersion,
    /// The version the client said.
    pub client: ProtocolVersion,
    pub update: UpdateSide,
    /// A sentence naming both versions and which side to update.
    pub message: String,
}

/// A call on a request channel.
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// Chosen by the client, unique among its requests in flight.
    #[ts(type = "number")]
    pub id: u64,
    pub channel: String,
    #[schemars(with = "serde_json::Value")]
    #[ts(type = "unknown")]
    pub payload: Payload,
}

/// The answer to a request.
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    #[ts(type = "number")]
    pub id: u64,
    #[schemars(with = "serde_json::Value")]
    #[ts(type = "unknown")]
    pub payload: Payload,
}

/// What is asked is never printed: it may be what somebody said or typed.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("id", &self.id)
            .field("channel", &self.channel)
            .field("payload", &Size(&self.payload))
            .finish()
    }
}

/// Nor is what is answered.
impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("id", &self.id)
            .field("payload", &Size(&self.payload))
            .finish()
    }
}

/// Prints how long a payload is on the wire, and nothing in it.
struct Size<'a>(&'a Payload);

impl fmt::Debug for Size<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut counted = Counted(0);
        ciborium::into_writer(self.0, &mut counted).map_err(|_| fmt::Error)?;
        write!(f, "{} bytes", counted.0)
    }
}

/// Counts what is written to it.
struct Counted(usize);

impl io::Write for Counted {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A request that failed. The connection stays open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ErrorReply {
    /// The request it answers.
    #[ts(type = "number")]
    pub id: u64,
    /// The channel the request named, as it named it.
    pub channel: String,
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The protocol has no channel by that name.
    UnknownChannel,
    /// The channel exists but is not a request channel.
    NotARequest,
    /// The payload does not fit the channel's type.
    BadPayload,
    /// The host declares the channel but does not serve it.
    Unavailable,
    /// The host tried and failed; the message says why.
    Failed,
    /// The channel needs a capability the client did not declare at connect;
    /// the message names it.
    MissingCapability,
    /// A subscription names a channel that is not an event channel.
    NotAnEvent,
    /// A code this version does not know.
    #[serde(other)]
    Other,
}

/// Start receiving an event channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Subscribe {
    /// Chosen by the client; every snapshot and event for it carries it.
    #[ts(type = "number")]
    pub subscription: u64,
    pub channel: String,
    /// Which of a keyed channel's topics to follow, in the type the channel
    /// declares: each is a subscription of its own, with its own snapshot and
    /// numbers. Left out on every other channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<serde_json::Value>")]
    #[ts(optional, type = "unknown")]
    pub key: Option<Payload>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Unsubscribe {
    #[ts(type = "number")]
    pub subscription: u64,
}

/// A subscription the host did not start, and why. Nothing is ever sent for
/// it; the client may subscribe again under the same number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionError {
    /// The subscription it refuses.
    #[ts(type = "number")]
    pub subscription: u64,
    /// The channel the subscription named, as it named it.
    pub channel: String,
    pub code: ErrorCode,
    pub message: String,
}

/// The whole current state of a channel that carries state, sent first on
/// every subscription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[ts(type = "number")]
    pub subscription: u64,
    /// The number of the last event this state includes. The next event is
    /// `seq + 1`.
    #[ts(type = "number")]
    pub seq: u64,
    #[schemars(with = "serde_json::Value")]
    #[ts(type = "unknown")]
    pub state: Payload,
}

/// One numbered event. A client that sees a number other than the one it
/// expects has missed one, and resubscribes for a fresh snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    #[ts(type = "number")]
    pub subscription: u64,
    #[ts(type = "number")]
    pub seq: u64,
    #[schemars(with = "serde_json::Value")]
    #[ts(type = "unknown")]
    pub payload: Payload,
}

/// Open a byte stream on a stream channel. Each direction starts with
/// `DEFAULT_INITIAL_CREDIT` bytes of credit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct StreamOpen {
    /// Chosen by the side that opens it.
    #[ts(type = "number")]
    pub stream: u64,
    pub channel: String,
    /// What to open, typed by the channel.
    #[schemars(with = "serde_json::Value")]
    #[ts(type = "unknown")]
    pub params: Payload,
}

/// Bytes on a stream, never more than the receiver's credit allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct StreamData {
    #[ts(type = "number")]
    pub stream: u64,
    pub data: Bytes,
}

/// More credit from a stream's receiver: the sender may send `bytes` more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct StreamCredit {
    #[ts(type = "number")]
    pub stream: u64,
    #[ts(type = "number")]
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct StreamClose {
    #[ts(type = "number")]
    pub stream: u64,
    /// Why, when it did not end normally.
    pub reason: Option<String>,
}

/// A place in a terminal's output, for a client that follows it (protocol
/// 4.23): what `follow.from` takes the stream up from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalPosition {
    /// Names one host process's hold of the terminal. It means nothing else,
    /// and is another after the host restarts.
    pub run: String,
    /// How much the program had written there, in bytes. A size change moves
    /// it as well, so a client takes the offset each `terminalState` gives and
    /// adds only the bytes it has applied since.
    #[ts(type = "number")]
    pub offset: u64,
}

/// Where a followed terminal stands, sent in order with its stream's data: it
/// holds for the bytes after it. Sent first on the stream, whenever the
/// terminal's size or `answers` changes, and when a client that fell behind is
/// caught up. Only a stream opened with `follow` has any (protocol 4.23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalState {
    #[ts(type = "number")]
    pub stream: u64,
    /// Where the terminal is now, or once `fill` has been applied.
    pub position: TerminalPosition,
    pub cols: u16,
    pub rows: u16,
    /// Whether this client's terminal is the one that answers what the program
    /// asks of its terminal (its cursor, its colours, what it is). Only what
    /// comes live is to be answered, never what a fill or a history holds.
    pub answers: bool,
    /// What the next bytes are when they are not the program's next output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fill: Option<TerminalFill>,
}

/// The next `bytes` bytes of a followed stream, which bring the client's
/// terminal to where the program's is. A fill ends whatever an earlier one
/// began, its history included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalFill {
    pub kind: TerminalFillKind,
    #[ts(type = "number")]
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum TerminalFillKind {
    /// Draws the whole terminal, its history included, in an empty one of the
    /// size given.
    Whole,
    /// Draws the visible screen in an empty terminal of the size given. The
    /// history follows in `terminalHistory`.
    Screen,
    /// What the program wrote since the position the client gave, for the
    /// terminal it kept.
    Missed,
}

/// A piece of what draws a followed terminal whole, as it was at the `screen`
/// fill before it: it comes between the live output, and counts against the
/// stream's credit as `streamData` does. Drawn in a second terminal of that
/// fill's size, with everything the stream brought after the fill applied to
/// it, it takes the place of the first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct TerminalHistory {
    #[ts(type = "number")]
    pub stream: u64,
    pub data: Bytes,
    /// Whether this is the last piece.
    pub last: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_and_answered_is_never_printed() {
        let said = || {
            Payload::Array(vec![
                Payload::Text("a secret".into()),
                Payload::Bytes(vec![7; 9]),
            ])
        };
        let request = Message::Request(Request {
            id: 4,
            channel: "speech:sound".into(),
            payload: said(),
        });
        assert_eq!(
            format!("{request:?}"),
            r#"Request(Request { id: 4, channel: "speech:sound", payload: 20 bytes })"#
        );
        let response = Message::Response(Response {
            id: 4,
            payload: said(),
        });
        assert_eq!(
            format!("{response:?}"),
            "Response(Response { id: 4, payload: 20 bytes })"
        );
    }
}
