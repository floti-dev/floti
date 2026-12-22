//! One connection to one host, as the app holds it. Payloads cross into
//! JavaScript as JSON text, so the app uses the TypeScript types
//! `floti-protocol` generates and nothing here is written per channel.
//!
//! The core makes one connection and says how it ended; when to try again is
//! the app's to decide, with another [`Connection`].

use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::channel::{RequestChannel, to_payload};
use floti_protocol::channels::host::HostPing;
use floti_protocol::message::Welcome;
use floti_protocol::noise::{KEY_LEN, KeyPair, PrivateKey, PublicKey};
use floti_protocol::{Message, Payload};
use tokio::runtime::Runtime;
use tokio::sync::Notify;
use tokio::task::{AbortHandle, JoinHandle};
use zeroize::Zeroizing;

use crate::error::{ConnectError, RequestError};
use crate::keys::ssh_public_key;
use crate::listeners::{
    CloseReason, ConnectionListener, ConnectionState, StreamListener, SubscriptionListener,
    serve_states, serve_stream, serve_subscription,
};
use crate::mailbox::{Sender, mailbox};
use crate::router::Router;
use crate::session::{HostKey, Incoming, Outgoing, SendError, handshake, say_hello};
use crate::ssh::{SshSession, SshSigner, SshTarget};

/// How long connecting may take in all, from reaching the server to the
/// host's welcome.
const CONNECT_DEADLINE: Duration = Duration::from_secs(30);

/// How long a closed connection may take to say goodbye. One whose network
/// has gone cannot.
const GOODBYE: Duration = Duration::from_secs(2);

/// The line that relays the protocol to the host on that computer.
const CONNECT_LINE: &str = "floti connect";

/// The line that prints the public key of the host on that computer.
const HOST_KEY_LINE: &str = "floti connect --host-key";

/// The process's one runtime. JavaScript polls the exported futures on
/// threads of its own, so what needs tokio runs here and is awaited there.
static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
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
    /// The SSH server's public key, as OpenSSH writes one.
    pub ssh_host_key: Option<String>,
    /// The Floti host's public key, as 64 hex digits.
    pub floti_host_key: Option<String>,
}

/// Which host to connect to, and as whom.
#[derive(Clone, uniffi::Record)]
pub struct ConnectOptions {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// The phone's SSH key: its public point, uncompressed.
    pub ssh_public_point: Vec<u8>,
    /// The phone's Noise device key, from the OS's secure storage.
    pub device_key: Vec<u8>,
    /// What the host's list of attached devices calls the phone.
    pub device_name: Option<String>,
    /// What the app draws, by the protocol's names, such as "terminal". The
    /// host serves only the channels these cover.
    pub capabilities: Vec<String>,
    /// What the last connection pinned; empty at the first.
    pub pins: Pins,
}

/// A connection that was made.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Connected {
    /// What to pin for this host.
    pub pins: Pins,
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
}

impl Shared {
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
            self.states.put(state);
        }
        follows
    }

    /// Ends the connection for `reason`, unless it has ended.
    fn end(&self, reason: CloseReason) {
        let mut phase = self.lock();
        let ended = std::mem::replace(&mut *phase, Phase::Closed);
        if matches!(ended, Phase::Closed) {
            return;
        }
        self.states.put(ConnectionState::Closed { reason });
        drop(phase);
        if let Phase::Ready(router) = ended {
            router.end();
        }
        self.outgoing.notify_one();
    }
}

/// What connecting takes, checked and ready to use.
struct Setup {
    target: SshTarget,
    ssh_key: russh::keys::PublicKey,
    signer: Arc<dyn SshSigner>,
    device: KeyPair,
    device_name: Option<String>,
    capabilities: Vec<String>,
    pinned_server: Option<russh::keys::PublicKey>,
    pinned_host: Option<PublicKey>,
}

/// The tasks a connection runs, which end with it.
#[derive(Default)]
struct Tasks {
    connecting: Option<AbortHandle>,
    reading: Option<AbortHandle>,
    writing: Option<JoinHandle<()>>,
}

/// One connection to a host. Dropping it ends it.
#[derive(uniffi::Object)]
pub struct Connection {
    at: String,
    /// Taken by the first [`connect`](Self::connect).
    setup: Mutex<Option<Result<Setup, ConnectError>>>,
    shared: Arc<Shared>,
    tasks: Mutex<Tasks>,
}

#[uniffi::export]
impl Connection {
    /// A connection to make with [`connect`](Self::connect). `listener` is
    /// told each state it comes to, its end last.
    #[uniffi::constructor]
    pub fn new(
        options: ConnectOptions,
        signer: Arc<dyn SshSigner>,
        listener: Arc<dyn ConnectionListener>,
    ) -> Arc<Self> {
        let (states, waiting) = mailbox();
        RUNTIME.spawn(serve_states(waiting, listener));
        Arc::new(Self {
            at: options.host.clone(),
            setup: Mutex::new(Some(Setup::from_options(options, signer))),
            shared: Arc::new(Shared {
                phase: Mutex::new(Phase::New),
                outgoing: Notify::new(),
                states,
            }),
            tasks: Mutex::default(),
        })
    }

    /// Connects: the SSH login, the Noise handshake and `hello`. It is made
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
                    let making = RUNTIME.spawn(open_in_time(setup));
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
        match made {
            Ok(open) => self.begin(open),
            Err(error) => {
                self.shared.end(CloseReason::NotConnected {
                    error: error.clone(),
                });
                Err(error)
            }
        }
    }

    /// Calls the request channel `channel` with `payload_json` and answers
    /// its response, both as JSON. A channel that takes nothing takes `null`.
    pub async fn request(
        &self,
        channel: String,
        payload_json: String,
    ) -> Result<String, RequestError> {
        let payload = from_json(&payload_json)?;
        let answered = self
            .shared
            .with(|router| router.request(channel, payload))
            .ok_or(RequestError::Closed)?;
        let answer = answered.await.map_err(|_| RequestError::Closed)??;
        serde_json::to_string(&answer).map_err(bad_payload)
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
        let key = key_json.as_deref().map(from_json).transpose()?;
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
        let params = from_json(&params_json)?;
        let (stream, incoming) = self
            .shared
            .with(|router| router.open_stream(channel, params))
            .ok_or(RequestError::Closed)??;
        let connection = Arc::downgrade(&self.shared);
        RUNTIME.spawn(serve_stream(stream, incoming, listener, connection.clone()));
        Ok(Arc::new(Stream { stream, connection }))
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
        } = std::mem::take(&mut *lock(&self.tasks));
        if let Some(connecting) = connecting {
            connecting.abort();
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
    /// Reads and writes on tasks of their own, so an answer still arriving
    /// never holds up what is sent.
    fn begin(&self, open: Open) -> Result<Connected, ConnectError> {
        let mut tasks = lock(&self.tasks);
        tasks.connecting = None;
        let ready = Phase::Ready(Box::default());
        if !self.shared.move_on(ready, ConnectionState::Ready) {
            return Err(self.closed());
        }
        let Open {
            ssh,
            incoming,
            outgoing,
            connected,
        } = open;
        let shared = &self.shared;
        let reading = RUNTIME.spawn(read(incoming, Arc::clone(shared)));
        tasks.reading = Some(reading.abort_handle());
        tasks.writing = Some(RUNTIME.spawn(write(ssh, outgoing, Arc::clone(shared))));
        Ok(connected)
    }

    fn closed(&self) -> ConnectError {
        ConnectError::Closed {
            at: self.at.clone(),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let tasks = std::mem::take(&mut *lock(&self.tasks));
        let writing = tasks.writing.as_ref().map(JoinHandle::abort_handle);
        for task in [tasks.connecting, tasks.reading, writing]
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

/// A connection made, and nothing yet reading from it.
struct Open {
    ssh: SshSession,
    incoming: Incoming,
    outgoing: Outgoing,
    connected: Connected,
}

impl Setup {
    fn from_options(
        options: ConnectOptions,
        signer: Arc<dyn SshSigner>,
    ) -> Result<Self, ConnectError> {
        let ConnectOptions {
            host,
            port,
            user,
            ssh_public_point,
            device_key,
            device_name,
            capabilities,
            pins,
        } = options;
        Ok(Self {
            device: device_key_pair(&Zeroizing::new(device_key))?,
            target: SshTarget { host, port, user },
            ssh_key: ssh_public_key(&ssh_public_point).map_err(invalid)?,
            signer,
            device_name,
            capabilities,
            pinned_server: parse_pin(pins.ssh_host_key.as_deref(), "SSH host key")?,
            pinned_host: parse_pin(pins.floti_host_key.as_deref(), "Floti host key")?,
        })
    }
}

async fn open_in_time(setup: Setup) -> Result<Open, ConnectError> {
    let at = setup.target.at().to_owned();
    tokio::time::timeout(CONNECT_DEADLINE, open(setup))
        .await
        .unwrap_or_else(|_| {
            Err(ConnectError::Failed {
                at,
                reason: "it did not finish connecting in time".to_owned(),
            })
        })
}

async fn open(setup: Setup) -> Result<Open, ConnectError> {
    let Setup {
        target,
        ssh_key,
        signer,
        device,
        device_name,
        capabilities,
        pinned_server,
        pinned_host,
    } = setup;
    let at = target.at();
    let ssh = SshSession::open(&target, pinned_server, ssh_key, signer).await?;
    let host = match pinned_host {
        Some(key) => HostKey::Pinned(key),
        None => HostKey::Learned(learn_host_key(&ssh, at).await?),
    };
    let program = ssh.run(CONNECT_LINE).await?;
    let (mut incoming, mut outgoing) = handshake(program, &device, &host, at).await?;
    // Only a host that has proven its key is pinned, and so is the server
    // that led to it.
    let pins = Pins {
        ssh_host_key: Some(ssh.server_key().to_openssh().map_err(invalid)?),
        floti_host_key: Some(host.key().to_hex()),
    };
    let welcome: Welcome =
        say_hello(&mut incoming, &mut outgoing, device_name, capabilities, at).await?;
    let welcome_json = serde_json::to_string(&welcome).map_err(|err| ConnectError::Failed {
        at: at.to_owned(),
        reason: err.to_string(),
    })?;
    Ok(Open {
        ssh,
        incoming,
        outgoing,
        connected: Connected { pins, welcome_json },
    })
}

async fn learn_host_key(ssh: &SshSession, at: &str) -> Result<PublicKey, ConnectError> {
    ssh.answer(HOST_KEY_LINE)
        .await?
        .trim()
        .parse()
        .map_err(|_| ConnectError::Failed {
            at: at.to_owned(),
            reason: format!("`{HOST_KEY_LINE}` did not answer with a key"),
        })
}

fn invalid(error: impl std::fmt::Display) -> ConnectError {
    ConnectError::InvalidOptions {
        reason: error.to_string(),
    }
}

fn parse_pin<T: std::str::FromStr>(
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
        match incoming.next().await {
            Ok(Some(message)) => match shared.with(|router| router.receive(message)) {
                Some(Ok(())) => {}
                Some(Err(reason)) => break CloseReason::Lost { reason },
                None => return,
            },
            Ok(None) if incoming.closed_by_host() => break CloseReason::HostClosed,
            Ok(None) => {
                break CloseReason::Lost {
                    reason: "the SSH connection ended".to_owned(),
                };
            }
            Err(reason) => break CloseReason::Lost { reason },
        }
    };
    shared.end(reason);
}

/// Writes until the connection ends. It holds the SSH login, which ends with
/// it.
async fn write(ssh: SshSession, mut outgoing: Outgoing, shared: Arc<Shared>) {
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
            // The reading task says how it ended.
            Err(SendError::Ended) => return,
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
    ssh.close().await;
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn from_json(json: &str) -> Result<Payload, RequestError> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(bad_payload)?;
    to_payload(&value).map_err(bad_payload)
}

fn bad_payload(error: impl std::fmt::Display) -> RequestError {
    RequestError::BadPayload {
        reason: error.to_string(),
    }
}
