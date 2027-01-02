//! The protocol over a running `floti connect`, or by the host's own door: the
//! Noise handshake as the initiator, holding the host to a key, then `hello`
//! and the host's welcome.
//! What `floti-host`'s own client does over a transport, without its files.

use bytes::Bytes;
use floti_protocol::channel::RequestChannel as _;
use floti_protocol::channels::host::HostPing;
use floti_protocol::message::{ClientInfo, ClientKind, Hello, Payload, Request, Welcome};
use floti_protocol::noise::{
    Initiator, InitiatorStep, KeyPair, NoiseError, Opener, PublicKey, Sealer,
};
use floti_protocol::{Capability, FrameDecoder, Framing, Message, PROTOCOL_VERSION, UpdateSide};
use russh::ChannelWriteHalf;
use russh::client::Msg;

use crate::door::{DoorInput, DoorOutput};
use crate::error::{ConnectError, OutOfDate};
use crate::heard::{Arrivals, Arrived};
use crate::listeners::CloseReason;
use crate::ssh::{RemoteOutput, RemoteProgram};

/// What the app calls itself in the host's list of attached devices when it
/// has no device name to give.
const CLIENT_NAME: &str = "Floti phone";

/// How the host's key is known.
#[derive(Debug, Clone, Copy)]
pub enum HostKey {
    /// Proven at an earlier connection, or named by a code.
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

/// What comes from the host.
pub enum Output {
    /// Through `floti connect`.
    Program(RemoteOutput),
    Door(DoorOutput),
}

impl Output {
    /// The next bytes, or `None` once it has ended.
    async fn next(&mut self) -> Option<Bytes> {
        match self {
            Self::Program(output) => output.next().await,
            Self::Door(output) => output.next().await,
        }
    }

    /// Whether the host, which has not answered yet, closed the connection and
    /// gave no reason, rather than the connection breaking.
    fn turned_away(&self) -> bool {
        match self {
            Self::Program(_) => self.closed_by_host(),
            Self::Door(output) => output.turned_away(),
        }
    }

    /// Whether the host closed the connection, which `floti connect` then ends
    /// well for, rather than the connection breaking.
    fn closed_by_host(&self) -> bool {
        match self {
            Self::Program(output) => output.status() == Some(0),
            Self::Door(output) => output.closed_by_host(),
        }
    }

    /// Whether the host says that it could not read the first message. Over SSH
    /// it only closes.
    fn could_not_read(&self) -> bool {
        match self {
            Self::Program(_) => false,
            Self::Door(output) => output.could_not_read(),
        }
    }

    /// Why it ended before the host had answered.
    fn failure(&self, at: &str) -> ConnectError {
        match self {
            Self::Program(output) => output.failure(at),
            Self::Door(output) => output.failure(),
        }
    }

    /// What the host has against the phone, once it has ended. Over SSH, only
    /// the server says who comes in.
    fn refusal(&self) -> Option<ConnectError> {
        match self {
            Self::Program(_) => None,
            Self::Door(output) => output.refusal(),
        }
    }
}

/// What goes to the host.
pub enum Input {
    Program(ChannelWriteHalf<Msg>),
    Door(DoorInput),
}

impl Input {
    /// False when the connection has ended.
    async fn send(&mut self, data: Vec<u8>) -> bool {
        match self {
            Self::Program(input) => input.data_bytes(Bytes::from(data)).await.is_ok(),
            Self::Door(input) => input.send(&data).await,
        }
    }

    async fn finish(&mut self) {
        match self {
            // A connection already gone has no input to end.
            Self::Program(input) => {
                let _ = input.eof().await;
            }
            Self::Door(input) => input.finish().await,
        }
    }
}

impl From<RemoteProgram> for (Output, Input) {
    fn from(RemoteProgram { output, input }: RemoteProgram) -> Self {
        (Output::Program(output), Input::Program(input))
    }
}

/// The reading half of a session.
pub struct Incoming {
    output: Output,
    opener: Opener,
    decoder: FrameDecoder,
    arrivals: Arrivals,
}

/// The writing half of a session.
pub struct Outgoing {
    input: Input,
    sealer: Sealer,
    framing: Framing,
}

/// Why a handshake was not finished.
pub enum Unfinished {
    /// The host closed the connection before it answered. One holding another
    /// key does, since it cannot read the first message, and so does one that
    /// is stopping or restarting: only its key tells them apart.
    ClosedByHost,
    /// It said that it could not read the first message. It holds another key,
    /// or is older than what the message had in it.
    Unread,
    /// Its answer was not one the key it is held to could make.
    NotProven,
    Failed(ConnectError),
}

impl From<ConnectError> for Unfinished {
    fn from(error: ConnectError) -> Self {
        Self::Failed(error)
    }
}

/// Begins a handshake with `host` as `device`, and answers its first message
/// too. `early` goes in that, where it is not empty ([`floti_protocol::early`]).
pub fn begin(
    device: &KeyPair,
    host: &HostKey,
    early: &[u8],
    at: &str,
) -> Result<(Initiator, Vec<u8>), ConnectError> {
    Initiator::start_early(device, &host.key(), early).map_err(|err| ConnectError::Failed {
        at: at.to_owned(),
        reason: err.to_string(),
    })
}

/// Runs the handshake with the host at the other end of `through`, which
/// `initiator` began. `first` is what is still to be said of its first message.
pub async fn handshake(
    through: impl Into<(Output, Input)>,
    mut initiator: Initiator,
    first: Vec<u8>,
    at: &str,
) -> Result<(Incoming, Outgoing), Unfinished> {
    let (mut output, mut input) = through.into();
    let failed = |reason: String| ConnectError::Failed {
        at: at.to_owned(),
        reason,
    };
    if !first.is_empty() {
        // One that has already ended takes nothing; how it ended says why.
        let _ = input.send(first).await;
    }
    loop {
        let Some(data) = output.next().await else {
            return Err(if output.turned_away() {
                Unfinished::ClosedByHost
            } else if output.could_not_read() {
                Unfinished::Unread
            } else {
                output.failure(at).into()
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
                        arrivals: Arrivals::new(),
                    },
                    Outgoing {
                        input,
                        sealer,
                        framing: Framing::Plain,
                    },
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

/// The `hello` of the phone called `device_name`, which draws what
/// `capabilities` name.
pub fn hello(device_name: Option<String>, mut capabilities: Vec<String>) -> Hello {
    let own = [Capability::Compressed, Capability::Early];
    capabilities.extend(own.map(|each| each.name().to_owned()));
    Hello {
        protocol: PROTOCOL_VERSION,
        client: ClientInfo {
            name: CLIENT_NAME.to_owned(),
            kind: ClientKind::Phone,
            device_name,
        },
        capabilities,
    }
}

/// Says `hello`, and is [`welcomed`].
pub async fn say_hello(
    incoming: &mut Incoming,
    outgoing: &mut Outgoing,
    hello: Hello,
    at: &str,
) -> Result<Welcome, ConnectError> {
    match outgoing.send(&Message::Hello(hello)).await {
        // How it ended says why.
        Ok(()) | Err(SendError::Ended) => {}
        Err(SendError::NoFrame(reason)) => {
            return Err(ConnectError::Failed {
                at: at.to_owned(),
                reason,
            });
        }
    }
    welcomed(incoming, outgoing, at).await
}

/// Says something on the session whose first message had `hello` in it, and is
/// [`welcomed`]. That first message may have been anybody's copy: the phone is in
/// only once the host has this.
pub async fn say_it_is_here(
    incoming: &mut Incoming,
    outgoing: &mut Outgoing,
    at: &str,
) -> Result<Welcome, ConnectError> {
    let ping = Message::Request(Request {
        // No request of the app's has this number, so nobody hears the answer.
        id: 0,
        channel: HostPing::NAME.to_owned(),
        payload: Payload::Null,
    });
    // How it ended, where it has, the welcome says.
    let _ = outgoing.send(&ping).await;
    welcomed(incoming, outgoing, at).await
}

/// Waits for the host's welcome. What follows is compressed, where the host
/// can.
async fn welcomed(
    incoming: &mut Incoming,
    outgoing: &mut Outgoing,
    at: &str,
) -> Result<Welcome, ConnectError> {
    let failed = |reason: String| ConnectError::Failed {
        at: at.to_owned(),
        reason,
    };
    match incoming.next(|| {}).await {
        Ok(Some(Message::Welcome(welcome))) => {
            outgoing.framing = Framing::agreed(&welcome.capabilities);
            incoming.decoder.reads(outgoing.framing);
            Ok(welcome)
        }
        Ok(Some(Message::Refused(refused))) => Err(ConnectError::VersionMismatch {
            at: at.to_owned(),
            reason: refused.message,
            update: match refused.update {
                UpdateSide::Client => OutOfDate::App,
                UpdateSide::Host => OutOfDate::Host,
            },
        }),
        Ok(Some(_)) => Err(failed(
            "the host answered `hello` with something else".to_owned(),
        )),
        Ok(None) => Err(incoming.output.failure(at)),
        // One that puts the phone out may do so in the middle of a message.
        Err(reason) => Err(incoming.output.refusal().unwrap_or_else(|| failed(reason))),
    }
}

impl Incoming {
    /// The next message from the host, or `None` once the connection has
    /// ended. An error is the end of it too. `heard` is called for whatever
    /// comes meanwhile: a long message takes a while.
    pub async fn next(&mut self, heard: impl Fn()) -> Result<Option<Message>, String> {
        let next = self.next_arrived(heard).await?;
        Ok(next.map(|(message, _)| message))
    }

    /// [`next`](Self::next), and when it came.
    pub async fn next_arrived(
        &mut self,
        heard: impl Fn(),
    ) -> Result<Option<(Message, Arrived)>, String> {
        loop {
            let unread = self.decoder.buffered();
            if let Some(message) = self.decoder.next_message().map_err(|err| err.to_string())? {
                let size = unread - self.decoder.buffered();
                return Ok(Some((message, self.arrivals.message(size))));
            }
            let Some(data) = self.output.next().await else {
                self.opener.finish().map_err(|err| err.to_string())?;
                self.decoder.finish().map_err(|err| err.to_string())?;
                return Ok(None);
            };
            heard();
            let between = self.decoder.buffered() == 0 && self.opener.buffered() == 0;
            self.arrivals.bytes(between);
            let opened = self.opener.open(&data).map_err(|err| err.to_string())?;
            self.decoder.push(&opened);
        }
    }

    /// Why the connection ended, once [`next`](Self::next) has answered that
    /// it did. `reason` is its error, where it gave one.
    pub fn close_reason(&self, reason: Option<String>) -> CloseReason {
        match (&self.output, reason) {
            (Output::Door(output), reason) => output.close_reason(reason),
            (Output::Program(_), Some(reason)) => CloseReason::Lost { reason },
            (output, None) if output.closed_by_host() => CloseReason::HostClosed,
            (Output::Program(_), None) => CloseReason::Lost {
                reason: "the SSH connection ended".to_owned(),
            },
        }
    }

    /// Reads on to the end, for nobody: the host ends its half once it has
    /// read the other to its end.
    pub async fn drain(&mut self) {
        while self.output.next().await.is_some() {}
    }
}

impl Outgoing {
    /// Sends one message, sealed.
    pub async fn send(&mut self, message: &Message) -> Result<(), SendError> {
        let frame = self
            .framing
            .encode(message)
            .map_err(|err| SendError::NoFrame(err.to_string()))?;
        let sealed = self.sealer.seal(&frame).map_err(|_| SendError::Ended)?;
        if self.input.send(sealed).await {
            Ok(())
        } else {
            Err(SendError::Ended)
        }
    }

    /// Ends the connection's input, which the host reads as the client
    /// leaving.
    pub async fn finish(&mut self) {
        self.input.finish().await;
    }
}
