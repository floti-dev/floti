//! One client's connection: the Noise handshake first, then `hello`, then
//! requests, subscriptions and session terminals, until the client goes, its
//! device is disconnected or the host stops.
//!
//! Whatever reaches the host's sockets is served in full once its handshake
//! completes: the socket only the host's OS user can open, on the host's
//! computer or through that user's own ssh login or command running `floti
//! connect`, is the access. The handshake runs on the raw stream within the
//! admission's deadline ([`HANDSHAKE_DEADLINE`](super::HANDSHAKE_DEADLINE) in
//! a host). The device's key arrives, proven, in its first message, and names
//! the device from then on; a key the host has never seen is let in as any
//! other. A connection that is not a handshake, whose first message does not
//! decrypt (it holds the host to another key, or does not prove its own),
//! that ends or that runs out of time is closed without a byte written, and
//! the host's log gets one line naming the client, the reason and, where
//! there is one, the key's fingerprint. Never key material, never the
//! client's bytes.
//!
//! A phone that comes by the host's own door ([`AtDoor`]) has no such login
//! behind it. The key its first message proves must be one the phones added by
//! a code let in ([`Phones`]), before the host answers it. Refused, it is told
//! why as its connection closes, and the log says nothing: anybody may come
//! there. Once it is in it is served as any other client from another
//! computer, until it is removed.
//!
//! Such a phone may put `hello` and asks for its first lists in that first
//! message ([`floti_protocol::early`]), and is answered at once. But the message
//! may be a copy somebody sent again, who can read nothing of the answer. So
//! until something of the phone's own opens on the session it is not in: no
//! device is attached, no feature hears of the client, nothing published goes
//! to it, and it has the time and the limits of somebody who has proven
//! nothing.
//!
//! From the host's answer on every frame is sealed on the way
//! out and opened on the way in; one that does not open ends the connection.
//!
//! A connection whose device key is the host's own has proven it can read
//! the host's key file, owner-only in its data folder: it is `floti
//! update-stop`, run by the host's OS user on the host's computer. It is no
//! device: it is served the session list and `host:stop` and nothing else,
//! and is never listed as attached.
//!
//! Once its answer is written, the host gives the client its own deadline
//! to say `hello` ([`HELLO_DEADLINE`](super::HELLO_DEADLINE) in a host). A
//! connection that has not by then is closed without another byte, and the
//! log's line names the device's fingerprint and that no hello came in time.
//!
//! A welcomed client attaches its device (`super::attached`), under the
//! device name its `hello` gave, or its client's name, and the welcome tells
//! it its own fingerprint and whether it came through the relay endpoint
//! that `floti connect` opens (from another computer). Disconnecting a device
//! (`devices:disconnect`) closes every connection of its key at once,
//! detaching it from its sessions and ending none of them.
//!
//! A welcomed client is attached to the host with the device its key
//! proved, which is who the sessions it starts are recorded as started by.
//! A client leaving detaches it from every session it was attached to and
//! ends nothing: the sessions run on for the next client. What it had sent
//! before it went is taken first, also where a write to it fails before that
//! has been read: a person who presses Enter and closes the window has
//! pressed Enter.
//!
//! Most requests are answered as they are read. One a feature answers later
//! (a plugin page's call waiting on the network, a program or the user) is
//! answered when it settles, while the connection reads on; its answer is
//! dropped with the connection, and the feature hears the client left.
//!
//! Of the events published, a connection delivers those for every
//! subscriber and those addressed to its own client, never another's.
//!
//! What is served is the features' to say ([`Features`]); the connection
//! carries requests, subscriptions and streams to them. A channel on the
//! not-yet-served list is refused naming it before anything else looks at
//! it, and the client is served on.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use floti_protocol::channel::{RequestChannel, Routed, Router};
use floti_protocol::channels::common::SessionRecord;
use floti_protocol::channels::devices::DevicesDisconnect;
use floti_protocol::channels::host::{HostPing, HostStop, HostStopReason};
use floti_protocol::channels::route::HostWire;
use floti_protocol::channels::sessions::SessionList;
use floti_protocol::early::{Early, EarlyAsk};
use floti_protocol::message::{
    ClientInfo, ClientKind, ErrorCode, ErrorReply, Event, Hello, Refused, Request, RestartState,
    Snapshot, StreamClose, StreamCredit, StreamData, StreamOpen, Subscribe, SubscriptionError,
};
use floti_protocol::noise::{
    KEY_LEN, KeyPair, NoiseError, Opener, PublicKey, Responder, ResponderStep, Sealer, Transport,
};
use floti_protocol::{
    CapabilitySet, ClientChannels, CreditReceiver, CreditSender, DEFAULT_INITIAL_CREDIT,
    FrameDecoder, Framing, HostIdentity, Message, Outbox, Payload, ProtocolError, ProtocolVersion,
    UpdateSide, encode_frame,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::{Semaphore, broadcast, mpsc, watch};
use tokio::task::JoinSet;

use super::attached::{Attached, Attachment};
use super::events::{Publication, Start};
use super::features::{
    BlockingRoutes, Caller, Earlier, Features, InFlight, StreamAttachment, StreamOpening, Viewer,
};
use super::hosted::Hosted;
use super::stopper::ReservedStop;
use super::{CATALOGUE, Stopper, phone, unserved};
use crate::phones::{Inside, NotLetIn, Phones, Secret, Young};
use crate::platform::socket::LocalStream;
use crate::route::Entrance;
use crate::session::{ClientId, SessionOutput};

mod streams;

#[cfg(test)]
mod tests;

use streams::{BEHIND_LIMIT, Carried, Fed, Feed, RESET, STATES_LIMIT};

const READ_CHUNK: usize = 64 * 1024;

/// The router that answers `caller`'s requests: every feature's handlers,
/// `devices:disconnect`, answered from `attached`, and `host:stop`, which
/// records the stop asked for in `stop`.
pub(super) fn router<'a>(
    features: &'a Features,
    capabilities: CapabilitySet,
    caller: Caller,
    stop: &'a mut Option<HostStopReason>,
) -> Router<'a> {
    let mut router = Router::new(&CATALOGUE, capabilities);
    features.requests(caller, &mut router);
    let attached: &Attached = features.attached();
    router
        .handle::<DevicesDisconnect>(move |request| disconnect(attached, &request.fingerprint))
        .handle::<HostStop>(move |request| {
            *stop = Some(request.reason);
            Ok(())
        })
        .handle::<HostPing>(|()| Ok(()));
    router
}

/// Closes every connection of the attached device with `fingerprint` at
/// once, ending none of its sessions. Refused, closing nothing, for a
/// fingerprint no attached device has.
fn disconnect(attached: &Attached, fingerprint: &str) -> Result<(), String> {
    let shown: String = fingerprint
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    match attached.disconnect(fingerprint) {
        Some(gone) => {
            log_line!(
                "floti host: disconnected device {shown}; closed its {} connections, and its sessions keep running",
                gone.connections
            );
            Ok(())
        }
        None => Err(format!(
            "No device attached to this host has the fingerprint {shown}; nothing was closed."
        )),
    }
}

/// Every channel the host serves: what a client's requests are routed to,
/// and the features' events and streams.
pub(crate) fn served_channels(features: &Features) -> BTreeSet<&'static str> {
    let mut stop = None;
    let router = router(
        features,
        CapabilitySet::default(),
        Caller::new(ClientId(0)),
        &mut stop,
    );
    let mut served: BTreeSet<&'static str> = router.handled().collect();
    served.extend(features.served_events_and_streams());
    debug_assert!(served.contains(HostStop::NAME));
    served
}

/// What the handshake needs: the host's key, how long a connection has to
/// finish it, and how long it then has to say `hello`.
#[derive(Clone)]
pub(crate) struct Admission {
    pub host_key: Arc<KeyPair>,
    pub deadline: Duration,
    pub hello_deadline: Duration,
}

/// A device the handshake let in.
pub(crate) struct Admitted {
    pub transport: Transport,
    /// Bytes read past the device's first message, which belong to the session.
    pub rest: Vec<u8>,
    /// The key it proved.
    pub device: PublicKey,
    /// What it was let in as.
    pub entry: Entry,
    /// The phone's place, when it came by the host's own door and is in.
    inside: Option<Inside>,
    /// What its first message asked for. It is not in before it has proven that
    /// the message was no copy.
    early: Option<(Early, Young)>,
}

/// How a client reached the host.
pub(crate) enum Came {
    /// On this computer, over the local endpoint.
    Here,
    /// From another computer, over the relay endpoint that `floti connect`
    /// opens there.
    Away,
    /// By the host's own door.
    Door(AtDoor),
}

/// Somebody at the host's own door, and who decides whether they get in.
pub(crate) struct AtDoor {
    pub phones: Phones,
    /// The secret of the code they came with.
    pub secret: Option<Secret>,
    /// What they say first may be a copy of what somebody else said.
    pub maybe_a_copy: bool,
    pub entrance: Entrance,
}

impl AtDoor {
    /// Has the early message of the phone with `key`, in a handshake with the
    /// key `one_time`, answered as `client`'s, or tells the phone why not.
    async fn answers_early(
        &self,
        key: PublicKey,
        one_time: [u8; KEY_LEN],
        client: ClientId,
    ) -> Option<Young> {
        if self.entrance.room().is_none() {
            self.entrance.refuse(HostWire::FULL);
            return None;
        }
        let phones = self.phones.clone();
        let deciding = move || phones.early(key, one_time, client, Instant::now());
        match tokio::task::spawn_blocking(deciding).await {
            Ok(Ok(young)) => Some(young),
            Ok(Err(refused)) => {
                self.refuse(refused);
                None
            }
            Err(_) => None,
        }
    }

    /// Tells it why it is not let in, where that is for good.
    fn refuse(&self, refused: NotLetIn) {
        match refused {
            NotLetIn::Unknown => self.entrance.refuse(HostWire::NOT_LET_IN),
            NotLetIn::CodeSpent => self.entrance.refuse(HostWire::CODE_SPENT),
            // Closed with no reason: it may try again.
            NotLetIn::NotKept | NotLetIn::NotEarly => {}
        }
    }

    /// Lets the phone that proved `key` in as `client`, or tells it why not.
    async fn admit(&mut self, key: PublicKey, client: ClientId) -> Option<Inside> {
        let (phones, secret) = (self.phones.clone(), self.secret.take());
        self.admit_by(move || phones.let_in(key, secret.as_ref(), client, jiff::Timestamp::now()))
            .await
    }

    /// Lets in whom `decides` lets in, or tells them why not.
    async fn admit_by(
        &mut self,
        decides: impl FnOnce() -> Result<Inside, NotLetIn> + Send + 'static,
    ) -> Option<Inside> {
        // Before its code is spent.
        let Some(room) = self.entrance.room() else {
            self.entrance.refuse(HostWire::FULL);
            return None;
        };
        match tokio::task::spawn_blocking(decides).await {
            Ok(Ok(mut inside)) => {
                self.entrance.open(room, inside.removed());
                Some(inside)
            }
            Ok(Err(refused)) => {
                self.refuse(refused);
                None
            }
            Err(_) => None,
        }
    }
}

/// What a connection was let in as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entry {
    /// Any key but the host's own: a client's device.
    Device,
    /// The host's own key: `floti update-stop` in a shell on its computer.
    Shell,
}

/// Why a connection was closed before `hello`, as the host's log says it.
enum Refusal {
    Failed(NoiseError),
    /// The host's own door did not let it in.
    NotLetIn,
    TimedOut(Duration),
    /// The device finished the handshake and said no `hello` within the
    /// deadline.
    NoHello(PublicKey, Duration),
    Ended,
    ReadFailed(std::io::Error),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(err) => write!(f, "failed handshake: {err}"),
            Self::NotLetIn => write!(f, "it was not let in"),
            Self::TimedOut(deadline) => {
                write!(f, "the handshake did not finish in time ({deadline:?})")
            }
            Self::NoHello(key, deadline) => write!(
                f,
                "device {} did not say hello in time ({deadline:?})",
                key.fingerprint()
            ),
            Self::Ended => write!(f, "the connection ended before the handshake finished"),
            Self::ReadFailed(err) => write!(f, "the handshake could not be read: {err}"),
        }
    }
}

/// What the connection needs from the host.
pub(crate) struct ConnectionContext {
    pub features: Arc<Features>,
    /// Where the client is counted as attached, with its device.
    pub hosted: Arc<Hosted>,
    pub admission: Admission,
    pub identity: Arc<super::Identity>,
    pub stopper: Stopper,
    pub shutdown: watch::Receiver<bool>,
}

/// One stream open on this connection.
struct OpenStream {
    /// Names this opening of the stream: what a task started for an earlier
    /// one, or for the attachment before a catch-up, sends is dropped.
    token: u64,
    /// The client's credit for input on it.
    input: CreditReceiver,
    carried: Carried,
}

/// Serves one client until it goes, its device is disconnected or the host
/// stops. `came` says how it reached the host.
pub(crate) async fn serve(
    mut stream: LocalStream,
    client: ClientId,
    came: Came,
    context: ConnectionContext,
) {
    let mut shutdown = context.shutdown;
    let away = !matches!(came, Came::Here);
    let mut door = match came {
        Came::Here | Came::Away => None,
        Came::Door(door) => Some((door, client)),
    };
    let admitted = admit_within_deadline(
        &mut stream,
        &context.admission,
        door.as_mut(),
        &mut shutdown,
    )
    .await;
    let Admitted {
        transport,
        rest,
        device,
        entry,
        mut inside,
        early,
    } = match admitted {
        Ok(admitted) => admitted,
        Err(refusal) => {
            // A host stopping closes a handshake in flight without a word.
            if let Some(refusal) = refusal
                && door.is_none()
            {
                log_line!("floti host: refused client {}: {refusal}", client.0);
            }
            return;
        }
    };
    // Read for each client: an agent's choices read since the last client
    // reach this one.
    let identity = context.identity.now().await;
    if entry == Entry::Shell {
        if let Some(sealed) = Sealed::new(stream, transport, &rest) {
            let serving = (&identity, &context.admission, &mut shutdown);
            let hosted = Arc::clone(&context.hosted);
            let control = ShellControl {
                sessions: Arc::new(move || hosted.list()),
                stopper: &context.stopper,
            };
            serve_shell(sealed, client, device, serving, control).await;
        }
        return;
    }
    let (sealer, opener) = transport.split();
    let (reader, writer) = tokio::io::split(stream);
    let mut connection = Connection {
        reader,
        writer,
        sealer,
        opener,
        decoder: FrameDecoder::new(),
        framing: Framing::Plain,
        client,
        protocol: identity.protocol,
        phone: false,
        device,
        away,
        features: context.features,
        stopper: context.stopper,
        outbox: Outbox::new(),
        snapshot_seq: HashMap::new(),
        starting: HashMap::new(),
        streams: HashMap::new(),
        tokens: 0,
        closing: BTreeSet::new(),
        stop_after_flush: None,
        later: Vec::new(),
        in_flight: Arc::default(),
        unsent: Vec::new(),
        unsent_from: 0,
    };
    if connection.received(&rest).is_err() {
        return;
    }
    let mut later = JoinSet::new();
    let (channels, name, events) = if let Some((Early { hello, asks }, mut young)) = early {
        // Before anything is asked, so that nothing published since is missed.
        // It is no client's yet.
        let events = connection.features.events().observe();
        connection.in_flight.hold(Some(young.reading()));
        let Some((door, client)) = door.as_mut() else {
            return;
        };
        let answered = async {
            let (mut channels, name) = connection.greet(&identity, &hello).await?;
            connection.early(&mut channels, asks);
            let proves = connection.proves(&mut channels, &mut later, &mut shutdown);
            proves.await.then_some((channels, name))
        };
        let proven = tokio::select! {
            // First: once it is removed nothing more is said.
            biased;
            () = young.removed() => {
                door.refuse(NotLetIn::Unknown);
                return;
            }
            proven = answered => proven,
        };
        let Some((channels, name)) = proven else {
            return;
        };
        connection.in_flight.hold(None);
        inside = door.admit_by(move || young.let_in()).await;
        if inside.is_none() {
            return;
        }
        // It is one from here on: what is published is addressed to it too, and
        // the features hear what it follows.
        drop(connection.features.events().listen(*client));
        let features = &connection.features;
        features.subscriptions_changed(*client, &channels);
        (channels, name, events)
    } else {
        let hello = connection.hello(
            &identity,
            &context.hosted,
            device,
            context.admission.hello_deadline,
            &mut shutdown,
        );
        let Some((channels, name)) = hello.await else {
            return;
        };
        let events = connection.features.events().listen(client);
        (channels, name, events)
    };
    if let Some(inside) = &inside {
        let _ = tokio::task::spawn_blocking(inside.naming(name.clone())).await;
    }
    let mut attachment = connection
        .features
        .attached()
        .enter(device, &name, client, away);
    context
        .hosted
        .attach_client(client, device, name, connection.phone);
    connection
        .run(channels, events, later, shutdown, &mut attachment)
        .await;
    drop(attachment);
    connection.detach_all();
    connection.features.events().leave(client);
    connection.features.client_left(client);
    // Last: a host that exits once nobody is attached hears it only when
    // everything the client held has been let go.
    context.hosted.detach_client(client);
    // After everything the phone asked for has been routed.
    drop(inside);
}

/// [`admit`], cut off at the admission's deadline.
async fn admit_within_deadline(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    admission: &Admission,
    door: Option<&mut (AtDoor, ClientId)>,
    shutdown: &mut watch::Receiver<bool>,
) -> Result<Admitted, Option<Refusal>> {
    let admitting = admit(stream, admission, door, shutdown);
    tokio::time::timeout(admission.deadline, admitting)
        .await
        .unwrap_or(Err(Some(Refusal::TimedOut(admission.deadline))))
}

/// The responder's half of the handshake, on the raw stream. The error is why
/// the device was refused, or `None` when the host is stopping. One at the
/// host's own `door` is let in by it before it is answered.
async fn admit(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    admission: &Admission,
    mut door: Option<&mut (AtDoor, ClientId)>,
    shutdown: &mut watch::Receiver<bool>,
) -> Result<Admitted, Option<Refusal>> {
    // A code works once, so whoever brings one asks for nothing before it.
    let responder = match &door {
        Some((door, _)) if door.secret.is_none() => Responder::taking_early(&admission.host_key),
        _ => Responder::new(&admission.host_key),
    };
    let mut responder = responder.map_err(|err| Some(Refusal::Failed(err)))?;
    let mut buf = vec![0; READ_CHUNK];
    loop {
        let n = tokio::select! {
            read = stream.read(&mut buf) => match read {
                Ok(0) => return Err(Some(Refusal::Ended)),
                Ok(n) => n,
                Err(err) if is_closed(&err) => return Err(Some(Refusal::Ended)),
                Err(err) => return Err(Some(Refusal::ReadFailed(err))),
            },
            _ = shutdown.changed() => return Err(None),
        };
        match responder.push(&buf[..n]) {
            Ok(ResponderStep::Pending(next)) => responder = next,
            Ok(ResponderStep::Received { device, used }) => {
                let key = device.device_key();
                let mut early = None;
                let inside = match door.as_deref_mut() {
                    Some((door, client)) if !device.early().is_empty() => {
                        let refused = || Some(Refusal::NotLetIn);
                        let asked = Early::read(device.early()).map_err(|_| refused())?;
                        let young = door.answers_early(key, device.one_time_key(), *client);
                        early = Some((asked, young.await.ok_or_else(refused)?));
                        None
                    }
                    // To be let in at once, by a code or the list, it would have to
                    // be no copy.
                    Some((door, _)) if door.maybe_a_copy => {
                        #[cfg(any(test, feature = "testkit"))]
                        crate::testkit::copy_turned_away();
                        return Err(Some(Refusal::NotLetIn));
                    }
                    Some((door, client)) => {
                        let inside = door.admit(key, *client).await;
                        Some(inside.ok_or(Some(Refusal::NotLetIn))?)
                    }
                    None => None,
                };
                let entry = if key == admission.host_key.public() {
                    // Only a process that can read the host's key file holds it.
                    Entry::Shell
                } else {
                    Entry::Device
                };
                let (transport, answer) =
                    device.accept().map_err(|err| Some(Refusal::Failed(err)))?;
                stream
                    .write_all(&answer)
                    .await
                    .map_err(|err| Some(Refusal::ReadFailed(err)))?;
                return Ok(Admitted {
                    transport,
                    rest: buf[used..n].to_vec(),
                    device: key,
                    entry,
                    inside,
                    early,
                });
            }
            Err(err) => {
                if let Some((door, _)) = &door {
                    door.entrance.refuse(HostWire::OTHER_KEY);
                }
                return Err(Some(Refusal::Failed(err)));
            }
        }
    }
}

/// [`read_hello`], cut off `deadline` after it starts, which is as soon as
/// the host's answer to `device`'s handshake has been written. The error is
/// why the device was refused, or `None` when it went, sent something other
/// than `hello`, or the host is stopping. Nothing is written either way.
async fn hello_within_deadline(
    reader: &mut (impl AsyncRead + Unpin),
    opener: &mut Opener,
    decoder: &mut FrameDecoder,
    device: PublicKey,
    deadline: Duration,
    shutdown: &mut watch::Receiver<bool>,
) -> Result<First, Option<Refusal>> {
    match tokio::time::timeout(deadline, read_hello(reader, opener, decoder, shutdown)).await {
        Ok(Some(hello)) => Ok(hello),
        Ok(None) => Err(None),
        Err(_) => Err(Some(Refusal::NoHello(device, deadline))),
    }
}

/// A client's first message: `hello`, or a restart frame in its place, which
/// a client of any protocol version may send.
enum First {
    Hello(Hello),
    /// What restarting the host would mean.
    RestartAsk(ClientInfo),
    /// Restart the host for an update.
    Restart(ClientInfo),
}

/// Reads the client's first message, opened and decoded after whatever
/// `decoder` already holds: its `hello` or a restart frame, or `None` when
/// it went, sent anything else first (a client that does not speak the
/// protocol), sent a frame that does not open, or the host is stopping.
async fn read_hello(
    reader: &mut (impl AsyncRead + Unpin),
    opener: &mut Opener,
    decoder: &mut FrameDecoder,
    shutdown: &mut watch::Receiver<bool>,
) -> Option<First> {
    let mut buf = vec![0; READ_CHUNK];
    loop {
        match decoder.next_message() {
            Ok(Some(Message::Hello(hello))) => return Some(First::Hello(hello)),
            Ok(Some(Message::RestartAsk(ask))) => return Some(First::RestartAsk(ask.client)),
            Ok(Some(Message::Restart(restart))) => return Some(First::Restart(restart.client)),
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) => {}
        }
        tokio::select! {
            read = reader.read(&mut buf) => match read {
                Ok(0) | Err(_) => return None,
                Ok(n) => decoder.push(&opener.open(&buf[..n]).ok()?),
            },
            _ = shutdown.changed() => return None,
        }
    }
}

/// What a connection that is not a client's is served with: the host's
/// identity, its admission, and its shutdown.
type Serving<'a> = (
    &'a HostIdentity,
    &'a Admission,
    &'a mut watch::Receiver<bool>,
);

/// A connection's session on a stream of any kind, for the host's own shell,
/// which is not a client's.
struct Sealed<S> {
    reader: ReadHalf<S>,
    writer: WriteHalf<S>,
    sealer: Sealer,
    opener: Opener,
    decoder: FrameDecoder,
}

impl<S: AsyncRead + AsyncWrite> Sealed<S> {
    /// The session on `stream` once `transport`'s handshake is done, with
    /// `rest`, the bytes read past it; `None` when they do not open.
    fn new(stream: S, transport: Transport, rest: &[u8]) -> Option<Self> {
        let (sealer, mut opener) = transport.split();
        let mut decoder = FrameDecoder::new();
        decoder.push(&opener.open(rest).ok()?);
        let (reader, writer) = tokio::io::split(stream);
        Some(Self {
            reader,
            writer,
            sealer,
            opener,
            decoder,
        })
    }

    /// `device`'s `hello`, within `deadline`; `None` when it did not come,
    /// which the log says naming the device when it ran out of time.
    async fn hello(
        &mut self,
        client: ClientId,
        device: PublicKey,
        deadline: Duration,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Option<Hello> {
        match hello_within_deadline(
            &mut self.reader,
            &mut self.opener,
            &mut self.decoder,
            device,
            deadline,
            shutdown,
        )
        .await
        {
            Ok(First::Hello(hello)) => Some(hello),
            // The host's own shell does not restart it.
            Ok(First::RestartAsk(_) | First::Restart(_)) => None,
            Err(refusal) => {
                if let Some(refusal) = refusal {
                    log_line!("floti host: refused client {}: {refusal}", client.0);
                }
                None
            }
        }
    }

    async fn write(&mut self, message: &Message) -> std::io::Result<()> {
        let frame = encode_frame(message).map_err(std::io::Error::other)?;
        let sealed = self.sealer.seal(&frame).map_err(std::io::Error::other)?;
        self.writer.write_all(&sealed).await?;
        self.writer.flush().await
    }

    /// The client's next message; `None` once it has gone, its session or
    /// framing failed, or the host is stopping.
    async fn next(&mut self, shutdown: &mut watch::Receiver<bool>) -> Option<Message> {
        let mut buf = vec![0; READ_CHUNK];
        loop {
            match self.decoder.next_message() {
                Ok(Some(message)) => return Some(message),
                Ok(None) => {}
                Err(ProtocolError::FrameTooLarge { .. }) => return None,
                // A frame that did not decode is skipped.
                Err(_) => continue,
            }
            tokio::select! {
                read = self.reader.read(&mut buf) => match read {
                    Ok(0) | Err(_) => return None,
                    Ok(n) => self.decoder.push(&self.opener.open(&buf[..n]).ok()?),
                },
                _ = shutdown.changed() => return None,
            }
        }
    }

    /// Closes the writing side once what was written has gone.
    async fn close(mut self) {
        let _ = self.writer.shutdown().await;
    }
}

/// Carries out `reserved` once `earlier` has finished: now when nothing was
/// running, otherwise on a blocking thread, so the connection serves on.
fn carry_out_after(reserved: ReservedStop, earlier: Earlier) {
    if earlier.is_empty() {
        drop(reserved);
        return;
    }
    drop(tokio::task::spawn_blocking(move || {
        earlier.wait();
        drop(reserved);
    }));
}

/// What the host's own shell is served: the sessions the host runs, which
/// `floti update-stop` counts, and stopping the host, which it asks for an
/// update.
pub(crate) struct ShellControl<'a> {
    pub sessions: Arc<dyn Fn() -> Result<Vec<SessionRecord>, String> + Send + Sync>,
    pub stopper: &'a Stopper,
}

/// The channels the host's own shell is served.
const SHELL_CHANNELS: [&str; 2] = [SessionList::NAME, HostStop::NAME];

/// The host's own shell: the session list and `host:stop`, and every other
/// request refused, until it goes. A stop it asks for is carried out once its
/// answer has been written.
async fn serve_shell<S: AsyncRead + AsyncWrite>(
    mut sealed: Sealed<S>,
    client: ClientId,
    device: PublicKey,
    (identity, admission, shutdown): Serving<'_>,
    control: ShellControl<'_>,
) {
    const SERVED: &str = "The host's own shell is served `session:list` and `host:stop` only.";
    let Some(hello) = sealed
        .hello(client, device, admission.hello_deadline, shutdown)
        .await
    else {
        return;
    };
    let (answer, capabilities) = identity.answer(&hello);
    if sealed.write(&answer).await.is_err() {
        return;
    }
    let Some(capabilities) = capabilities else {
        return sealed.close().await;
    };
    while let Some(message) = sealed.next(shutdown).await {
        let mut reserved = None;
        let answer = match message {
            Message::Request(request) => {
                if SHELL_CHANNELS.contains(&request.channel.as_str()) {
                    let mut stop = None;
                    let routed = shell_router(capabilities, &control, &mut stop).route(&request);
                    let answer = match routed {
                        Routed::Now(answer) => answer,
                        Routed::Later(answer) => answer.await,
                    };
                    if matches!(answer, Message::Response(_)) {
                        reserved = stop.and_then(|reason| control.stopper.reserve(reason));
                    }
                    answer
                } else {
                    Message::Error(ErrorReply {
                        id: request.id,
                        channel: request.channel,
                        code: ErrorCode::Unavailable,
                        message: SERVED.to_owned(),
                    })
                }
            }
            Message::Subscribe(subscribe) => Message::SubscriptionError(SubscriptionError {
                subscription: subscribe.subscription,
                channel: subscribe.channel,
                code: ErrorCode::Unavailable,
                message: SERVED.to_owned(),
            }),
            Message::StreamOpen(open) => Message::StreamClose(StreamClose {
                stream: open.stream,
                reason: Some(SERVED.to_owned()),
            }),
            _ => continue,
        };
        let written = sealed.write(&answer).await;
        // Dropping the reserved stop carries it out, once the answer is out.
        drop(reserved);
        if written.is_err() {
            return;
        }
    }
}

/// What answers the host's own shell: the session list, read off the task
/// that routes, and `host:stop`, which records the stop asked for in `stop`.
pub(super) fn shell_router<'a>(
    capabilities: CapabilitySet,
    control: &'a ShellControl<'a>,
    stop: &'a mut Option<HostStopReason>,
) -> Router<'a> {
    let mut router = Router::new(&CATALOGUE, capabilities);
    router
        .handle_blocking::<SessionList, _>(|()| {
            let sessions = Arc::clone(&control.sessions);
            move || sessions()
        })
        .handle::<HostStop>(move |request| {
            *stop = Some(request.reason);
            Ok(())
        });
    router
}

/// The name a client's device is listed under: the device name its `hello`
/// gave, or its client's name when it gave none or only blanks. Control
/// characters are dropped, so a name cannot draw on a terminal that shows it.
fn device_name(hello: &Hello) -> String {
    let clean = |name: &str| -> String {
        name.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_owned()
    };
    hello
        .client
        .device_name
        .as_deref()
        .map(clean)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| clean(&hello.client.name))
}

/// A read error that is the client having gone: what a pipe reports on
/// Windows where a Unix socket reads as ended, and what a phone's connection
/// by the host's own door reports.
fn is_closed(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::BrokenPipe
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::NotConnected
    )
}

struct Connection {
    reader: ReadHalf<LocalStream>,
    writer: WriteHalf<LocalStream>,
    /// Seals every frame written.
    sealer: Sealer,
    /// Opens every byte read, before the frames in it are decoded.
    opener: Opener,
    decoder: FrameDecoder,
    /// How its frames are written, once it has been welcomed.
    framing: Framing,
    client: ClientId,
    /// The protocol version its `hello` agreed: answers leave out what that
    /// version cannot read.
    protocol: ProtocolVersion,
    /// Whether its `hello` said it is a phone.
    phone: bool,
    /// The key its device proved.
    device: PublicKey,
    /// Whether it reached the host from another computer.
    away: bool,
    features: Arc<Features>,
    stopper: Stopper,
    outbox: Outbox,
    /// For each subscription that started with a snapshot, the number of the
    /// last event it included: publications up to it are already covered.
    snapshot_seq: HashMap<u64, u64>,
    /// The subscriptions to a keyed channel whose start is still being worked
    /// out.
    starting: HashMap<u64, Starting>,
    streams: HashMap<u64, OpenStream>,
    /// The last token given a stream's opening or a subscription's start.
    tokens: u64,
    /// Streams whose session or socket has ended, closed once their output
    /// is sent.
    closing: BTreeSet<u64>,
    /// A stop a client asked for, reserved when it was answered and carried
    /// out once the answer has been sent.
    /// A stop taken, with the work this connection had running when it was
    /// asked for, which it is carried out after.
    stop_after_flush: Option<(ReservedStop, Earlier)>,
    /// The blocking work this connection's requests have started and not
    /// finished.
    in_flight: Arc<InFlight>,
    /// Answers and subscriptions' starts to be worked out, not yet handed to
    /// the loop that waits on them.
    later: Vec<LaterWork>,
    /// Sealed frames taken from the outbox and not yet written to the
    /// client, from `unsent_from` on. The loop writes them as the socket
    /// takes them and goes on meanwhile, so a client that stops reading never
    /// holds up its session's output: that output waits in the outbox, where
    /// falling behind is measured. Credit bounds what is taken for a stream.
    unsent: Vec<u8>,
    unsent_from: usize,
}

/// Work a feature is still at, and what it comes to.
type LaterWork = std::pin::Pin<Box<dyn std::future::Future<Output = Worked> + Send>>;

/// What a feature's work came to.
enum Worked {
    /// The answer to a request.
    Answer(Message),
    /// How a subscription to a keyed channel starts: the number of the last
    /// event its state includes and that state, or why it is refused.
    Started {
        subscription: u64,
        token: u64,
        start: Result<(u64, Payload), String>,
    },
}

/// A subscription whose start is being worked out.
struct Starting {
    /// Tells its work from that of an earlier subscription with its number.
    token: u64,
    /// What was published on its topic meanwhile, for after its snapshot.
    held: Vec<Publication>,
}

/// Why the connection ends.
enum End {
    Gone,
    /// It takes nothing more. What it sent before may still be unread.
    TakesNoMore,
}

/// How long the rest of what a client sent is read for once it takes nothing
/// more. One that has gone has nothing left to send, so the end of it comes at
/// once; this bounds one that goes on sending.
const LAST_WORDS: Duration = Duration::from_secs(1);

impl Connection {
    /// Answers a restart frame with what the host runs; with `restart`, the
    /// host then lets go of its keeper and exits once the answer is out
    /// ([`HostStopReason::Restart`]), through the one stop it takes.
    async fn answer_restart(
        &mut self,
        identity: &HostIdentity,
        hosted: &Hosted,
        client: &ClientInfo,
        restart: bool,
    ) {
        let (sessions, keeper_link) = hosted.restart_counts();
        let state = RestartState {
            host_version: identity.host_version.clone(),
            protocol: identity.protocol,
            sessions,
            keeper_link,
        };
        let reserved = if restart {
            let reserved = self.stopper.reserve(HostStopReason::Restart);
            let name: String = client.name.chars().filter(|c| !c.is_control()).collect();
            log_line!(
                "floti host: {name} on device {} asked it to restart for an update, with {sessions} sessions running{}.",
                self.device.fingerprint(),
                if reserved.is_some() {
                    ""
                } else {
                    "; it is already stopping"
                }
            );
            reserved
        } else {
            None
        };
        let _ = self.write(&Message::RestartState(state)).await;
        // Dropping the reserved stop carries it out, once the answer is out.
        drop(reserved);
    }

    /// Opens `bytes` from the client and decodes the frames in them. An
    /// error is a session that failed: nothing more from it can be trusted.
    /// Answers whether they completed a message, which proves the client.
    fn received(&mut self, bytes: &[u8]) -> Result<bool, End> {
        let opened = self.opener.open(bytes).map_err(|_| End::Gone)?;
        self.decoder.push(&opened);
        Ok(!opened.is_empty())
    }

    /// Takes what a feature's work came to. An answer whose work panicked is
    /// lost; the client's request is the one that waits.
    fn worked(&mut self, channels: &mut ClientChannels<'static>, worked: Option<Worked>) {
        match worked {
            Some(Worked::Answer(answer)) => self.outbox.push(answer),
            Some(Worked::Started {
                subscription,
                token,
                start,
            }) => self.started(channels, subscription, token, start),
            None => {}
        }
    }

    /// Waits up to `deadline` for `device`'s `hello` and answers it. The
    /// capabilities the client was welcomed with and the name its device is
    /// listed under, or `None` when it was refused, went away or said nothing
    /// in time, which the log says naming the device. A restart frame in
    /// place of `hello` is answered with what the host runs, and `restart`
    /// then restarts it once the answer is sent; the connection ends either
    /// way.
    async fn hello(
        &mut self,
        identity: &HostIdentity,
        hosted: &Hosted,
        device: PublicKey,
        deadline: Duration,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Option<(ClientChannels<'static>, String)> {
        let first = match hello_within_deadline(
            &mut self.reader,
            &mut self.opener,
            &mut self.decoder,
            device,
            deadline,
            shutdown,
        )
        .await
        {
            Ok(first) => first,
            Err(refusal) => {
                if let Some(refusal) = refusal {
                    log_line!("floti host: refused client {}: {refusal}", self.client.0);
                }
                return None;
            }
        };
        let hello = match first {
            First::Hello(hello) => hello,
            // Restart frames came with protocol 2.0. A host on 1.x, which only
            // a test build's can be ([`super::TEST_HOST_PROTOCOL`]), closes
            // a connection that starts with one, as 2.4.1-preview.7's does.
            First::RestartAsk(_) | First::Restart(_) if identity.protocol.major < 2 => {
                return None;
            }
            First::RestartAsk(client) => {
                self.answer_restart(identity, hosted, &client, false).await;
                return None;
            }
            First::Restart(client) => {
                self.answer_restart(identity, hosted, &client, true).await;
                return None;
            }
        };
        self.greet(identity, &hello).await
    }

    /// Answers `hello`: what [`hello`](Self::hello) says of one.
    async fn greet(
        &mut self,
        identity: &HostIdentity,
        hello: &Hello,
    ) -> Option<(ClientChannels<'static>, String)> {
        self.phone = hello.client.kind == ClientKind::Phone;
        let (mut answer, capabilities) = identity.answer(hello);
        if let Message::Welcome(welcome) = &mut answer {
            welcome.away = self.away;
            welcome.device = Some(self.device.fingerprint());
            self.protocol = welcome.protocol;
        }
        if let Message::Refused(refused) = &mut answer
            && updates_local_desktop(refused, hello.client.kind, self.away)
        {
            let updates = self.features.updates().clone();
            if let Ok(Some(sentence)) =
                tokio::task::spawn_blocking(move || updates.update_refused_desktop()).await
            {
                sentence.clone_into(&mut refused.message);
            }
        }
        self.write(&answer).await.ok()?;
        let capabilities = capabilities?;
        self.framing = Framing::agreed(&capabilities.to_vec());
        self.decoder.reads(self.framing);
        Some((
            ClientChannels::new(&CATALOGUE, capabilities),
            device_name(hello),
        ))
    }

    /// Works out what the client's early message asks for, one answer for each
    /// channel. No feature is told that it listens.
    fn early(&mut self, channels: &mut ClientChannels<'static>, asks: Vec<EarlyAsk>) {
        for ask in asks {
            match ask {
                EarlyAsk::Request(request) => self.request(channels, &request),
                EarlyAsk::Subscribe(subscribe) => self.subscribe(channels, &subscribe),
            }
        }
    }

    /// Sends what the early message asked for, until something of the client's
    /// opens: only whoever has the key its first message was made with can have
    /// made that. False when nothing did before it went or the host stopped.
    /// The caller's deadline bounds it.
    async fn proves(
        &mut self,
        channels: &mut ClientChannels<'static>,
        later: &mut JoinSet<Worked>,
        shutdown: &mut watch::Receiver<bool>,
    ) -> bool {
        let mut buf = vec![0; READ_CHUNK];
        loop {
            for work in self.later.drain(..) {
                later.spawn(work);
            }
            if self.fill().is_err() {
                return false;
            }
            let unsent = self.unsent_from < self.unsent.len();
            tokio::select! {
                written = self.writer.write(&self.unsent[self.unsent_from..]), if unsent => {
                    match written {
                        Ok(0) | Err(_) => return false,
                        Ok(n) => self.wrote(n),
                    }
                }
                read = self.reader.read(&mut buf) => {
                    let Ok(n @ 1..) = read else {
                        return false;
                    };
                    match self.received(&buf[..n]) {
                        Ok(true) => return true,
                        Ok(false) => {}
                        Err(_) => return false,
                    }
                }
                Some(worked) = later.join_next(), if !later.is_empty() => {
                    self.worked(channels, worked.ok());
                }
                _ = shutdown.changed() => return false,
            }
        }
    }

    /// Serves a client that is in, from what `events` has on, with the answers
    /// still being worked out in `later`, until it ends. They are dropped with
    /// the connection, which drops their work with them.
    async fn run(
        &mut self,
        mut channels: ClientChannels<'static>,
        mut events: broadcast::Receiver<Publication>,
        mut later: JoinSet<Worked>,
        mut shutdown: watch::Receiver<bool>,
        attachment: &mut Attachment,
    ) {
        let (feed_tx, mut feed_rx) = mpsc::unbounded_channel::<Feed>();
        let mut buf = vec![0; READ_CHUNK];
        // What came right behind the `hello`, or proved the client.
        if self.take_messages(&mut channels, &feed_tx).is_err() {
            return;
        }
        loop {
            for work in self.later.drain(..) {
                later.spawn(work);
            }
            if self.fill().is_err() {
                return;
            }
            if self.stop_after_flush.is_some() {
                // The answer to a stop goes out before the stop is carried
                // out, which dropping the reservation does.
                if self.send_all().await.is_err() {
                    return;
                }
                if let Some((reserved, earlier)) = self.stop_after_flush.take() {
                    carry_out_after(reserved, earlier);
                }
            }
            let unsent = self.unsent_from < self.unsent.len();
            let ended = tokio::select! {
                written = self.writer.write(&self.unsent[self.unsent_from..]), if unsent => {
                    match written {
                        Ok(0) | Err(_) => Err(End::TakesNoMore),
                        Ok(n) => {
                            self.wrote(n);
                            Ok(())
                        }
                    }
                }
                read = self.reader.read(&mut buf) => match read {
                    Ok(0) | Err(_) => Err(End::Gone),
                    Ok(n) => self
                        .received(&buf[..n])
                        .and_then(|_| self.take_messages(&mut channels, &feed_tx)),
                },
                Some(feed) = feed_rx.recv() => {
                    self.fed(feed, &feed_tx);
                    Ok(())
                }
                Some(worked) = later.join_next(), if !later.is_empty() => {
                    self.worked(&mut channels, worked.ok());
                    Ok(())
                }
                published = events.recv() => {
                    match published {
                        Ok(published) => self.publication(&channels, published),
                        // Missed events: the client sees a gap in the numbers
                        // and subscribes again.
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => {}
                    }
                    Ok(())
                }
                _ = shutdown.changed() => Err(End::Gone),
                () = attachment.closed() => {
                    log_line!(
                        "floti host: closed client {}: its device {} was disconnected",
                        self.client.0,
                        self.device.fingerprint()
                    );
                    Err(End::Gone)
                }
            };
            match ended {
                Ok(()) => {}
                Err(End::Gone) => {
                    // Whatever is already queued, such as the answer to a
                    // stop, still goes out.
                    let _ = self.send_all().await;
                    return;
                }
                Err(End::TakesNoMore) => {
                    self.take_last_words(&mut channels, &feed_tx).await;
                    return;
                }
            }
        }
    }

    /// Handles what the client had sent by the time a write to it failed, for
    /// at most [`LAST_WORDS`].
    async fn take_last_words(
        &mut self,
        channels: &mut ClientChannels<'static>,
        feed: &mpsc::UnboundedSender<Feed>,
    ) {
        let mut buf = vec![0; READ_CHUNK];
        let rest = async {
            while let Ok(n @ 1..) = self.reader.read(&mut buf).await {
                let taken = self
                    .received(&buf[..n])
                    .and_then(|_| self.take_messages(channels, feed));
                if taken.is_err() {
                    return;
                }
            }
        };
        let _ = tokio::time::timeout(LAST_WORDS, rest).await;
    }

    /// Handles every whole message received so far.
    fn take_messages(
        &mut self,
        channels: &mut ClientChannels<'static>,
        feed: &mpsc::UnboundedSender<Feed>,
    ) -> Result<(), End> {
        loop {
            match self.decoder.next_message() {
                Ok(Some(message)) => self.message(channels, message, feed),
                Ok(None) => return Ok(()),
                // The framing is lost for good: nothing more can be read.
                Err(ProtocolError::FrameTooLarge { .. }) => return Err(End::Gone),
                // A frame that did not decode is skipped; the next one
                // starts where its length said.
                Err(_) => {}
            }
        }
    }

    fn message(
        &mut self,
        channels: &mut ClientChannels<'static>,
        message: Message,
        feed: &mpsc::UnboundedSender<Feed>,
    ) {
        match message {
            Message::Request(request) => self.request(channels, &request),
            Message::Subscribe(subscribe) => {
                self.subscribe(channels, &subscribe);
                self.features.subscriptions_changed(self.client, channels);
            }
            Message::Unsubscribe(unsubscribe) => {
                channels.unsubscribe(unsubscribe.subscription);
                self.snapshot_seq.remove(&unsubscribe.subscription);
                self.starting.remove(&unsubscribe.subscription);
                self.features.subscriptions_changed(self.client, channels);
            }
            Message::StreamOpen(open) => self.open_stream(channels, &open, feed),
            Message::StreamData(data) => self.input(&data),
            Message::StreamCredit(credit) => self.credit(&credit, feed),
            Message::StreamClose(close) => self.close_stream(close.stream, None, false),
            // A second hello, or a message only a host sends, means nothing
            // from a client.
            _ => {}
        }
    }

    /// Answers one request, now or once its work is done.
    fn request(&mut self, channels: &ClientChannels<'static>, request: &Request) {
        match self.answer(channels, request) {
            Routed::Now(answer) => self.outbox.push(answer),
            Routed::Later(answer) => self
                .later
                .push(Box::pin(async { Worked::Answer(answer.await) })),
        }
    }

    /// The answer to one request: an error naming the channel when it is not
    /// served yet, otherwise the features', now or once its work is done.
    fn answer(&mut self, channels: &ClientChannels<'static>, request: &Request) -> Routed {
        if let Some(later) = unserved::later(&request.channel) {
            return Routed::Now(Message::Error(ErrorReply {
                id: request.id,
                channel: request.channel.clone(),
                code: ErrorCode::Unavailable,
                message: unserved::refusal(&request.channel, later),
            }));
        }
        let mut stop = None;
        let caller = Caller::speaking(self.client, self.protocol);
        let mut router = router(&self.features, channels.capabilities(), caller, &mut stop);
        let answer = self.in_flight.routing(|| router.route(request));
        drop(router);
        // Taken before the answer is queued, so nothing asked once the client
        // has its answer replaces it. A later stop finds it taken and is
        // answered all the same. `host:stop` is answered at once, and carried
        // out once what this connection asked for before it has finished.
        if matches!(answer, Routed::Now(Message::Response(_)))
            && let Some(reserved) = stop.and_then(|reason| self.stopper.reserve(reason))
        {
            self.stop_after_flush = Some((reserved, self.in_flight.earlier()));
        }
        if self.phone {
            phone::answer(&request.channel, answer)
        } else {
            answer
        }
    }

    /// Starts a subscription: with its channel's state when it carries one,
    /// with nothing until the next event when it does not. A topic of a keyed
    /// channel starts once its state has been worked out.
    fn subscribe(&mut self, channels: &mut ClientChannels<'static>, subscribe: &Subscribe) {
        let subscription = subscribe.subscription;
        self.snapshot_seq.remove(&subscription);
        self.starting.remove(&subscription);
        let refuse = |message: String| {
            Message::SubscriptionError(SubscriptionError {
                subscription,
                channel: subscribe.channel.clone(),
                code: ErrorCode::Unavailable,
                message,
            })
        };
        if let Some(later) = unserved::later(&subscribe.channel) {
            // A number reused for this one ends what it was before.
            channels.unsubscribe(subscription);
            return self
                .outbox
                .push(refuse(unserved::refusal(&subscribe.channel, later)));
        }
        let decl = match channels.subscribe(subscribe) {
            Ok(decl) => decl,
            Err(refusal) => return self.outbox.push(Message::SubscriptionError(refusal)),
        };
        let start = self
            .features
            .events()
            .start(decl.name(), channels.key_of(subscription));
        match start {
            Some(Start::Snapshot { seq, state }) => {
                self.snapshot_seq.insert(subscription, seq);
                let state = if self.phone {
                    phone::state(decl.name(), state)
                } else {
                    state
                };
                let snapshot = Message::Snapshot(Snapshot {
                    subscription,
                    seq,
                    state,
                });
                self.outbox.push(snapshot);
            }
            Some(Start::Quiet) => {}
            Some(Start::Later(start)) => {
                let token = self.next_token();
                self.starting.insert(
                    subscription,
                    Starting {
                        token,
                        held: Vec::new(),
                    },
                );
                let (channel, is_phone) = (decl.name(), self.phone);
                self.later.push(Box::pin(async move {
                    let mut start = start.await;
                    if is_phone {
                        start = start.map(|(seq, state)| (seq, phone::state(channel, state)));
                    }
                    Worked::Started {
                        subscription,
                        token,
                        start,
                    }
                }));
            }
            None => {
                channels.unsubscribe(subscription);
                self.outbox.push(refuse(format!(
                    "This host does not serve `{}`.",
                    decl.name()
                )));
            }
        }
    }

    /// A subscription to a keyed channel starts with its snapshot, then what
    /// was published on its topic since. One ended or begun again meanwhile is
    /// not started by the work of the one before.
    fn started(
        &mut self,
        channels: &mut ClientChannels<'static>,
        subscription: u64,
        token: u64,
        start: Result<(u64, Payload), String>,
    ) {
        if self
            .starting
            .get(&subscription)
            .is_none_or(|starting| starting.token != token)
        {
            return;
        }
        let Some(starting) = self.starting.remove(&subscription) else {
            return;
        };
        match start {
            Ok((seq, state)) => {
                self.snapshot_seq.insert(subscription, seq);
                self.outbox.push(Message::Snapshot(Snapshot {
                    subscription,
                    seq,
                    state,
                }));
                for published in starting.held {
                    if published.seq > seq {
                        self.push_event(subscription, &published);
                    }
                }
            }
            Err(message) => {
                let channel = channels.channel_of(subscription).unwrap_or_default();
                channels.unsubscribe(subscription);
                self.features.subscriptions_changed(self.client, channels);
                self.outbox
                    .push(Message::SubscriptionError(SubscriptionError {
                        subscription,
                        channel: channel.to_owned(),
                        code: ErrorCode::Unavailable,
                        message,
                    }));
            }
        }
    }

    /// One publication, to each of this client's subscriptions to its
    /// channel that its snapshot did not already cover, unless it is
    /// addressed to another client.
    fn publication(&mut self, channels: &ClientChannels<'static>, published: Publication) {
        if !published.is_for(self.client) {
            return;
        }
        let topic = channels.subscriptions_to_topic(published.channel, published.key.as_ref());
        for subscription in topic {
            if let Some(starting) = self.starting.get_mut(&subscription) {
                starting.held.push(published.clone());
                continue;
            }
            if self
                .snapshot_seq
                .get(&subscription)
                .is_some_and(|covered| published.seq <= *covered)
            {
                continue;
            }
            self.push_event(subscription, &published);
        }
    }

    fn push_event(&mut self, subscription: u64, published: &Publication) {
        let payload = if self.phone {
            phone::event(published.channel, &published.payload)
        } else {
            Payload::clone(&published.payload)
        };
        self.outbox.push(Message::Event(Event {
            subscription,
            seq: published.seq,
            payload,
        }));
    }

    /// Opens a stream: the feature serving its channel attaches the client
    /// to a terminal, whose screen and then live output the stream carries
    /// and into which what the client sends is typed, or opens a connection
    /// on the host's loopback, which the stream carries both ways. Work that
    /// takes time is waited on while the connection serves on.
    fn open_stream(
        &mut self,
        channels: &ClientChannels<'static>,
        open: &StreamOpen,
        feed: &mpsc::UnboundedSender<Feed>,
    ) {
        let refuse = |reason: String| {
            Message::StreamClose(StreamClose {
                stream: open.stream,
                reason: Some(reason),
            })
        };
        if let Some(later) = unserved::later(&open.channel) {
            return self
                .outbox
                .push(refuse(unserved::refusal(&open.channel, later)));
        }
        let decl = match channels.open_stream(open) {
            Ok(decl) => decl,
            Err(close) => return self.outbox.push(Message::StreamClose(close)),
        };
        // A stream number reused while open replaces the earlier stream.
        self.close_stream(open.stream, None, false);
        let stream = open.stream;
        let features = Arc::clone(&self.features);
        let Some(opening) = features.streams().open(
            decl.name(),
            Viewer {
                client: self.client,
                phone: self.phone,
                protocol: self.protocol,
            },
            &open.params,
        ) else {
            return self.outbox.push(refuse(format!(
                "This host does not serve `{}`.",
                decl.name()
            )));
        };
        let token = self.next_token();
        let input = CreditReceiver::new(stream, DEFAULT_INITIAL_CREDIT);
        match opening {
            StreamOpening::Now(Ok(attachment)) => {
                self.carry(stream, token, input, attachment, Vec::new(), feed);
            }
            StreamOpening::Now(Err(why)) => self.outbox.push(refuse(why)),
            StreamOpening::Later(work) => {
                let feed = feed.clone();
                let work = tokio::spawn(async move {
                    let opened = work.await;
                    let _ = feed.send(Feed {
                        stream,
                        token,
                        fed: Fed::Opened(opened),
                    });
                });
                self.streams.insert(
                    stream,
                    OpenStream {
                        token,
                        input,
                        carried: Carried::Opening {
                            work,
                            sent: Vec::new(),
                        },
                    },
                );
            }
        }
    }

    fn next_token(&mut self) -> u64 {
        self.tokens += 1;
        self.tokens
    }

    /// Starts carrying `attachment` on `stream`, with `sent`, what the client
    /// sent while it was being opened.
    fn carry(
        &mut self,
        stream: u64,
        token: u64,
        mut input: CreditReceiver,
        attachment: StreamAttachment,
        sent: Vec<u8>,
        feed: &mpsc::UnboundedSender<Feed>,
    ) {
        self.outbox.open_stream(stream, DEFAULT_INITIAL_CREDIT);
        let carried = match attachment {
            StreamAttachment::Terminal(mut terminal) => {
                let shown = self
                    .outbox
                    .sender(stream)
                    .ok()
                    .and_then(|sender| streams::begin(sender, &mut terminal.attachment));
                if !sent.is_empty() {
                    let number = terminal.attachment.number;
                    let _ = terminal.session.input_from(self.client, number, &sent);
                    let credit = input.grant(sent.len() as u64);
                    self.outbox.push(Message::StreamCredit(credit));
                }
                Carried::Terminal {
                    session: terminal.session,
                    attachment: terminal.attachment.number,
                    forward: streams::forward_output(
                        stream,
                        token,
                        terminal.attachment.output,
                        feed.clone(),
                    ),
                    behind: false,
                    shown,
                }
            }
            StreamAttachment::Socket(socket) => {
                let (to_socket, from_client) = mpsc::unbounded_channel();
                let room = Arc::new(Semaphore::new(
                    usize::try_from(DEFAULT_INITIAL_CREDIT).unwrap_or(usize::MAX),
                ));
                let (read, write) = socket.socket.into_split();
                if !sent.is_empty() {
                    let _ = to_socket.send(sent);
                }
                Carried::Socket {
                    to_socket,
                    reader: streams::read_socket(
                        read,
                        Arc::clone(&room),
                        socket.ended,
                        stream,
                        token,
                        feed.clone(),
                    ),
                    room,
                    writer: streams::write_socket(write, from_client, stream, token, feed.clone()),
                }
            }
        };
        self.streams.insert(
            stream,
            OpenStream {
                token,
                input,
                carried,
            },
        );
    }

    /// Bytes the client sent on a stream: keys typed into a terminal, or
    /// bytes for a socket, which are granted back once written.
    fn input(&mut self, data: &StreamData) {
        let client = self.client;
        let Some(open) = self.streams.get_mut(&data.stream) else {
            return;
        };
        if let Err(err) = open.input.accept(data) {
            return self.close_stream(data.stream, Some(err.to_string()), false);
        }
        let typed = match &mut open.carried {
            Carried::Terminal {
                session,
                attachment,
                ..
            } => {
                let typed = session.input_from(client, *attachment, &data.data.0);
                let credit: StreamCredit = open.input.grant(data.data.0.len() as u64);
                self.outbox.push(Message::StreamCredit(credit));
                typed.map_err(|err| err.to_string())
            }
            Carried::Opening { sent, .. } => {
                sent.extend_from_slice(&data.data.0);
                Ok(())
            }
            Carried::Socket { to_socket, .. } => {
                let _ = to_socket.send(data.data.0.clone());
                Ok(())
            }
        };
        if let Err(err) = typed {
            self.close_stream(data.stream, Some(err), true);
        }
    }

    /// Credit the client granted on a stream: more a socket may read, and
    /// for a terminal that fell behind, the moment to catch it up.
    fn credit(&mut self, credit: &StreamCredit, feed: &mpsc::UnboundedSender<Feed>) {
        // Credit for a stream already closed is nothing to act on.
        let _ = self.outbox.grant(credit);
        let Some(open) = self.streams.get(&credit.stream) else {
            return;
        };
        match &open.carried {
            Carried::Socket { room, .. } => {
                let most = Semaphore::MAX_PERMITS.saturating_sub(room.available_permits());
                room.add_permits(
                    usize::try_from(credit.bytes)
                        .unwrap_or(usize::MAX)
                        .min(most),
                );
            }
            Carried::Terminal { behind: true, .. } => self.catch_up(credit.stream, feed),
            _ => {}
        }
    }

    /// Catches a terminal stream that fell behind up: it is attached afresh
    /// and sent a reset and the session's current screen, then streams on. A
    /// client that follows it is told so with the screen, whose first byte is
    /// a reset already. One whose terminal the client has since opened on
    /// another stream has nothing to catch up on: that one is sent it.
    fn catch_up(&mut self, stream: u64, feed: &mpsc::UnboundedSender<Feed>) {
        let token = self.next_token();
        let client = self.client;
        let Some(open) = self.streams.get_mut(&stream) else {
            return;
        };
        let Carried::Terminal {
            session,
            attachment: attached,
            forward,
            behind,
            shown,
        } = &mut open.carried
        else {
            return;
        };
        // Attaching again replaces the attachment it fell behind on, whose
        // output stops with it. A watcher stays one.
        match session.reattach(client, *attached) {
            Ok(None) => {}
            Ok(Some(mut attachment)) => {
                *attached = attachment.number;
                forward.abort();
                if let Ok(sender) = self.outbox.sender(stream) {
                    sender.discard();
                    if attachment.view.is_none() {
                        sender.write_fill(RESET);
                    }
                    *shown = streams::begin(sender, &mut attachment);
                }
                *forward = streams::forward_output(stream, token, attachment.output, feed.clone());
                *behind = false;
                open.token = token;
            }
            // The session has ended since: the stream closes as an ended
            // session's does.
            Err(_) => {
                let _ = self.outbox.discard(stream);
                self.closing.insert(stream);
            }
        }
    }

    /// What one of the streams' tasks has for the connection.
    fn fed(&mut self, feed: Feed, sender: &mpsc::UnboundedSender<Feed>) {
        let Feed { stream, token, fed } = feed;
        if self
            .streams
            .get(&stream)
            .is_none_or(|open| open.token != token)
        {
            return;
        }
        match fed {
            Fed::Output(output) => self.session_output(stream, output),
            Fed::Opened(Ok(attachment)) => {
                let Some(open) = self.streams.remove(&stream) else {
                    return;
                };
                let sent = match open.carried {
                    Carried::Opening { sent, .. } => sent,
                    other => {
                        // Opened once only; anything else is left as it is.
                        self.streams.insert(
                            stream,
                            OpenStream {
                                carried: other,
                                ..open
                            },
                        );
                        return;
                    }
                };
                self.carry(stream, token, open.input, attachment, sent, sender);
            }
            Fed::Opened(Err(why)) | Fed::Ended(Some(why)) => {
                self.close_stream(stream, Some(why), true);
            }
            Fed::Received(bytes) => {
                let _ = self.outbox.write(stream, &bytes);
            }
            Fed::Written(bytes) => {
                if let Some(open) = self.streams.get_mut(&stream) {
                    let credit = open.input.grant(bytes);
                    self.outbox.push(Message::StreamCredit(credit));
                }
            }
            // The server closed the connection: the stream closes once what
            // it sent has gone.
            Fed::Ended(None) => {
                self.closing.insert(stream);
            }
        }
    }

    fn session_output(&mut self, stream: u64, output: SessionOutput) {
        let Some(OpenStream {
            carried: Carried::Terminal { behind, shown, .. },
            ..
        }) = self.streams.get_mut(&stream)
        else {
            return;
        };
        let Ok(sender) = self.outbox.sender(stream) else {
            return;
        };
        match output {
            // A client that fell behind is sent nothing until it has caught
            // up: the screen it is then sent already holds this.
            SessionOutput::Data(_) | SessionOutput::Resized(_) | SessionOutput::Answers(_)
                if *behind => {}
            SessionOutput::Data(ref bytes) => {
                if let Some(shown) = shown {
                    shown.pass(stream, &output);
                }
                sender.write(bytes);
                if sender.behind_by() > BEHIND_LIMIT {
                    sender.discard();
                    *behind = true;
                }
            }
            // Said only to a client that follows the terminal.
            SessionOutput::Resized(_) | SessionOutput::Answers(_) => {
                if let Some(state) = shown.as_mut().and_then(|shown| shown.pass(stream, &output)) {
                    sender.write_state(state);
                    if sender.states_waiting() > STATES_LIMIT {
                        sender.discard();
                        *behind = true;
                    }
                }
            }
            // Closed once the output before it has gone; the exit code
            // travels on `session:exit`.
            SessionOutput::Exited(_) => {
                self.closing.insert(stream);
            }
        }
    }

    /// Ends one stream. With `tell`, the client is sent the close, after any
    /// output still queued for it.
    fn close_stream(&mut self, stream: u64, reason: Option<String>, tell: bool) {
        let Some(open) = self.streams.remove(&stream) else {
            return;
        };
        open.carried.stop();
        if let Some((session, attachment)) = open.carried.terminal() {
            session.detach_from(self.client, attachment);
        }
        self.closing.remove(&stream);
        self.outbox.close_stream(stream);
        if tell || reason.is_some() {
            self.outbox
                .push(Message::StreamClose(StreamClose { stream, reason }));
        }
    }

    /// Takes everything the client's credit allows from the outbox into what
    /// is to be written, then closes the streams of ended sessions whose
    /// output has all been taken.
    fn fill(&mut self) -> std::io::Result<()> {
        loop {
            while let Some(message) = self.outbox.next_message() {
                let frame = self
                    .framing
                    .encode(&message)
                    .map_err(std::io::Error::other)?;
                let sealed = self.sealer.seal(&frame).map_err(std::io::Error::other)?;
                self.unsent.extend_from_slice(&sealed);
            }
            let drained: Vec<u64> = self
                .closing
                .iter()
                .copied()
                .filter(|stream| {
                    self.outbox
                        .stream(*stream)
                        .is_none_or(CreditSender::is_empty)
                })
                .collect();
            if drained.is_empty() {
                return Ok(());
            }
            for stream in drained {
                self.close_stream(stream, None, true);
            }
        }
    }

    /// Writes one message at once, before the loop that writes the rest
    /// starts.
    async fn write(&mut self, message: &Message) -> std::io::Result<()> {
        let frame = encode_frame(message).map_err(std::io::Error::other)?;
        let sealed = self.sealer.seal(&frame).map_err(std::io::Error::other)?;
        self.writer.write_all(&sealed).await
    }

    /// The client's socket took `n` more of what was to be written.
    fn wrote(&mut self, n: usize) {
        self.unsent_from += n;
        if self.unsent_from >= self.unsent.len() {
            self.unsent.clear();
            self.unsent_from = 0;
        }
    }

    /// Writes everything the client's credit allows and waits until the
    /// socket has taken it all.
    async fn send_all(&mut self) -> std::io::Result<()> {
        self.fill()?;
        self.writer
            .write_all(&self.unsent[self.unsent_from..])
            .await?;
        self.unsent.clear();
        self.unsent_from = 0;
        Ok(())
    }

    /// The client has gone: its sessions run on without it.
    fn detach_all(&mut self) {
        for (_, open) in self.streams.drain() {
            open.carried.stop();
            if let Some((session, _)) = open.carried.terminal() {
                session.detach(self.client);
            }
        }
    }
}

/// Whether a refusal is one this host answers by looking at its own
/// computer's desktop app ([`Updates::update_refused_desktop`]): a desktop
/// too old to talk to this host cannot ask it for an update, so the host
/// updates this computer's app itself. Only a desktop on this computer: one
/// reaching it from another computer (`away`) is a different app, which
/// this host neither updates nor speaks for.
///
/// [`Updates::update_refused_desktop`]: crate::server::features::update::Updates::update_refused_desktop
fn updates_local_desktop(refused: &Refused, kind: ClientKind, away: bool) -> bool {
    refused.update == UpdateSide::Client && kind == ClientKind::Desktop && !away
}
