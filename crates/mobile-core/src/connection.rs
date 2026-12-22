//! One connection to one host, as the app holds it. Payloads cross into
//! JavaScript as JSON text, so the app uses the TypeScript types
//! `floti-protocol` generates and nothing here is written per channel.
//!
//! The core makes one connection and says how it ended; when to try again is
//! the app's to decide.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channel::to_payload;
use floti_protocol::message::{ErrorReply, Request};
use floti_protocol::noise::{KEY_LEN, KeyPair, PrivateKey, PublicKey};
use floti_protocol::{Message, Payload};
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;
use zeroize::Zeroizing;

use crate::error::{ConnectError, RequestError};
use crate::keys::ssh_public_key;
use crate::session::{HostKey, Incoming, Outgoing, handshake, say_hello};
use crate::ssh::{SshSession, SshSigner, SshTarget};

/// How long connecting may take in all, from reaching the server to the
/// host's welcome.
const CONNECT_DEADLINE: Duration = Duration::from_secs(30);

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
    /// What the last connection pinned; empty at the first.
    pub pins: Pins,
}

/// Connects to a host: the SSH login, the Noise handshake and `hello`.
#[uniffi::export]
pub async fn connect(
    options: ConnectOptions,
    signer: Arc<dyn SshSigner>,
) -> Result<Arc<Connection>, ConnectError> {
    let at = options.host.clone();
    let made = RUNTIME.spawn(async move {
        let at = options.host.clone();
        tokio::time::timeout(CONNECT_DEADLINE, open(options, signer))
            .await
            .unwrap_or_else(|_| {
                Err(ConnectError::Failed {
                    at,
                    reason: "it did not finish connecting in time".to_owned(),
                })
            })
    });
    // Dropped by a caller that gave up, the attempt ends with it.
    let _attempt = AbortOnDrop(made.abort_handle());
    made.await.unwrap_or_else(|err| {
        Err(ConnectError::Failed {
            at,
            reason: err.to_string(),
        })
    })
}

async fn open(
    options: ConnectOptions,
    signer: Arc<dyn SshSigner>,
) -> Result<Arc<Connection>, ConnectError> {
    let ConnectOptions {
        host,
        port,
        user,
        ssh_public_point,
        device_key,
        device_name,
        pins,
    } = options;
    let device = device_key_pair(&Zeroizing::new(device_key))?;
    let ssh_key = ssh_public_key(&ssh_public_point).map_err(invalid)?;
    let pinned_server = parse_pin(pins.ssh_host_key.as_deref(), "SSH host key")?;
    let pinned_host: Option<PublicKey> =
        parse_pin(pins.floti_host_key.as_deref(), "Floti host key")?;

    let target = SshTarget { host, port, user };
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
    let welcome = say_hello(&mut incoming, &mut outgoing, device_name, at).await?;
    Ok(Connection::start(
        ssh,
        incoming,
        outgoing,
        pins,
        welcome.host_version,
    ))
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

type Answer = Result<Payload, RequestError>;

/// The requests waiting for an answer, or `None` once the connection has
/// ended and none will come.
type Waiting = Mutex<Option<HashMap<u64, oneshot::Sender<Answer>>>>;

fn lock(waiting: &Waiting) -> MutexGuard<'_, Option<HashMap<u64, oneshot::Sender<Answer>>>> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A connection to a host that has proven its key. Dropping it ends it.
#[derive(uniffi::Object)]
pub struct Connection {
    pins: Pins,
    host_version: String,
    next_id: AtomicU64,
    waiting: Arc<Waiting>,
    /// Messages for the writing task, which ends the connection when told to
    /// stop.
    outbox: mpsc::UnboundedSender<Outbound>,
    _tasks: [AbortOnDrop; 2],
}

enum Outbound {
    Send(Message),
    /// End the connection, then answer.
    Close(oneshot::Sender<()>),
}

impl Connection {
    /// Reads and writes on tasks of their own, so an answer still arriving
    /// never holds up what is sent.
    fn start(
        ssh: SshSession,
        incoming: Incoming,
        outgoing: Outgoing,
        pins: Pins,
        host_version: String,
    ) -> Arc<Self> {
        let waiting: Arc<Waiting> = Arc::new(Mutex::new(Some(HashMap::new())));
        let (outbox, messages) = mpsc::unbounded_channel();
        let reading = RUNTIME.spawn(read(incoming, Arc::clone(&waiting)));
        let writing = RUNTIME.spawn(write(ssh, outgoing, messages, Arc::clone(&waiting)));
        Arc::new(Self {
            pins,
            host_version,
            next_id: AtomicU64::new(1),
            waiting,
            outbox,
            _tasks: [
                AbortOnDrop(reading.abort_handle()),
                AbortOnDrop(writing.abort_handle()),
            ],
        })
    }
}

#[uniffi::export]
impl Connection {
    /// What to pin for this host.
    pub fn pins(&self) -> Pins {
        self.pins.clone()
    }

    /// The version of the host's own program, such as "2.4.1".
    pub fn host_version(&self) -> String {
        self.host_version.clone()
    }

    /// Calls the request channel `channel` with `payload_json` and answers
    /// its response, both as JSON. A channel that takes nothing takes `null`.
    pub async fn request(
        &self,
        channel: String,
        payload_json: String,
    ) -> Result<String, RequestError> {
        let payload = payload_from_json(&payload_json)?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = oneshot::channel();
        lock(&self.waiting)
            .as_mut()
            .ok_or(RequestError::Closed)?
            .insert(id, answer);
        let request = Message::Request(Request {
            id,
            channel,
            payload,
        });
        self.outbox
            .send(Outbound::Send(request))
            .map_err(|_| RequestError::Closed)?;
        let payload = answered.await.map_err(|_| RequestError::Closed)??;
        serde_json::to_string(&payload).map_err(bad_payload)
    }

    /// Ends the connection. A request still waiting fails as closed.
    pub async fn close(&self) {
        let (closed, done) = oneshot::channel();
        if self.outbox.send(Outbound::Close(closed)).is_ok() {
            // An error is the writing task having ended by itself.
            let _ = done.await;
        }
    }
}

/// Reads until the connection ends, answering requests as their answers come.
async fn read(mut incoming: Incoming, waiting: Arc<Waiting>) {
    let _ended = FailWaiting(Arc::clone(&waiting));
    while let Ok(Some(message)) = incoming.next().await {
        let (id, answer) = match message {
            Message::Response(response) => (response.id, Ok(response.payload)),
            Message::Error(error) => (error.id, Err(refused(error))),
            _ => continue,
        };
        let asked = lock(&waiting).as_mut().and_then(|all| all.remove(&id));
        if let Some(asked) = asked {
            // An error is a caller that stopped waiting.
            let _ = asked.send(answer);
        }
    }
}

/// Writes until told to close or the connection ends. It holds the SSH login,
/// which ends with it.
async fn write(
    ssh: SshSession,
    mut outgoing: Outgoing,
    mut messages: mpsc::UnboundedReceiver<Outbound>,
    waiting: Arc<Waiting>,
) {
    let _ended = FailWaiting(waiting);
    while let Some(next) = messages.recv().await {
        match next {
            Outbound::Send(message) => {
                if outgoing.send(&message).await.is_err() {
                    return;
                }
            }
            Outbound::Close(closed) => {
                outgoing.finish().await;
                ssh.close().await;
                // An error is a caller that stopped waiting.
                let _ = closed.send(());
                return;
            }
        }
    }
}

/// Fails every waiting request, and every later one, when dropped: either
/// task ending is the end of the connection.
struct FailWaiting(Arc<Waiting>);

impl Drop for FailWaiting {
    fn drop(&mut self) {
        lock(&self.0).take();
    }
}

struct AbortOnDrop(AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn payload_from_json(json: &str) -> Result<Payload, RequestError> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(bad_payload)?;
    to_payload(&value).map_err(bad_payload)
}

fn bad_payload(error: impl std::fmt::Display) -> RequestError {
    RequestError::BadPayload {
        reason: error.to_string(),
    }
}

fn refused(error: ErrorReply) -> RequestError {
    // The code as the protocol spells it, which the generated types name.
    let code = match serde_json::to_value(error.code) {
        Ok(serde_json::Value::String(code)) => code,
        _ => "other".to_owned(),
    };
    RequestError::Refused {
        code,
        reason: error.message,
    }
}
