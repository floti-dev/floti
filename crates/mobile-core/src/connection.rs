//! One connection to one host, as the app holds it. Payloads cross into
//! JavaScript as JSON text, so the app uses the TypeScript types
//! `floti-protocol` generates and nothing here is written per channel.
//!
//! The core makes one connection and says how it ended; when to try again is
//! the app's to decide, with another [`Connection`].

use std::fmt;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::channel::{RequestChannel, from_payload, to_payload};
use floti_protocol::channels::host::HostPing;
use floti_protocol::channels::workspace::ReadAppInfo;
use floti_protocol::early::Early;
use floti_protocol::message::{Hello, Welcome};
use floti_protocol::noise::{Initiator, KEY_LEN, KeyPair, PrivateKey, PublicKey};
use floti_protocol::{Capability, Message, Payload};
use floti_route::{LastRelay, LastTime, RouteStream, Way};
use floti_screen_resize::Console;
use tokio::runtime::Runtime;
use tokio::sync::Notify;
use tokio::task::{AbortHandle, JoinHandle};
use zeroize::Zeroizing;

use crate::door::{self, Door, DoorTarget, halves};
use crate::error::{ConnectError, RequestError};
use crate::floti::{Floti, Next, SYSTEM_LINE, probe_line};
use crate::heard::{Heard, unless_silent};
use crate::keys::ssh_public_key;
use crate::listeners::{
    CloseReason, ConnectionListener, ConnectionState, StreamListener, SubscriptionListener,
    serve_states, serve_stream, serve_subscription,
};
use crate::mailbox::{Receiver, Sender, mailbox};
use crate::packed::{Packed, from_json};
use crate::registry::OPEN;
use crate::route::Route;
use crate::router::Router;
use crate::session::{
    HostKey, Incoming, Input, Outgoing, Output, SendError, Unfinished, begin, handshake, hello,
    say_hello, say_it_is_here,
};
use crate::ssh::{SshSession, SshSigner, SshTarget, fingerprint};
use crate::steps::{Step, StepTimes, Steps};
use crate::terminal::{self, TerminalKey, TerminalListener, TerminalStream};

/// How long nothing may be heard while connecting, from reaching the server to
/// the host's welcome, and how long it may take in all: one that says a little
/// now and then is not waited for without end.
const CONNECT_SILENCE: Duration = Duration::from_secs(30);
const CONNECT_DEADLINE: Duration = Duration::from_secs(90);

/// How long a closed connection may take to say goodbye. One whose network
/// has gone cannot.
const GOODBYE: Duration = Duration::from_secs(2);

/// How often a connection that is quiet asks the host whether it is still
/// there. One that three go unanswered on has ended.
const KEEPALIVE: Duration = Duration::from_secs(20);
const MOST_UNANSWERED: u32 = 3;

/// What floti is run with to relay the protocol to the host on that computer.
const CONNECT: &str = "connect";

/// What floti is run with to print the public key of the host on that
/// computer.
const HOST_KEY: &str = "connect --host-key";

/// Asks whether a host is running there, and starts none: it prints how many
/// sessions the host has, and ends as `floti connect` does where none is
/// running. On some computers `floti connect` itself would start one.
const IS_RUNNING: &str = "update-stop --ask";

/// How long a host that did not prove its key has to say which it is known by.
const ANOTHER_KEY_DEADLINE: Duration = Duration::from_secs(10);

/// The process's one runtime. JavaScript polls the exported futures on
/// threads of its own, so what needs tokio runs here and is awaited there.
pub(crate) static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("floti")
        .enable_all()
        .build()
        .expect("start the async runtime")
});

/// The keys a host was reached by, for the app to keep and to give back at
/// the next connection.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct Pins {
    /// The SSH server's public key, as OpenSSH writes one. `None` for a host
    /// reached by its own door, which has none.
    pub ssh_host_key: Option<String>,
    /// The Floti host's public key, as 64 hex digits.
    pub floti_host_key: Option<String>,
    /// Whether the host with that key said that it takes `hello` and the first
    /// asks in the first message at its own door.
    #[uniffi(default = false)]
    pub takes_early: bool,
}

/// The keys of [`Pins`] in the form a person compares: what the app shows of
/// them.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Fingerprints {
    /// The SSH server's, as `ssh-keygen -l` writes it, where there is one.
    pub ssh_host_key: Option<String>,
    /// The Floti host's, as [`ConnectError::HostKeyChanged`] names it.
    pub floti_host_key: String,
}

/// The way that led to a host, for the app to keep and to give back at the
/// next connection, which tries it first.
#[derive(Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct LastWay {
    /// By the host's address from anywhere, or its own door.
    pub by_route: bool,
    /// The URL of the relay that led there. It is no secret.
    pub relay: Option<String>,
    /// How long that relay took, in milliseconds.
    pub relay_ms: Option<u32>,
    /// The computer's own addresses it was reached at without a relay, the
    /// newest first. They say where it is: kept with what else the app keeps
    /// of it, and never logged, shown or sent.
    pub direct: Vec<String>,
}

/// How many of a computer's own addresses are kept: the networks the phone
/// meets it on, and a port of before.
const MOST_DIRECT: usize = 4;

impl fmt::Debug for LastWay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LastWay")
            .field("by_route", &self.by_route)
            .field("relay", &self.relay)
            .field("relay_ms", &self.relay_ms)
            .field("direct", &self.direct.len())
            .finish()
    }
}

impl LastWay {
    fn of(by_route: bool, relay: Option<&LastRelay>, direct: Vec<String>) -> Self {
        Self {
            by_route,
            relay: relay.map(|relay| relay.url.clone()),
            relay_ms: relay.map(|relay| millis(relay.took)),
            direct,
        }
    }

    /// This, with the addresses it goes to `now` before those of before.
    fn going_to(mut self, now: &[SocketAddr]) -> Self {
        let mut direct: Vec<_> = now.iter().map(ToString::to_string).collect();
        for before in self.direct {
            if !direct.contains(&before) {
                direct.push(before);
            }
        }
        direct.truncate(MOST_DIRECT);
        self.direct = direct;
        self
    }

    fn last_time(&self) -> LastTime {
        let relay = self.relay.as_ref().map(|url| LastRelay {
            url: url.clone(),
            took: Duration::from_millis(self.relay_ms.unwrap_or(0).into()),
        });
        let direct = self.direct.iter().filter_map(|at| at.parse().ok());
        LastTime {
            relay,
            direct: direct.collect(),
        }
    }
}

fn millis(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

/// What has come from the host over one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Received {
    pub bytes: u64,
    /// How long nothing has come.
    pub quiet_ms: u32,
}

/// How long ago what a subscription was given last came from the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct CameAgo {
    /// The first bytes of the message that brought it.
    pub first_ms: u32,
    /// The last.
    pub whole_ms: u32,
}

/// How a host is reached.
#[derive(Clone, uniffi::Enum)]
pub enum Reach {
    /// By the SSH server of its computer, where `floti connect` is run.
    Ssh {
        host: String,
        port: u16,
        user: String,
        /// The phone's SSH key: its public point, uncompressed.
        public_point: Vec<u8>,
        /// The last connection's `floti_path`; `None` at the first.
        floti_path: Option<String>,
        /// Its host's address from anywhere, as the host said it on
        /// `route:state`, to try beside `host`. `None` when it said none.
        route: Option<Route>,
    },
    /// By the host's own door, for a phone that was added by a code. The pins
    /// hold the host's key from the first connection on.
    Door {
        door: Door,
        /// The code's, at the first connection, and at another try of one that
        /// did not get an answer. `None` once the phone was let in.
        secret: Option<String>,
    },
}

impl Reach {
    /// The host as errors name it.
    fn at(&self) -> &str {
        match self {
            Self::Ssh { host, .. } => host,
            Self::Door { .. } => door::AT,
        }
    }
}

/// Which host to connect to, and as whom.
#[derive(Clone, uniffi::Record)]
pub struct ConnectOptions {
    pub reach: Reach,
    /// The phone's Noise device key, from the OS's secure storage.
    pub device_key: Vec<u8>,
    /// What the host's list of attached devices calls the phone.
    pub device_name: Option<String>,
    /// What the app draws, by the protocol's names, such as "terminal". The
    /// host serves only the channels these cover.
    pub capabilities: Vec<String>,
    /// What the last connection pinned; empty at the first over SSH.
    pub pins: Pins,
    /// The app's own id for the host. An answer given in a notification goes
    /// over the connection made while it is open. `None` keeps it to whoever
    /// made it.
    pub host_id: Option<String>,
    /// The last connection's `way`; the default at the first.
    pub last: LastWay,
}

/// A connection that was made.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Connected {
    /// What to pin for this host.
    pub pins: Pins,
    pub fingerprints: Fingerprints,
    /// Where floti is on that computer, when the login's PATH does not have
    /// it, for the next connection to run it there at once.
    pub floti_path: Option<String>,
    /// The way that led there.
    pub way: LastWay,
    /// The host's `Welcome`, as JSON: its version, its backends and the
    /// capabilities it accepted.
    pub welcome_json: String,
}

/// Where a connection is in its life. Each comes once, in this order, though
/// it may close from any.
enum Phase {
    New,
    Connecting,
    Ready(Box<Router>),
    Closed,
}

/// What the app's handles and the connection's tasks share.
pub(crate) struct Shared {
    phase: Mutex<Phase>,
    /// Told when there may be something to send, or nothing more to.
    outgoing: Notify,
    states: Sender<ConnectionState>,
    /// Counts whatever comes from the host.
    heard: AtomicU64,
    /// What the programs on the host's computer run in, once it said.
    console: OnceLock<Console>,
}

impl Shared {
    /// One in `phase`, and what is to be told of it from here on.
    fn new(phase: Phase) -> (Self, Receiver<ConnectionState>) {
        let (states, waiting) = mailbox();
        let shared = Self {
            phase: Mutex::new(phase),
            outgoing: Notify::new(),
            states,
            heard: AtomicU64::new(0),
            console: OnceLock::new(),
        };
        (shared, waiting)
    }

    /// One that is open, to a host that says nothing.
    #[cfg(test)]
    pub fn opened() -> Arc<Self> {
        Arc::new(Self::new(Phase::Ready(Box::default())).0)
    }

    /// Tells the connection's listener. Called with the phase locked, so it is
    /// told in order.
    fn say(&self, state: ConnectionState) {
        self.states.put(state);
    }

    fn lock(&self) -> MutexGuard<'_, Phase> {
        self.phase.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What `act` makes of the router, then whatever it left to send goes
    /// out. `None` when the connection is not open.
    pub fn with<T>(&self, act: impl FnOnce(&mut Router) -> T) -> Option<T> {
        let done = match &mut *self.lock() {
            Phase::Ready(router) => act(router),
            _ => return None,
        };
        self.outgoing.notify_one();
        Some(done)
    }

    /// Moves on to `next` from the phase before it, and says so. False when
    /// the connection was closed meanwhile.
    fn move_on(&self, next: Phase, state: ConnectionState) -> bool {
        let mut phase = self.lock();
        let follows = matches!(
            (&*phase, &next),
            (Phase::New, Phase::Connecting) | (Phase::Connecting, Phase::Ready(_))
        );
        if follows {
            *phase = next;
            self.say(state);
        }
        follows
    }

    /// Says the host's computer is reached and the login there done, unless the
    /// connection was closed meanwhile.
    fn logged_in(&self) {
        let phase = self.lock();
        if matches!(*phase, Phase::Connecting) {
            self.say(ConnectionState::LoggedIn);
        }
    }

    /// Ends the connection for `reason`, unless it has ended.
    pub fn end(&self, reason: CloseReason) {
        let mut phase = self.lock();
        let ended = std::mem::replace(&mut *phase, Phase::Closed);
        if matches!(ended, Phase::Closed) {
            return;
        }
        self.say(ConnectionState::Closed { reason });
        drop(phase);
        if let Phase::Ready(router) = ended {
            router.end();
        }
        self.outgoing.notify_one();
    }
}

/// What the programs on the host's computer run in, asked of it once. `None`
/// when it did not say. It keeps no connection while it waits.
pub(crate) async fn console(connection: Weak<Shared>) -> Option<Console> {
    let asked = {
        let shared = connection.upgrade()?;
        if let Some(console) = shared.console.get() {
            return Some(*console);
        }
        shared.with(|router| router.request(ReadAppInfo::NAME.to_owned(), Payload::Null))?
    };
    let answer = asked.await.ok()?.ok()?;
    let info: <ReadAppInfo as RequestChannel>::Response = from_payload(&answer).ok()?;
    let console = Console::of(info.windows_build);
    if let Some(shared) = connection.upgrade() {
        let _ = shared.console.set(console);
    }
    Some(console)
}

/// What connecting takes, checked and ready to use.
struct Setup {
    at: String,
    to: To,
    device: KeyPair,
    device_name: Option<String>,
    capabilities: Vec<String>,
    last: LastWay,
}

/// A [`Reach`], checked.
enum To {
    Ssh(Box<Login>),
    Door {
        door: DoorTarget,
        host: PublicKey,
        /// The host takes an early message, and this phone is no new one.
        early: bool,
    },
}

/// A login on the host's computer to make, and what is run there.
struct Login {
    target: SshTarget,
    key: russh::keys::PublicKey,
    signer: Arc<dyn SshSigner>,
    pinned_server: Option<russh::keys::PublicKey>,
    pinned_host: Option<PublicKey>,
    floti: Floti,
    /// Connect only to a host that is running, and start none.
    only_running: bool,
}

/// The tasks a connection runs, which end with it.
#[derive(Default)]
struct Tasks {
    connecting: Option<AbortHandle>,
    reading: Option<AbortHandle>,
    writing: Option<JoinHandle<()>>,
    asking: Option<AbortHandle>,
}

/// One connection to a host. Dropping it ends it.
#[derive(uniffi::Object)]
pub struct Connection {
    me: Weak<Self>,
    host_id: Option<String>,
    /// Which way it goes, for one that may go through a relay.
    way: OnceLock<Way>,
    /// What it answered of its way as it was made.
    made_by: OnceLock<LastWay>,
    at: String,
    /// Taken by the first [`connect`](Self::connect).
    setup: Mutex<Option<Result<Setup, ConnectError>>>,
    shared: Arc<Shared>,
    steps: Arc<Steps>,
    heard: Arc<Heard>,
    tasks: Mutex<Tasks>,
}

#[uniffi::export]
impl Connection {
    /// A connection to make with [`connect`](Self::connect). `listener` is
    /// told each state it comes to, its end last. `signer` is asked only over
    /// SSH.
    #[uniffi::constructor]
    pub fn new(
        options: ConnectOptions,
        signer: Arc<dyn SshSigner>,
        listener: Arc<dyn ConnectionListener>,
    ) -> Arc<Self> {
        let (connection, waiting) = Self::to_make(options, signer, false);
        RUNTIME.spawn(serve_states(waiting, listener));
        connection
    }

    /// Connects: the way there, the Noise handshake and `hello`. It is made
    /// once; the app tries again with another `Connection`.
    pub async fn connect(&self) -> Result<Connected, ConnectError> {
        let setup = lock(&self.setup).take().ok_or_else(|| {
            invalid("this connection was made already: make another to try again")
        })?;
        if !self
            .shared
            .move_on(Phase::Connecting, ConnectionState::Connecting)
        {
            return Err(self.closed());
        }
        // Dropped by a caller that gave up, the attempt ends with it.
        let mut attempt = Attempt {
            shared: &self.shared,
            making: None,
        };
        let made = match setup {
            Ok(setup) => {
                let making = {
                    // `close` ends the connection and then takes the tasks,
                    // so under their lock it is either seen here or it finds
                    // this one.
                    let mut tasks = lock(&self.tasks);
                    if matches!(*self.shared.lock(), Phase::Closed) {
                        return Err(self.closed());
                    }
                    let making = RUNTIME.spawn(open_in_time(
                        setup,
                        Arc::clone(&self.shared),
                        Arc::clone(&self.steps),
                        Arc::clone(&self.heard),
                    ));
                    tasks.connecting = Some(making.abort_handle());
                    making
                };
                attempt.making = Some(making.abort_handle());
                // Ended by `close`, whose word the state below is.
                making.await.unwrap_or_else(|_| Err(self.closed()))
            }
            Err(error) => Err(error),
        };
        attempt.making = None;
        self.steps.end();
        match made {
            Ok(open) => {
                let connected = self.begin(open)?;
                if let Some(host) = &self.host_id {
                    OPEN.made(host, Weak::clone(&self.me));
                }
                Ok(connected)
            }
            Err(error) => {
                self.shared.end(CloseReason::NotConnected {
                    error: error.clone(),
                });
                Err(error)
            }
        }
    }

    /// Whether a relay passes it on now. That changes under it: one that began
    /// through a relay goes on directly once a way is found, and back.
    pub fn is_relayed(&self) -> bool {
        self.way.get().is_some_and(Way::is_relayed)
    }

    /// The way there as it is now, for the next connection: the computer's own
    /// addresses are found only while one is open. `None` before it is made.
    pub fn way(&self) -> Option<LastWay> {
        let now = self.way.get().map(Way::direct).unwrap_or_default();
        Some(self.made_by.get()?.clone().going_to(&now))
    }

    /// How long each step of connecting took, or has until now.
    pub fn step_times(&self) -> StepTimes {
        self.steps.times()
    }

    /// What has come from the host until now, whatever it was: a connection
    /// that something comes by is only slow.
    pub fn received(&self) -> Received {
        Received {
            bytes: self.heard.bytes(),
            quiet_ms: millis(self.heard.quiet()),
        }
    }

    /// Calls the request channel `channel` with `payload` and answers its
    /// response. A channel that takes nothing takes `null`.
    pub async fn request(&self, channel: String, payload: Packed) -> Result<Packed, RequestError> {
        let payload = payload.into_payload().map_err(bad_payload)?;
        let answered = self
            .shared
            .with(|router| router.request(channel, payload))
            .ok_or(RequestError::Closed)?;
        let answer = answered.await.map_err(|_| RequestError::Closed)??;
        Packed::of(answer).map_err(bad_payload)
    }

    /// Follows the event channel `channel`, and on a keyed one the topic
    /// `key_json` names, until it is unsubscribed or ends. `listener` never
    /// misses an event of a channel with state, nor is given one twice: where
    /// some did not arrive, the subscription is made again and it is given a
    /// fresh snapshot.
    pub fn subscribe(
        &self,
        channel: String,
        key_json: Option<String>,
        listener: Arc<dyn SubscriptionListener>,
    ) -> Result<Arc<Subscription>, RequestError> {
        let key = key_json
            .as_deref()
            .map(from_json)
            .transpose()
            .map_err(bad_payload)?;
        let (handle, updates) = self
            .shared
            .with(|router| router.subscribe(channel, key))
            .ok_or(RequestError::Closed)??;
        let connection = Arc::downgrade(&self.shared);
        RUNTIME.spawn(serve_subscription(
            handle,
            updates,
            listener,
            connection.clone(),
        ));
        Ok(Arc::new(Subscription { handle, connection }))
    }

    /// Opens a stream on `channel`, on what `params_json` names. The host
    /// sends no faster than `listener` takes, whatever else the connection
    /// carries.
    pub fn open_stream(
        &self,
        channel: String,
        params_json: String,
        listener: Arc<dyn StreamListener>,
    ) -> Result<Arc<Stream>, RequestError> {
        let params = from_json(&params_json).map_err(bad_payload)?;
        let (stream, incoming) = self
            .shared
            .with(|router| router.open_stream(channel, params))
            .ok_or(RequestError::Closed)??;
        let connection = Arc::downgrade(&self.shared);
        RUNTIME.spawn(serve_stream(stream, incoming, listener, connection.clone()));
        Ok(Arc::new(Stream { stream, connection }))
    }

    /// Opens a stream on `channel`, on what `params_json` names, whose bytes go
    /// into the terminal of `key` and not to the app. The host goes on from
    /// where the terminal stands if it can. If not, the screen it had stays
    /// until this stream's is here.
    pub fn open_terminal(
        &self,
        key: TerminalKey,
        channel: String,
        params_json: String,
        listener: Arc<dyn TerminalListener>,
    ) -> Result<Arc<TerminalStream>, RequestError> {
        let mut params = from_json(&params_json).map_err(bad_payload)?;
        let opening = terminal::Opening::of(key);
        opening.follow_in(&mut params).map_err(bad_payload)?;
        let (stream, incoming) = self
            .shared
            .with(|router| router.open_stream(channel, params))
            .ok_or(RequestError::Closed)??;
        let connection = Arc::downgrade(&self.shared);
        Ok(opening.read(stream, incoming, listener, connection))
    }

    /// Whether the host still answers, within `timeout_ms`: one small round
    /// trip, for an app that comes back to a connection it left. It closes
    /// nothing.
    pub async fn probe(&self, timeout_ms: u32) -> bool {
        let Some(answered) = self
            .shared
            .with(|router| router.request(HostPing::NAME.to_owned(), Payload::Null))
        else {
            return false;
        };
        let within = Duration::from_millis(timeout_ms.into());
        let waited = RUNTIME.spawn(async move {
            // Any answer is the host's, an error too.
            matches!(tokio::time::timeout(within, answered).await, Ok(Ok(_)))
        });
        waited.await.unwrap_or(false)
    }

    /// Ends the connection. Everything waiting on it is told at once.
    pub async fn close(&self) {
        self.shared.end(CloseReason::ByApp);
        let Tasks {
            connecting,
            reading,
            writing,
            asking,
        } = std::mem::take(&mut *lock(&self.tasks));
        for task in [connecting, asking].into_iter().flatten() {
            task.abort();
        }
        let goodbye = RUNTIME.spawn(async move {
            if let Some(mut writing) = writing
                && tokio::time::timeout(GOODBYE, &mut writing).await.is_err()
            {
                writing.abort();
            }
            if let Some(reading) = reading {
                reading.abort();
            }
        });
        // An error is a panic there, and the connection has ended all the
        // same.
        let _ = goodbye.await;
    }
}

impl Connection {
    /// One to make, and what its listener is to be told. With `only_running`
    /// it is made to a host that is running, and starts none.
    fn to_make(
        options: ConnectOptions,
        signer: Arc<dyn SshSigner>,
        only_running: bool,
    ) -> (Arc<Self>, Receiver<ConnectionState>) {
        let (shared, waiting) = Shared::new(Phase::New);
        let connection = Arc::new_cyclic(|me| Self {
            me: Weak::clone(me),
            host_id: options.host_id.clone(),
            way: OnceLock::new(),
            made_by: OnceLock::new(),
            at: options.reach.at().to_owned(),
            setup: Mutex::new(Some(Setup::from_options(options, signer, only_running))),
            shared: Arc::new(shared),
            steps: Arc::default(),
            heard: Heard::new(),
            tasks: Mutex::default(),
        });
        (connection, waiting)
    }

    /// One to answer from a notification over. Nobody is at the computer for
    /// it, so it starts no host.
    pub(crate) fn to_running(options: ConnectOptions, signer: Arc<dyn SshSigner>) -> Arc<Self> {
        Self::to_make(options, signer, true).0
    }

    /// Whether it is made and has not ended, as far as is known: a path that
    /// died says nothing. [`probe`](Self::probe) asks the host.
    pub(crate) fn is_open(&self) -> bool {
        matches!(*self.shared.lock(), Phase::Ready(_))
    }

    /// What opens a stream on it. It does not keep the connection.
    pub(crate) fn shared(&self) -> Weak<Shared> {
        Arc::downgrade(&self.shared)
    }

    /// [`request`](Self::request), for this crate.
    pub(crate) async fn ask<C: RequestChannel>(
        &self,
        request: &C::Request,
    ) -> Result<C::Response, RequestError> {
        let payload = to_payload(request).map_err(|error| bad_payload(error.to_string()))?;
        let answered = self
            .shared
            .with(|router| router.request(C::NAME.to_owned(), payload))
            .ok_or(RequestError::Closed)?;
        let answer = answered.await.map_err(|_| RequestError::Closed)??;
        from_payload(&answer).map_err(bad_payload)
    }

    /// Reads and writes on tasks of their own, so an answer still arriving
    /// never holds up what is sent.
    fn begin(&self, open: Open) -> Result<Connected, ConnectError> {
        let mut tasks = lock(&self.tasks);
        tasks.connecting = None;
        let Open {
            ssh,
            way,
            incoming,
            outgoing,
            router,
            connected,
        } = open;
        let ready = Phase::Ready(Box::new(router));
        if !self.shared.move_on(ready, ConnectionState::Ready) {
            return Err(self.closed());
        }
        if let Some(way) = way {
            let _ = self.way.set(way);
        }
        let _ = self.made_by.set(connected.way.clone());
        let shared = &self.shared;
        let reading = RUNTIME.spawn(read(incoming, Arc::clone(shared)));
        tasks.reading = Some(reading.abort_handle());
        tasks.writing = Some(RUNTIME.spawn(write(ssh, outgoing, Arc::clone(shared))));
        let asking = RUNTIME.spawn(keep_asking(Arc::downgrade(shared)));
        tasks.asking = Some(asking.abort_handle());
        Ok(connected)
    }

    fn closed(&self) -> ConnectError {
        ConnectError::Closed {
            at: self.at.clone(),
        }
    }
}

#[cfg(test)]
impl Connection {
    /// One that is open, to a host that says nothing.
    pub(crate) fn opened() -> Arc<Self> {
        struct NoKey;
        #[async_trait::async_trait]
        impl SshSigner for NoKey {
            async fn sign(&self, _data: Vec<u8>) -> Result<Vec<u8>, crate::error::SignError> {
                unreachable!("nothing logs in")
            }
        }
        let options = ConnectOptions {
            reach: Reach::Ssh {
                host: "studio".to_owned(),
                port: 22,
                user: "me".to_owned(),
                public_point: Vec::new(),
                floti_path: None,
                route: None,
            },
            device_key: Vec::new(),
            device_name: None,
            capabilities: Vec::new(),
            pins: Pins::default(),
            host_id: None,
            last: LastWay::default(),
        };
        let (connection, _told) = Self::to_make(options, Arc::new(NoKey), false);
        *connection.shared.lock() = Phase::Ready(Box::default());
        connection
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let tasks = std::mem::take(&mut *lock(&self.tasks));
        let writing = tasks.writing.as_ref().map(JoinHandle::abort_handle);
        for task in [tasks.connecting, tasks.reading, tasks.asking, writing]
            .into_iter()
            .flatten()
        {
            task.abort();
        }
    }
}

/// An attempt to connect. Dropped before it is done, it ends the connection.
struct Attempt<'a> {
    shared: &'a Shared,
    making: Option<AbortHandle>,
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        if let Some(making) = &self.making {
            making.abort();
            self.shared.end(CloseReason::ByApp);
        }
    }
}

/// A subscription the app holds. It lasts until it is unsubscribed, whether
/// or not this is dropped.
#[derive(uniffi::Object)]
pub struct Subscription {
    handle: u64,
    connection: Weak<Shared>,
}

#[uniffi::export]
impl Subscription {
    /// Ends it: its listener is given nothing that was not on its way to it.
    pub fn unsubscribe(&self) {
        if let Some(connection) = self.connection.upgrade() {
            connection.with(|router| router.unsubscribe(self.handle));
        }
    }

    /// How long ago its last snapshot came. `None` before the first, and once
    /// the connection or the subscription has ended.
    pub fn snapshot_came(&self) -> Option<CameAgo> {
        let connection = self.connection.upgrade()?;
        let arrived = connection.with(|router| router.snapshot_arrived(self.handle))??;
        Some(CameAgo {
            first_ms: millis(arrived.first.elapsed()),
            whole_ms: millis(arrived.whole.elapsed()),
        })
    }
}

/// A stream the app holds. It lasts until it is closed, whether or not this
/// is dropped.
#[derive(uniffi::Object)]
pub struct Stream {
    stream: u64,
    connection: Weak<Shared>,
}

#[uniffi::export]
impl Stream {
    /// Sends `bytes`, in order, as fast as the host takes them. False when
    /// the stream has ended and they go nowhere.
    pub fn write(&self, bytes: &[u8]) -> bool {
        self.connection
            .upgrade()
            .and_then(|connection| connection.with(|router| router.write(self.stream, bytes)))
            .unwrap_or(false)
    }

    /// Ends it, once what was written has gone. Its listener is given
    /// nothing that was not on its way to it.
    pub fn close(&self) {
        if let Some(connection) = self.connection.upgrade() {
            connection.with(|router| router.close_stream(self.stream));
        }
    }
}

impl Stream {
    /// Closes it, and answers what resolves once what was written has gone.
    pub(crate) fn closed(&self) -> Option<tokio::sync::oneshot::Receiver<()>> {
        let connection = self.connection.upgrade()?;
        connection.with(|router| router.close_stream(self.stream))?
    }

    pub(crate) fn of(stream: u64, connection: Weak<Shared>) -> Self {
        Self { stream, connection }
    }
}

/// A connection made, and nothing yet reading from it.
struct Open {
    /// The login it goes over, if any, which ends with it.
    ssh: Option<SshSession>,
    way: Option<Way>,
    incoming: Incoming,
    outgoing: Outgoing,
    /// What was asked for in the first message is in it already.
    router: Router,
    connected: Connected,
}

impl Setup {
    fn from_options(
        options: ConnectOptions,
        signer: Arc<dyn SshSigner>,
        only_running: bool,
    ) -> Result<Self, ConnectError> {
        let ConnectOptions {
            reach,
            device_key,
            device_name,
            capabilities,
            pins,
            host_id: _,
            last,
        } = options;
        let at = reach.at().to_owned();
        let pinned_host = parse_pin(pins.floti_host_key.as_deref(), "Floti host key")?;
        let to = match reach {
            Reach::Ssh {
                host,
                port,
                user,
                public_point,
                floti_path,
                route,
            } => To::Ssh(Box::new(Login {
                target: SshTarget {
                    host,
                    port,
                    user,
                    route: route.map(Into::into),
                    route_first: last.by_route,
                    last: last.last_time(),
                },
                key: ssh_public_key(&public_point).map_err(invalid)?,
                signer,
                pinned_server: parse_pin(pins.ssh_host_key.as_deref(), "SSH host key")?,
                pinned_host,
                floti: Floti::first(floti_path).map_err(invalid)?,
                only_running,
            })),
            Reach::Door { door, secret } => To::Door {
                early: pins.takes_early && secret.is_none(),
                door: DoorTarget::new(door, secret)?,
                host: pinned_host
                    .ok_or_else(|| invalid("no key is pinned for the host behind the door"))?,
            },
        };
        Ok(Self {
            at,
            to,
            device: device_key_pair(&Zeroizing::new(device_key))?,
            device_name,
            capabilities,
            last,
        })
    }
}

async fn open_in_time(
    setup: Setup,
    shared: Arc<Shared>,
    steps: Arc<Steps>,
    heard: Arc<Heard>,
) -> Result<Open, ConnectError> {
    let at = setup.at.clone();
    in_time(open(setup, &shared, &steps, &heard), &steps, &heard, at).await
}

/// What `opening` comes to within the time a connection has, unless the host
/// falls silent.
async fn in_time<T>(
    opening: impl Future<Output = Result<T, ConnectError>>,
    steps: &Steps,
    heard: &Heard,
    at: String,
) -> Result<T, ConnectError> {
    unless_silent(opening, heard, CONNECT_SILENCE, Some(CONNECT_DEADLINE))
        .await
        .unwrap_or_else(|| Err(steps.out_of_time(at, "it did not finish connecting in time")))
}

async fn open(
    setup: Setup,
    shared: &Shared,
    steps: &Steps,
    heard: &Arc<Heard>,
) -> Result<Open, ConnectError> {
    let Setup {
        at,
        to,
        device,
        device_name,
        capabilities,
        last,
    } = setup;
    let hello = hello(device_name, capabilities);
    let (proven, welcome, router) = match to {
        To::Ssh(login) => {
            let mut proven = over_ssh(*login, &device, shared, steps, heard).await?;
            let welcome = proven.say_hello(hello, steps, &at).await?;
            (proven, welcome, Router::default())
        }
        To::Door { door, host, early } => {
            let through = Doorway {
                door,
                host,
                device: &device,
                last: &last,
                shared,
                steps,
                heard,
            };
            through.go_in(hello, early).await?
        }
    };
    let Proven {
        host,
        incoming,
        outgoing,
        ssh,
        way,
        relay,
        floti_path,
    } = proven;
    // Only a host that has proven its key is pinned, and so is the server
    // that led to it.
    let server = ssh.as_ref().map(SshSession::server_key);
    let pins = Pins {
        ssh_host_key: server
            .map(russh::keys::PublicKey::to_openssh)
            .transpose()
            .map_err(invalid)?,
        floti_host_key: Some(host.to_hex()),
        takes_early: welcome.capabilities.contains(&Capability::Early),
    };
    let fingerprints = Fingerprints {
        ssh_host_key: server.map(fingerprint),
        floti_host_key: host.fingerprint(),
    };
    let welcome_json = serde_json::to_string(&welcome).map_err(|err| ConnectError::Failed {
        at,
        reason: err.to_string(),
    })?;
    let now = way.as_ref().map(Way::direct).unwrap_or_default();
    let last = LastWay::of(way.is_some(), relay.as_ref(), last.direct).going_to(&now);
    Ok(Open {
        ssh,
        way,
        incoming,
        outgoing,
        router,
        connected: Connected {
            pins,
            fingerprints,
            floti_path,
            way: last,
            welcome_json,
        },
    })
}

/// A host that has proven its key, and how it was come to.
struct Proven {
    host: PublicKey,
    incoming: Incoming,
    outgoing: Outgoing,
    ssh: Option<SshSession>,
    way: Option<Way>,
    relay: Option<LastRelay>,
    floti_path: Option<String>,
}

impl Proven {
    async fn say_hello(
        &mut self,
        hello: Hello,
        steps: &Steps,
        at: &str,
    ) -> Result<Welcome, ConnectError> {
        steps.begin(Step::Welcome);
        say_hello(&mut self.incoming, &mut self.outgoing, hello, at).await
    }
}

/// Logs in on the host's computer, and goes to the host through the floti
/// there.
async fn over_ssh(
    login: Login,
    device: &KeyPair,
    shared: &Shared,
    steps: &Steps,
    heard: &Arc<Heard>,
) -> Result<Proven, ConnectError> {
    let Login {
        target,
        key,
        signer,
        pinned_server,
        pinned_host,
        mut floti,
        only_running,
    } = login;
    let at = target.at();
    let ssh = SshSession::open(&target, pinned_server, key, signer, steps, heard).await?;
    shared.logged_in();
    steps.begin(Step::Floti);
    let (host, incoming, outgoing) = loop {
        let missing = match reach_host(&ssh, &floti, device, pinned_host, only_running, at).await {
            Err(error @ ConnectError::FlotiNotFound { .. }) => error,
            reached => break reached?,
        };
        floti = match floti.when_missing() {
            Some(Next::OnPath) => Floti::OnPath,
            Some(Next::Look) => look_for_floti(&ssh).await?.ok_or(missing)?,
            None => return Err(missing),
        };
    };
    Ok(Proven {
        host: host.key(),
        incoming,
        outgoing,
        way: ssh.way(),
        relay: ssh.relay().cloned(),
        ssh: Some(ssh),
        floti_path: floti.path().map(str::to_owned),
    })
}

/// What going in by the host's own door takes, held to the key `host`.
struct Doorway<'a> {
    door: DoorTarget,
    host: PublicKey,
    device: &'a KeyPair,
    last: &'a LastWay,
    shared: &'a Shared,
    steps: &'a Steps,
    heard: &'a Arc<Heard>,
}

impl Doorway<'_> {
    /// Goes in and is welcomed. With `early`, `hello` and the first asks go in
    /// the first message. Where the host does not take that, the phone comes again
    /// and says one thing after the other.
    async fn go_in(
        &self,
        hello: Hello,
        early: bool,
    ) -> Result<(Proven, Welcome, Router), ConnectError> {
        if early {
            let mut router = Router::default();
            let asks = router.ask_early();
            let hello = hello.clone();
            if let Some(early) = (Early { hello, asks }).write()
                && let Some((proven, welcome)) = self.early(&early).await?
            {
                return Ok((proven, welcome, router));
            }
        }
        let (stream, _) = self.reach(&[]).await?;
        let shaken = self.shake(stream, self.begin(&[])?).await;
        let mut proven = shaken.map_err(|unfinished| self.why(unfinished))?;
        let welcome = proven.say_hello(hello, self.steps, door::AT).await?;
        Ok((proven, welcome, Router::default()))
    }

    /// `None` where the host closed the connection before it answered, for no
    /// reason or because it could not read the message: it may be an older one by
    /// now, or not answer this one. Anything else it has against the phone it would
    /// have however the phone comes.
    async fn early(&self, early: &[u8]) -> Result<Option<(Proven, Welcome)>, ConnectError> {
        let (initiator, first) = self.begin(early)?;
        let (stream, said) = self.reach(&first).await?;
        let begun = if said {
            (initiator, Vec::new())
        } else {
            self.begin(early)?
        };
        let mut proven = match self.shake(stream, begun).await {
            Ok(proven) => proven,
            Err(Unfinished::ClosedByHost | Unfinished::Unread) => return Ok(None),
            Err(unfinished) => return Err(self.why(unfinished)),
        };
        self.steps.begin(Step::Welcome);
        let (incoming, outgoing) = (&mut proven.incoming, &mut proven.outgoing);
        let welcome = say_it_is_here(incoming, outgoing, door::AT).await?;
        Ok(Some((proven, welcome)))
    }

    /// Why the host was not come to.
    fn why(&self, unfinished: Unfinished) -> ConnectError {
        match unfinished {
            Unfinished::Failed(error) => error,
            Unfinished::NotProven | Unfinished::Unread => {
                HostKey::Pinned(self.host).not_proven(None, door::AT)
            }
            Unfinished::ClosedByHost => closed_early(door::AT),
        }
    }

    async fn reach(&self, first: &[u8]) -> Result<(RouteStream, bool), ConnectError> {
        let last = self.last.last_time();
        let reached = self
            .door
            .reach(first, &last, self.steps, self.heard)
            .await?;
        self.shared.logged_in();
        Ok(reached)
    }

    fn begin(&self, early: &[u8]) -> Result<(Initiator, Vec<u8>), ConnectError> {
        begin(self.device, &HostKey::Pinned(self.host), early, door::AT)
    }

    /// The handshake over `stream`, with what of its first message is still to
    /// be said. It is the answer that says whether the phone is let in.
    async fn shake(
        &self,
        stream: RouteStream,
        begun: (Initiator, Vec<u8>),
    ) -> Result<Proven, Unfinished> {
        self.steps.begin(Step::Floti);
        by_door(stream, self.host, begun, self.heard).await
    }
}

/// The handshake with the host with the key `host`, by its own door, which
/// `stream` leads to, as `begun` began it.
async fn by_door(
    stream: RouteStream,
    host: PublicKey,
    (initiator, first): (Initiator, Vec<u8>),
    heard: &Arc<Heard>,
) -> Result<Proven, Unfinished> {
    let (way, relay) = (stream.way(), stream.relay().cloned());
    let (output, input) = halves(stream, Arc::clone(heard));
    let through = (Output::Door(output), Input::Door(input));
    let (incoming, outgoing) = handshake(through, initiator, first, door::AT).await?;
    Ok(Proven {
        host,
        incoming,
        outgoing,
        ssh: None,
        way: Some(way),
        relay,
        floti_path: None,
    })
}

/// The host ended the connection in the middle of the handshake, and says
/// nothing of why. It is one to try again.
fn closed_early(at: &str) -> ConnectError {
    ConnectError::Failed {
        at: at.to_owned(),
        reason: "the host closed the connection before it answered".to_owned(),
    }
}

/// Runs `floti` there, and the handshake with the host through it: held to
/// `pinned`, or to the key it is known by over this login. With
/// `only_running`, a computer with no host running is left as it is.
async fn reach_host(
    ssh: &SshSession,
    floti: &Floti,
    device: &KeyPair,
    pinned: Option<PublicKey>,
    only_running: bool,
    at: &str,
) -> Result<(HostKey, Incoming, Outgoing), ConnectError> {
    if only_running {
        ssh.answer(&floti.line(IS_RUNNING)).await?;
    }
    let host = match pinned {
        Some(key) => HostKey::Pinned(key),
        None => HostKey::Learned(learn_host_key(ssh, floti, at).await?),
    };
    let program = ssh.run(&floti.line(CONNECT)).await?;
    let (initiator, first) = begin(device, &host, &[], at)?;
    match handshake(program, initiator, first, at).await {
        Ok((incoming, outgoing)) => Ok((host, incoming, outgoing)),
        Err(Unfinished::Failed(error)) => Err(error),
        Err(Unfinished::NotProven | Unfinished::Unread) => {
            let now = another_key(ssh, floti, &host, at).await;
            Err(host.not_proven(now, at))
        }
        // A host that cannot say its key now is one to try again.
        Err(Unfinished::ClosedByHost) => Err(match another_key(ssh, floti, &host, at).await {
            Some(now) => host.not_proven(Some(now), at),
            None => closed_early(at),
        }),
    }
}

/// The key the host is known by now, when it says one other than `held`. It is
/// only for the user to see: nothing is pinned or trusted from it.
async fn another_key(
    ssh: &SshSession,
    floti: &Floti,
    held: &HostKey,
    at: &str,
) -> Option<PublicKey> {
    // A host that never answers must not hide that it did not prove its key.
    tokio::time::timeout(ANOTHER_KEY_DEADLINE, learn_host_key(ssh, floti, at))
        .await
        .ok()?
        .ok()
        .filter(|key| *key != held.key())
}

/// The floti the install scripts put on that computer, if one is there.
async fn look_for_floti(ssh: &SshSession) -> Result<Option<Floti>, ConnectError> {
    let Some(system) = ssh.look(SYSTEM_LINE).await? else {
        return Ok(None);
    };
    let Some(line) = probe_line(&system) else {
        return Ok(None);
    };
    let probed = ssh.look(line).await?;
    Ok(probed.as_deref().and_then(Floti::from_probe))
}

/// The key the host is known by over this login, which it has not proven.
async fn learn_host_key(
    ssh: &SshSession,
    floti: &Floti,
    at: &str,
) -> Result<PublicKey, ConnectError> {
    let line = floti.line(HOST_KEY);
    ssh.answer(&line)
        .await?
        .trim()
        .parse()
        .map_err(|_| ConnectError::Failed {
            at: at.to_owned(),
            reason: format!("`{line}` did not answer with a key"),
        })
}

pub(crate) fn invalid(error: impl std::fmt::Display) -> ConnectError {
    ConnectError::InvalidOptions {
        reason: error.to_string(),
    }
}

pub(crate) fn parse_pin<T: std::str::FromStr>(
    pin: Option<&str>,
    what: &str,
) -> Result<Option<T>, ConnectError> {
    pin.map(|text| {
        text.parse()
            .map_err(|_| invalid(format!("the pinned {what} does not parse")))
    })
    .transpose()
}

fn device_key_pair(bytes: &[u8]) -> Result<KeyPair, ConnectError> {
    let bytes = Zeroizing::new(
        <[u8; KEY_LEN]>::try_from(bytes)
            .map_err(|_| invalid(format!("the device key is not {KEY_LEN} bytes")))?,
    );
    KeyPair::from_private(PrivateKey::from_bytes(*bytes)).map_err(invalid)
}

/// Reads until the connection ends, and says how it did.
async fn read(mut incoming: Incoming, shared: Arc<Shared>) {
    let reason = loop {
        let heard = || {
            shared.heard.fetch_add(1, Ordering::Relaxed);
        };
        match incoming.next_arrived(heard).await {
            Ok(Some((message, arrived))) => match shared.with(|router| {
                router.arrives(arrived);
                router.receive(message)
            }) {
                Some(Ok(())) => {}
                Some(Err(reason)) => break CloseReason::Lost { reason },
                // It was closed from here. The host may still be reading.
                None => return incoming.drain().await,
            },
            Ok(None) => break incoming.close_reason(None),
            Err(reason) => break incoming.close_reason(Some(reason)),
        }
    };
    shared.end(reason);
}

/// Asks a host that has gone quiet whether it is still there, and ends a
/// connection it stops answering on.
async fn keep_asking(connection: Weak<Shared>) {
    let mut unanswered = 0;
    loop {
        let heard = |shared: &Shared| shared.heard.load(Ordering::Relaxed);
        let Some(before) = connection.upgrade().map(|shared| heard(&shared)) else {
            return;
        };
        tokio::time::sleep(KEEPALIVE).await;
        let Some(shared) = connection.upgrade() else {
            return;
        };
        if heard(&shared) != before {
            unanswered = 0;
            continue;
        }
        if unanswered == MOST_UNANSWERED {
            let reason = "the host stopped answering".to_owned();
            shared.end(CloseReason::Lost { reason });
            return;
        }
        unanswered += 1;
        // Whatever comes from the host is its answer.
        let asked = shared.with(|router| router.request(HostPing::NAME.to_owned(), Payload::Null));
        if asked.is_none() {
            return;
        }
    }
}

/// Writes until the connection ends. It holds the SSH login, if there is one,
/// which ends with it.
async fn write(ssh: Option<SshSession>, mut outgoing: Outgoing, shared: Arc<Shared>) {
    loop {
        let next = match &mut *shared.lock() {
            Phase::Ready(router) => router.next_message(),
            _ => break,
        };
        let Some(message) = next else {
            // A change since the lock was let go is remembered.
            shared.outgoing.notified().await;
            continue;
        };
        match outgoing.send(&message).await {
            Ok(()) => {}
            // The reading task says how it ended, from what is still to be
            // read, which dropping the login would end.
            Err(SendError::Ended) => {
                while !matches!(*shared.lock(), Phase::Closed) {
                    shared.outgoing.notified().await;
                }
                return;
            }
            Err(SendError::NoFrame(reason)) => match message {
                Message::Request(request) => {
                    let failed = Err(RequestError::BadPayload { reason });
                    shared.with(|router| router.answer(request.id, failed));
                }
                _ => {
                    shared.end(CloseReason::Lost { reason });
                }
            },
        }
    }
    outgoing.finish().await;
    if let Some(ssh) = ssh {
        ssh.close().await;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn bad_payload(reason: String) -> RequestError {
    RequestError::BadPayload { reason }
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;

    /// A connection to a host that says nothing.
    fn silent() -> (Arc<Shared>, Receiver<ConnectionState>) {
        let (shared, told) = Shared::new(Phase::Ready(Box::default()));
        (Arc::new(shared), told)
    }

    #[test]
    fn the_ways_a_computer_was_reached_at_are_kept_newest_first_and_never_shown() {
        let at = |host: u8| SocketAddr::from(([192, 168, 1, host], 52_800));
        let before = LastWay::of(true, None, vec![]).going_to(&[at(1), at(2), at(3)]);
        let now = before.clone().going_to(&[at(4), at(2)]);
        assert_eq!(now.last_time().direct, [at(4), at(2), at(1), at(3)]);
        assert_eq!(now.clone().going_to(&[]), now);
        let more = now.going_to(&[at(5)]);
        assert_eq!(more.last_time().direct, [at(5), at(4), at(2), at(1)]);
        assert!(!format!("{more:?}").contains("192"));
        // What cannot be read is passed over.
        let spoilt = LastWay::of(true, None, vec!["nowhere".to_owned()]);
        assert!(spoilt.last_time().direct.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_host_that_stops_answering_is_given_up_after_three_asks() {
        let (shared, mut told) = silent();
        let start = Instant::now();
        keep_asking(Arc::downgrade(&shared)).await;
        assert_eq!(start.elapsed(), KEEPALIVE * (MOST_UNANSWERED + 1));
        let ended = told.next_if(|_| true);
        assert!(matches!(
            ended,
            Some(ConnectionState::Closed {
                reason: CloseReason::Lost { .. }
            })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn a_host_that_says_anything_is_kept() {
        let (shared, _told) = silent();
        let asking = tokio::spawn(keep_asking(Arc::downgrade(&shared)));
        for _ in 0..20 {
            tokio::time::sleep(KEEPALIVE).await;
            shared.heard.fetch_add(1, Ordering::Relaxed);
        }
        assert!(matches!(*shared.lock(), Phase::Ready(_)));
        asking.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn a_connection_out_of_time_was_unreachable_until_something_answered() {
        for (step, answered) in [
            (Step::Lookup, false),
            (Step::Tcp, false),
            (Step::KeyExchange, true),
            (Step::Welcome, true),
        ] {
            let steps = Steps::default();
            steps.begin(step);
            let (start, heard) = (Instant::now(), Heard::new());
            let never = std::future::pending();
            let ended = in_time::<()>(never, &steps, &heard, "studio".to_owned()).await;
            assert_eq!(start.elapsed(), CONNECT_SILENCE);
            let at = "studio".to_owned();
            let expected = if answered {
                let reason = "it did not finish connecting in time".to_owned();
                ConnectError::Failed { at, reason }
            } else {
                let reason = "nothing answered in time".to_owned();
                ConnectError::Unreachable { at, reason }
            };
            assert_eq!(ended, Err(expected));
        }
    }
}
