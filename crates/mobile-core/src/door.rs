//! The host's own door ([`HostWire`](floti_protocol::channels::route::HostWire)):
//! the way in for a phone that was added by a code. The protocol goes straight
//! to the host over the route, with no SSH server between, and starts no host
//! that is not running.
//!
//! The code's secret goes with the first connection alone. From then on the
//! host knows the phone by its device key.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use bytes::{Bytes, BytesMut};
use floti_protocol::phone_code::{BadPhoneCode, CODE_SECRET_LEN, PhoneCode};
use floti_route::{
    Closing, DialError, DoorRefusal, Kept, LastTime, RouteStream, Trying, Visit, dial_host,
    dial_known,
};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use crate::connection::invalid;
use crate::error::{CodeError, ConnectError};
use crate::heard::Heard;
use crate::listeners::CloseReason;
use crate::steps::{Step, Steps};
use crate::ways::{NotThrough, until_there};

/// What errors call a host with no address of its own.
pub(crate) const AT: &str = "the computer";

/// The most that is read at once.
const READ: usize = 64 * 1024;

/// Where a host's own door is, as the app keeps it. It is not to be shown, and
/// its `Debug` says nothing of it.
#[derive(Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Door {
    /// The public key the host's end of the route proves, as 64 hex digits.
    pub endpoint: String,
    /// The URLs of the relays the host may be joined to, or none for the
    /// public ones.
    pub relays: Vec<String>,
}

impl fmt::Debug for Door {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Door(..)")
    }
}

/// What a code says: all the first connection to its host needs.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostCode {
    pub door: Door,
    /// The key to pin for the host, as [`Pins`](crate::Pins) has it.
    pub floti_host_key: String,
    /// What lets the phone in the first time, as 64 hex digits. It works once.
    pub secret: String,
}

impl fmt::Debug for HostCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HostCode(..)")
    }
}

/// Reads a code that was scanned, or pasted as text.
#[uniffi::export]
pub fn read_code(text: &str) -> Result<HostCode, CodeError> {
    let code = PhoneCode::parse(text).map_err(|bad| match bad {
        BadPhoneCode::NotOne => CodeError::NotACode,
        BadPhoneCode::Newer => CodeError::Newer,
    })?;
    Ok(HostCode {
        door: Door {
            endpoint: to_hex(&code.endpoint),
            relays: code.relays.clone(),
        },
        floti_host_key: code.host.to_hex(),
        secret: to_hex(&code.secret),
    })
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (byte, at) in bytes.iter_mut().zip((0..).step_by(2)) {
        *byte = u8::from_str_radix(&text[at..at + 2], 16).ok()?;
    }
    Some(bytes)
}

/// What the phone went to its hosts' doors from last, until the app ends or a
/// host goes ([`door_let_go`]).
static KEPT: LazyLock<Kept> = LazyLock::new(Kept::default);

/// A door to go to, checked.
pub struct DoorTarget {
    endpoint: [u8; 32],
    relays: Vec<String>,
    secret: Option<Zeroizing<[u8; CODE_SECRET_LEN]>>,
    visit: Visit<'static>,
}

/// Lets go of what the phone goes to the door `endpoint` from: its host was
/// removed, or has another door now. A connection to it that is still being made
/// leaves nothing behind either.
#[uniffi::export]
pub fn door_let_go(endpoint: &str) {
    if let Some(endpoint) = from_hex(endpoint) {
        KEPT.forget(&endpoint);
    }
}

impl DoorTarget {
    /// `door`, with a code's `secret` where the host does not know the phone.
    pub fn new(door: Door, secret: Option<String>) -> Result<Self, ConnectError> {
        let endpoint = from_hex(&door.endpoint)
            .ok_or_else(|| invalid("the key of the host's door does not parse"))?;
        let secret = secret.map(Zeroizing::new).map(|secret| {
            from_hex(&secret)
                .map(Zeroizing::new)
                .ok_or_else(|| invalid("the code's secret does not parse"))
        });
        Ok(Self {
            endpoint,
            relays: door.relays,
            secret: secret.transpose()?,
            visit: KEPT.visit(),
        })
    }

    /// Goes there, the ways that led there `last` first, and tries
    /// again until it is dropped: a host that is away says nothing. It has not
    /// let the phone in yet, which only its answer to the handshake says.
    ///
    /// `first` may go along with the first packet, as [`dial_known`] says. The
    /// answer is whether it has been said.
    pub async fn reach(
        &self,
        first: &[u8],
        last: &LastTime,
        steps: &Steps,
        heard: &Arc<Heard>,
    ) -> Result<(RouteStream, bool), ConnectError> {
        steps.begin(Step::Tcp);
        // What a try that came to nothing said may have come there, and the host
        // answers it only once.
        let untold = &AtomicBool::new(true);
        let dial = |heard: Arc<Heard>| async move {
            let trying = Trying {
                last: Some(last),
                heard: Some(&|| heard.note(0)),
            };
            let (endpoint, relays) = (&self.endpoint, &self.relays);
            let dialled = if let Some(secret) = self.secret.as_deref() {
                let dialled = dial_host(endpoint, relays, Some(secret), trying).await;
                dialled.map(|stream| (stream, false))
            } else {
                let first = if untold.swap(false, Ordering::Relaxed) {
                    first
                } else {
                    &[]
                };
                dial_known(endpoint, relays, first, self.visit, trying).await
            };
            dialled.map_err(|error| match error {
                DialError::BadAddress(_) => NotThrough::Never,
                _ => NotThrough::Again,
            })
        };
        until_there(dial, heard)
            .await
            .ok_or_else(|| invalid("the host's door is at no address"))
    }
}

/// What is said by `stream` and what is heard by it, which `heard` is told of.
pub fn halves(stream: RouteStream, heard: Arc<Heard>) -> (DoorOutput, DoorInput) {
    let closing = stream.closing();
    let (read, write) = tokio::io::split(stream);
    let (ending, ended) = oneshot::channel();
    let output = DoorOutput {
        read,
        heard,
        closing,
        finished: false,
        _ending: ending,
    };
    (output, DoorInput { write, ended })
}

/// What the host says.
pub struct DoorOutput {
    read: ReadHalf<RouteStream>,
    heard: Arc<Heard>,
    closing: Closing,
    /// The host ended what it says, rather than the connection breaking.
    finished: bool,
    /// Dropped with this, which is how the other half hears of it.
    _ending: oneshot::Sender<()>,
}

impl DoorOutput {
    /// The next bytes, or `None` once it has ended.
    pub async fn next(&mut self) -> Option<Bytes> {
        let mut data = BytesMut::with_capacity(READ);
        match self.read.read_buf(&mut data).await {
            Ok(0) => {
                self.finished = true;
                None
            }
            Ok(read) => {
                self.heard.note(read);
                Some(data.freeze())
            }
            Err(_) => None,
        }
    }

    /// Whether the host ended it without a word against the phone.
    pub fn closed_by_host(&self) -> bool {
        self.finished && self.closing.refusal().is_none()
    }

    /// Whether the host, which has not answered yet, turned the phone away
    /// without a word against it.
    pub fn turned_away(&self) -> bool {
        self.closing.refusal().is_none() && (self.finished || self.closing.by_host())
    }

    /// Whether the host ended it because it could not read the first message:
    /// it holds another key than the one the message was made for, or is older
    /// than what the message had in it.
    pub fn could_not_read(&self) -> bool {
        self.closing.refusal() == Some(DoorRefusal::OtherKey)
    }

    /// What the host has against the phone, once it has ended.
    pub fn refusal(&self) -> Option<ConnectError> {
        refused(self.closing.refusal()?)
    }

    /// Why it ended before the host had answered.
    pub fn failure(&self) -> ConnectError {
        self.refusal().unwrap_or_else(|| ConnectError::Failed {
            at: AT.to_owned(),
            reason: "the connection ended before the host answered".to_owned(),
        })
    }

    /// Why a connection that was made ended. `reason` is what was read last,
    /// where it made no sense.
    pub fn close_reason(&self, reason: Option<String>) -> CloseReason {
        let lost = |reason: String| CloseReason::Lost { reason };
        match (self.closing.refusal(), reason) {
            (Some(DoorRefusal::NotLetIn), _) => CloseReason::Removed,
            (Some(refusal), _) => lost(refusal.to_string()),
            (None, Some(reason)) => lost(reason),
            (None, None) if self.finished => CloseReason::HostClosed,
            (None, None) => lost("the connection ended".to_owned()),
        }
    }
}

/// `None` for what says nothing of the phone.
fn refused(refusal: DoorRefusal) -> Option<ConnectError> {
    let at = AT.to_owned();
    match refusal {
        DoorRefusal::NotLetIn => Some(ConnectError::NotLetIn { at }),
        DoorRefusal::CodeSpent => Some(ConnectError::CodeSpent { at }),
        DoorRefusal::Full => Some(ConnectError::HostFull { at }),
        DoorRefusal::OtherKey => None,
    }
}

/// What is said to the host.
pub struct DoorInput {
    write: WriteHalf<RouteStream>,
    ended: oneshot::Receiver<()>,
}

impl DoorInput {
    /// False when the connection has ended.
    pub async fn send(&mut self, data: &[u8]) -> bool {
        self.write.write_all(data).await.is_ok()
    }

    /// Says that nothing more comes, and waits for the host to have read what
    /// did, which it then ends its half for. Dropped at once, the connection
    /// would take what is still on its way with it.
    pub async fn finish(&mut self) {
        if self.write.shutdown().await.is_ok() {
            // An error is the other half's end, too.
            let _ = (&mut self.ended).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::noise::PublicKey;

    use super::*;

    #[test]
    fn a_code_is_read_into_what_the_first_connection_takes() {
        let made = PhoneCode {
            endpoint: [1; 32],
            host: PublicKey::from_bytes([2; 32]),
            secret: [0xAB; 32],
            relays: vec!["https://relay.example/".to_owned()],
        };
        let code = read_code(&made.text()).unwrap();
        let expected = HostCode {
            door: Door {
                endpoint: "01".repeat(32),
                relays: made.relays.clone(),
            },
            floti_host_key: "02".repeat(32),
            secret: "ab".repeat(32),
        };
        assert_eq!(code, expected);
        assert_eq!(format!("{code:?} {:?}", code.door), "HostCode(..) Door(..)");
        let target = DoorTarget::new(code.door, Some(code.secret)).unwrap();
        assert_eq!(target.endpoint, made.endpoint);
        assert_eq!(target.secret.as_deref(), Some(&made.secret));
        assert_eq!(target.relays, made.relays);

        assert_eq!(read_code("https://floti.dev"), Err(CodeError::NotACode));
        assert_eq!(read_code("floti:2:AAAA"), Err(CodeError::Newer));
    }

    #[test]
    fn a_full_host_is_told_apart_from_one_that_does_not_let_the_phone_in() {
        let at = AT.to_owned();
        let full = Some(ConnectError::HostFull { at });
        assert_eq!(refused(DoorRefusal::Full), full);
        assert_eq!(refused(DoorRefusal::OtherKey), None);
    }

    #[test]
    fn a_door_or_a_secret_that_does_not_parse_is_refused() {
        let door = |endpoint: &str| Door {
            endpoint: endpoint.to_owned(),
            relays: Vec::new(),
        };
        let good = "01".repeat(32);
        assert!(DoorTarget::new(door(&good), None).is_ok());
        let not_ascii = format!("{}é", "0".repeat(62));
        for bad in ["", "01", &"0g".repeat(32), &"+1".repeat(32), &not_ascii] {
            let refused = [
                DoorTarget::new(door(bad), None),
                DoorTarget::new(door(&good), Some(bad.to_owned())),
            ];
            for refused in refused {
                let error = refused.err();
                assert!(
                    matches!(error, Some(ConnectError::InvalidOptions { .. })),
                    "{bad:?}"
                );
            }
        }
    }
}
