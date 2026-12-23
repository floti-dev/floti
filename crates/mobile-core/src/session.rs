//! The protocol over a running `floti connect`: the Noise handshake as the
//! initiator, holding the host to a key, then `hello` and the host's welcome.
//! What `floti-host`'s own client does over a transport, without its files.

use bytes::Bytes;
use floti_protocol::message::{ClientInfo, ClientKind, Hello, Welcome};
use floti_protocol::noise::{
    Initiator, InitiatorStep, KeyPair, NoiseError, Opener, PublicKey, Sealer,
};
use floti_protocol::{FrameDecoder, Message, PROTOCOL_VERSION, UpdateSide, encode_frame};
use russh::ChannelWriteHalf;
use russh::client::Msg;

use crate::error::{ConnectError, OutOfDate};
use crate::ssh::{RemoteOutput, RemoteProgram};

/// What the app calls itself in the host's list of attached devices when it
/// has no device name to give.
const CLIENT_NAME: &str = "Floti phone";

/// How the host's key is known.
#[derive(Debug, Clone, Copy)]
pub enum HostKey {
    /// Proven at an earlier connection.
    Pinned(PublicKey),
    /// Read from the host over this SSH login (`floti connect --host-key`),
    /// and not proven yet.
    Learned(PublicKey),
}

impl HostKey {
    pub fn key(&self) -> PublicKey {
        match self {
            Self::Pinned(key) | Self::Learned(key) => *key,
        }
    }

    /// The host did not prove this key, and is known by `now` where it said so.
    pub fn not_proven(&self, now: Option<PublicKey>, at: &str) -> ConnectError {
        let at = at.to_owned();
        match self {
            Self::Pinned(key) => ConnectError::HostKeyChanged {
                at,
                pinned: key.fingerprint(),
                offered: now.map(|key| key.fingerprint()),
            },
            Self::Learned(key) => ConnectError::Failed {
                at,
                reason: format!(
                    "the host did not prove the key it is known by ({})",
                    key.fingerprint()
                ),
            },
        }
    }
}

/// The reading half of a session.
pub struct Incoming {
    output: RemoteOutput,
    opener: Opener,
    decoder: FrameDecoder,
}

/// The writing half of a session.
pub struct Outgoing {
    input: ChannelWriteHalf<Msg>,
    sealer: Sealer,
}

/// Why a handshake was not finished.
pub enum Unfinished {
    /// The host closed the connection before it answered. One holding another
    /// key does, since it cannot read the first message, and so does one that
    /// is stopping or restarting: only its key tells them apart.
    ClosedByHost,
    /// Its answer was not one the key it is held to could make.
    NotProven,
    Failed(ConnectError),
}

impl From<ConnectError> for Unfinished {
    fn from(error: ConnectError) -> Self {
        Self::Failed(error)
    }
}

/// Runs the handshake over `program`, a `floti connect`, as `device`.
pub async fn handshake(
    program: RemoteProgram,
    device: &KeyPair,
    host: &HostKey,
    at: &str,
) -> Result<(Incoming, Outgoing), Unfinished> {
    let RemoteProgram { mut output, input } = program;
    let failed = |reason: String| ConnectError::Failed {
        at: at.to_owned(),
        reason,
    };
    let (mut initiator, first) =
        Initiator::start(device, &host.key()).map_err(|err| failed(err.to_string()))?;
    // A program that has already ended reads nothing; how it ended says why.
    let _ = input.data_bytes(first).await;
    loop {
        let Some(data) = output.next().await else {
            // `floti connect` ends well when the host closes.
            return Err(match output.status() {
                Some(0) => Unfinished::ClosedByHost,
                _ => output.failure(at).into(),
            });
        };
        match initiator.push(&data) {
            Ok(InitiatorStep::Pending(next)) => initiator = next,
            Ok(InitiatorStep::Done { transport, used }) => {
                let (sealer, mut opener) = transport.split();
                let mut decoder = FrameDecoder::new();
                let rest = opener
                    .open(&data[used..])
                    .map_err(|err| failed(err.to_string()))?;
                decoder.push(&rest);
                return Ok((
                    Incoming {
                        output,
                        opener,
                        decoder,
                    },
                    Outgoing { input, sealer },
                ));
            }
            Err(NoiseError::HostNotProven) => return Err(Unfinished::NotProven),
            Err(err) => return Err(failed(err.to_string()).into()),
        }
    }
}

/// Why a message was not sent.
pub enum SendError {
    /// It has no frame, as one too large does not. Nothing was sent, and the
    /// next message can be.
    NoFrame(String),
    /// The connection has ended, which the reading half says more about.
    Ended,
}

/// Says `hello` as the phone called `device_name`, which draws what
/// `capabilities` name, and is welcomed.
pub async fn say_hello(
    incoming: &mut Incoming,
    outgoing: &mut Outgoing,
    device_name: Option<String>,
    capabilities: Vec<String>,
    at: &str,
) -> Result<Welcome, ConnectError> {
    let failed = |reason: String| ConnectError::Failed {
        at: at.to_owned(),
        reason,
    };
    let hello = Message::Hello(Hello {
        protocol: PROTOCOL_VERSION,
        client: ClientInfo {
            name: CLIENT_NAME.to_owned(),
            kind: ClientKind::Phone,
            device_name,
        },
        capabilities,
    });
    match outgoing.send(&hello).await {
        // How the program ended says why.
        Ok(()) | Err(SendError::Ended) => {}
        Err(SendError::NoFrame(reason)) => return Err(failed(reason)),
    }
    match incoming.next(|| {}).await.map_err(failed)? {
        Some(Message::Welcome(welcome)) => Ok(welcome),
        Some(Message::Refused(refused)) => Err(ConnectError::VersionMismatch {
            at: at.to_owned(),
            reason: refused.message,
            update: match refused.update {
                UpdateSide::Client => OutOfDate::App,
                UpdateSide::Host => OutOfDate::Host,
            },
        }),
        Some(_) => Err(failed(
            "the host answered `hello` with something else".to_owned(),
        )),
        None => Err(incoming.output.failure(at)),
    }
}

impl Incoming {
    /// The next message from the host, or `None` once the connection has
    /// ended. An error is the end of it too. `heard` is called for whatever
    /// comes meanwhile: a long message takes a while.
    pub async fn next(&mut self, heard: impl Fn()) -> Result<Option<Message>, String> {
        loop {
            if let Some(message) = self.decoder.next_message().map_err(|err| err.to_string())? {
                return Ok(Some(message));
            }
            let Some(data) = self.output.next().await else {
                self.opener.finish().map_err(|err| err.to_string())?;
                self.decoder.finish().map_err(|err| err.to_string())?;
                return Ok(None);
            };
            heard();
            let opened = self.opener.open(&data).map_err(|err| err.to_string())?;
            self.decoder.push(&opened);
        }
    }

    /// Whether the host closed the connection, which `floti connect` then
    /// ends well for, rather than the connection breaking.
    pub fn closed_by_host(&self) -> bool {
        self.output.status() == Some(0)
    }
}

impl Outgoing {
    /// Sends one message, sealed.
    pub async fn send(&mut self, message: &Message) -> Result<(), SendError> {
        let frame = encode_frame(message).map_err(|err| SendError::NoFrame(err.to_string()))?;
        let sealed = self.sealer.seal(&frame).map_err(|_| SendError::Ended)?;
        self.input
            .data_bytes(Bytes::from(sealed))
            .await
            .map_err(|_| SendError::Ended)
    }

    /// Ends the connection's input, which `floti connect` reads as the
    /// client leaving.
    pub async fn finish(&self) {
        // A connection already gone has no input to end.
        let _ = self.input.eof().await;
    }
}
