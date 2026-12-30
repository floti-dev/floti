//! How the host is reached from anywhere, while its `reachAnywhere` setting is
//! on: an iroh endpoint of its own, joined to a relay, that passes a phone on
//! to this computer's SSH server or to the host itself, and to nothing else.
//! Which of the two a phone comes for is the protocol its connection names.
//!
//! - Whoever comes for SSH ([`RouteWire`]) must open with the address's secret
//!   ([`gate`]). They are then passed on to `127.0.0.1` at the host's own
//!   `reachSshPort`. Nothing they send can name a port, or anything else to
//!   connect to. SSH lets them in or does not, as on any other route.
//! - Whoever comes for the host ([`HostWire`]) must prove a key the host lets
//!   in ([`Door`]): one of a phone added by a code, or one that has such a
//!   code with it. The host answers nobody else's handshake.
//! - Until they have done that nothing they send is read past it, nothing is
//!   connected to for them, and they are cut off after [`PROOF_WAIT`].
//!   [`UNPROVEN_MAX`] may be at it at once, and one more takes the place of the
//!   oldest ([`unproven`]).
//! - The key and the secret are in an owner-only file ([`kept`]), sent to
//!   clients over the protocol and to nobody else, and never logged. They stay
//!   through a restart and with the setting off. New address replaces the
//!   secret, which is SSH's alone: the phones added by a code know the host by
//!   its key, and stay connected.
//! - With the setting off there is no endpoint: no socket, no relay, no name
//!   looked up.
//!
//! A computer that slept or changed networks joins its relay again by itself,
//! which is iroh's work, and an endpoint that could not be opened is tried
//! again ([`RETRY`]). A phone that is gone without saying so is let go, with
//! its connection to the SSH server, once it has been silent for iroh's 30
//! seconds.

mod door;
mod gate;
mod kept;
#[cfg(test)]
mod tests;
mod unproven;

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::pin::pin;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channels::route::{HostWire, RouteState, RouteWire};
use floti_protocol::channels::workspace::{DEFAULT_REACH_SSH_PORT, HostSettings};
use floti_route::{Connection, Host, Incoming, IncomingZeroRttConnection, RecvStream, SendStream};
use tokio::net::TcpStream;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout, timeout_at};

pub use door::{Arrival, Door, Entrance, Serving};
use gate::Caller;
use kept::Kept;
use unproven::{Place, Unproven};

use crate::{Error, Result};

/// The file in the data folder that holds the key and the secret.
pub const ROUTE_KEY_FILE: &str = "route.key";

/// How long somebody has, from their first packet, to have sent the secret.
pub const PROOF_WAIT: Duration = Duration::from_secs(10);
/// How many may be at that at once.
pub const UNPROVEN_MAX: usize = 16;
/// How many connections are carried at once.
pub const CARRIED_MAX: usize = 64;
/// How long this computer's SSH server has to take a connection.
const SSH_WAIT: Duration = Duration::from_secs(5);
/// How long what came by an address is carried once that is no longer the
/// host's, or the setting went off: enough for the phone that asked for it to
/// be told.
pub const LEAVE_WAIT: Duration = Duration::from_secs(3);
/// How long before an endpoint that could not be opened is tried again.
const RETRY: Duration = Duration::from_secs(15);
/// How long a host that stops waits for its phones to be told.
const CLOSE_WAIT: Duration = Duration::from_secs(2);

/// What is said when there is no address because none is wanted.
const NOT_ON: &str = "This computer is not set to be reached from anywhere.";

/// Closes a connection with nothing said of why: a phone may try again.
const NO_REASON: u32 = 0;

/// What SSH, or the host's own protocol, is carried on.
type Stream = tokio::io::Join<RecvStream, SendStream>;

/// Tells clients the state, whole.
type Tell = Box<dyn Fn(&RouteState) + Send + Sync>;

/// What the host is to be reached by now.
#[derive(Clone, PartialEq, Eq)]
enum Want {
    Nothing,
    Address(Address),
    /// The host is stopping.
    Stop,
}

#[derive(Clone, PartialEq, Eq)]
struct Address {
    kept: Kept,
    relays: Vec<String>,
}

impl Address {
    /// Whether the endpoint for this address is the one for `other` too: they
    /// differ in the secret at most.
    fn same_endpoint(&self, other: &Self) -> bool {
        self.kept.key == other.kept.key && self.relays == other.relays
    }
}

/// The host's way in from anywhere. A clone is the same one.
#[derive(Clone)]
pub struct Route {
    shared: Arc<Shared>,
}

struct Shared {
    file: PathBuf,
    now: Mutex<Now>,
    want: watch::Sender<Want>,
    ssh_port: AtomicU16,
    tell: Tell,
    /// Who lets a phone in that comes for the host itself.
    door: Mutex<Option<Arc<dyn Door>>>,
    serving: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Default)]
struct Now {
    on: bool,
    /// The relays of an address, as the settings have them.
    relays: Vec<String>,
    kept: Option<Kept>,
    state: RouteState,
}

impl Route {
    /// Keeps its key in `file` and tells each change of its state with `tell`.
    /// Nothing is read, made or opened before [`follow`](Self::follow) is told
    /// that it is on.
    pub fn new(file: PathBuf, tell: Tell) -> Self {
        Self {
            shared: Arc::new(Shared {
                file,
                now: Mutex::default(),
                want: watch::Sender::new(Want::Nothing),
                ssh_port: AtomicU16::new(DEFAULT_REACH_SSH_PORT),
                tell,
                door: Mutex::default(),
                serving: Mutex::new(None),
            }),
        }
    }

    /// Hands those who come for the host itself to `door` from now on. Until
    /// then they are turned away, to try again.
    pub fn open_door(&self, door: Arc<dyn Door>) {
        *lock(&self.shared.door) = Some(door);
    }

    /// Turns those who come for the host itself away from now on. Those who
    /// came before stay.
    pub fn close_door(&self) {
        *lock(&self.shared.door) = None;
    }

    /// Does as `settings` say from now on. Call it from inside a Tokio
    /// runtime.
    pub fn follow(&self, settings: &HostSettings) {
        let shared = &self.shared;
        shared
            .ssh_port
            .store(settings.reach_ssh_port, Ordering::SeqCst);
        let mut now = lock(&shared.now);
        now.on = settings.reach_anywhere;
        now.relays = if settings.reach_relay.is_empty() {
            floti_route::public_relays()
        } else {
            vec![settings.reach_relay.clone()]
        };
        let mut problem = None;
        if now.on && now.kept.is_none() {
            match Kept::load_or_make(&shared.file) {
                Ok(kept) => now.kept = Some(kept),
                Err(err) => {
                    log_line!("floti host: it cannot be reached from anywhere: {err}");
                    problem = Some(err.to_string());
                }
            }
        }
        self.settle(&mut now, problem);
    }

    /// What a phone reaches the host's door by: the public key the endpoint
    /// proves, and the relays it may be joined to, with none for the public
    /// ones.
    ///
    /// # Errors
    ///
    /// A sentence when it cannot be reached from anywhere.
    pub fn way_to_door(&self) -> std::result::Result<([u8; 32], Vec<String>), String> {
        let now = lock(&self.shared.now);
        match &now.kept {
            Some(kept) if now.on => {
                let public = now.relays == floti_route::public_relays();
                let relays = if public {
                    Vec::new()
                } else {
                    now.relays.clone()
                };
                Ok((Host::public_key(&kept.key), relays))
            }
            _ => Err((now.state.problem.clone()).unwrap_or_else(|| NOT_ON.to_owned())),
        }
    }

    /// Replaces the address's secret, and answers the state with the new
    /// address. Its key stays, unless the file it was in cannot be read.
    pub fn new_address(&self) -> Result<RouteState> {
        let mut now = lock(&self.shared.now);
        if !now.on {
            return Err(Error::Refused(NOT_ON.to_owned()));
        }
        let file = &self.shared.file;
        now.kept = Some(match &now.kept {
            Some(kept) => kept.with_new_secret(file)?,
            None => Kept::replace(file)?,
        });
        self.settle(&mut now, None);
        Ok(now.state.clone())
    }

    /// Wants what `now` says, and tells it.
    fn settle(&self, now: &mut Now, problem: Option<String>) {
        let shared = &self.shared;
        let address = now.kept.clone().filter(|_| now.on).map(|kept| Address {
            kept,
            relays: now.relays.clone(),
        });
        // An endpoint that stays is as joined as it was.
        let stays = address.as_ref().is_some_and(|address| {
            matches!(&*shared.want.borrow(), Want::Address(was) if was.same_endpoint(address))
        });
        let state = RouteState {
            address: address.as_ref().map(|address| {
                Host::address(
                    &address.kept.key,
                    &address.kept.secret,
                    address.relays.clone(),
                )
            }),
            joined: stays && now.state.joined,
            problem,
        };
        let want = address.map_or(Want::Nothing, Want::Address);
        if matches!(want, Want::Address(_)) {
            // The first time only: a host never reached this way has no task
            // for it either.
            lock(&shared.serving)
                .get_or_insert_with(|| tokio::spawn(serve(self.clone(), shared.want.subscribe())));
        }
        let moved = shared.want.send_if_modified(|wanted| {
            let moved = *wanted != want && *wanted != Want::Stop;
            if moved {
                *wanted = want;
            }
            moved
        });
        // The same address again says nothing about whether it is joined.
        if moved || state.problem != now.state.problem {
            self.tell(now, state);
        }
    }

    fn tell(&self, now: &mut Now, state: RouteState) {
        if now.state != state {
            now.state = state;
            // Under the lock, so clients hear the changes in order.
            (self.shared.tell)(&now.state);
        }
    }

    /// Says how the endpoint for `address` is doing, unless another is wanted
    /// by now.
    fn told(&self, address: &Address, joined: bool, problem: Option<String>) {
        let mut now = lock(&self.shared.now);
        let wanted = self.shared.want.borrow().clone();
        if !matches!(wanted, Want::Address(wanted) if wanted.same_endpoint(address)) {
            return;
        }
        let state = RouteState {
            joined,
            problem,
            ..now.state.clone()
        };
        self.tell(&mut now, state);
    }

    /// Closes it, telling the phones that came by it. The host is stopping.
    pub async fn stop(&self) {
        self.shared.want.send_replace(Want::Stop);
        let serving = lock(&self.shared.serving).take();
        if let Some(serving) = serving {
            let _ = timeout(CLOSE_WAIT, serving).await;
        }
    }
}

/// An address's secret for as long as it is the host's, and those who came by
/// it: they are told to end by `ended`.
struct Term {
    kept: Kept,
    ended: watch::Sender<bool>,
}

impl Term {
    fn new(kept: Kept) -> Arc<Self> {
        Arc::new(Self {
            kept,
            ended: watch::Sender::new(false),
        })
    }

    /// Ends those who came by it, and waits until each has.
    async fn end(&self) {
        self.ended.send_replace(true);
        let _ = timeout(CLOSE_WAIT, self.ended.closed()).await;
    }
}

/// An endpoint that is open, and what those who come to it meet.
struct Opened {
    host: Host,
    /// The secret now.
    term: Mutex<Arc<Term>>,
    /// Tells the phones that came for the host itself to end.
    closing: watch::Sender<bool>,
}

impl Opened {
    /// The secret is `kept`'s from now on. Whoever came by the one before is
    /// carried until the phone that asked for this has been told.
    fn renew(&self, kept: Kept) {
        let before = std::mem::replace(&mut *lock(&self.term), Term::new(kept));
        tokio::spawn(async move {
            sleep(LEAVE_WAIT).await;
            before.end().await;
        });
    }

    /// Ends all it still carries, once whoever has to be told has been.
    async fn leave(self: Arc<Self>) {
        sleep(LEAVE_WAIT).await;
        self.closing.send_replace(true);
        // Each carried connection says why it ends before its endpoint goes.
        let term = Arc::clone(&lock(&self.term));
        let doors = timeout(CLOSE_WAIT, self.closing.closed());
        let _ = tokio::join!(term.end(), doors);
        self.host.close().await;
    }
}

/// Opens an endpoint for each address wanted, one after another, until the
/// host stops.
async fn serve(route: Route, mut wanted: watch::Receiver<Want>) {
    // The key an endpoint being left has, and when it is gone.
    let mut leaving: Option<(Kept, JoinHandle<()>)> = None;
    loop {
        let want = wanted.borrow_and_update().clone();
        let address = match want {
            Want::Stop => return,
            Want::Nothing => {
                if wanted.changed().await.is_err() {
                    return;
                }
                continue;
            }
            Want::Address(address) => address,
        };
        // A relay takes one endpoint for a key: the one before goes first.
        if let Some((kept, gone)) = leaving.take()
            && kept.key == address.kept.key
        {
            let _ = gone.await;
        }
        let host = tokio::select! {
            host = open(&route, &address) => host,
            _ = wanted.changed() => continue,
        };
        let opened = Arc::new(Opened {
            host,
            term: Mutex::new(Term::new(address.kept.clone())),
            closing: watch::Sender::new(false),
        });
        let joined = |joined| route.told(&address, joined, None);
        let closed = tokio::select! {
            () = accept(&route, &opened) => true,
            () = opened.host.follow_joined(joined) => false,
            () = another(&mut wanted, &address, &opened) => false,
        };
        if closed {
            log_line!("floti host: the way to it from anywhere closed; it is opened again.");
            route.told(&address, false, None);
            sleep(RETRY).await;
            continue;
        }
        if *wanted.borrow() == Want::Stop {
            opened.host.close().await;
            return;
        }
        opened.host.stop_accepting();
        leaving = Some((address.kept, tokio::spawn(opened.leave())));
    }
}

/// Returns once something else is `wanted` than the endpoint for `address`,
/// which is `opened`. A new secret alone changes that one.
async fn another(wanted: &mut watch::Receiver<Want>, address: &Address, opened: &Opened) {
    while wanted.changed().await.is_ok() {
        match &*wanted.borrow_and_update() {
            Want::Address(next) if next.same_endpoint(address) => opened.renew(next.kept.clone()),
            _ => return,
        }
    }
}

/// The endpoint for `address`, tried until it opens.
async fn open(route: &Route, address: &Address) -> Host {
    let mut said = None;
    loop {
        match floti_route::bind_host(&address.kept.key, &address.relays).await {
            Ok(host) => return host,
            Err(why) => {
                if said.as_ref() != Some(&why) {
                    log_line!("floti host: it cannot be reached from anywhere now: {why}");
                }
                let problem = format!("This computer cannot be reached from anywhere now: {why}");
                route.told(address, false, Some(problem));
                said = Some(why);
            }
        }
        sleep(RETRY).await;
    }
}

/// Serves everybody who connects to `opened`, for as long as it is open.
async fn accept(route: &Route, opened: &Opened) {
    let unproven = Arc::new(Unproven::default());
    let carried = Arc::new(Semaphore::new(CARRIED_MAX));
    while let Some(incoming) = opened.host.accept().await {
        let place = unproven.enter();
        let carried = Arc::clone(&carried);
        let ways = Ways {
            term: Arc::clone(&lock(&opened.term)),
            port: route.shared.ssh_port.load(Ordering::SeqCst),
            door: lock(&route.shared.door).clone(),
            closing: opened.closing.subscribe(),
        };
        tokio::spawn(serve_one(incoming, place, carried, ways));
    }
}

/// Where a caller may be passed on to.
struct Ways {
    term: Arc<Term>,
    port: u16,
    door: Option<Arc<dyn Door>>,
    closing: watch::Receiver<bool>,
}

/// Somebody who has connected, by what they came for.
enum Arrived {
    /// The handshake of QUIC may not be through yet, and what they say may be a
    /// copy of what somebody else said.
    ForHost(IncomingZeroRttConnection),
    ForSsh(Connection),
}

/// Serves whoever `incoming` is from until they, or the host, end it.
async fn serve_one(incoming: Incoming, mut place: Place, carried: Arc<Semaphore>, ways: Ways) {
    let deadline = Instant::now() + PROOF_WAIT;
    let arrives = async {
        let mut arriving = incoming.accept().ok()?;
        if arriving.alpn().await.ok()? != HostWire::PROTOCOL {
            return Some(Arrived::ForSsh(arriving.await.ok()?));
        }
        // Not waited for: what comes along with its first packet is read now.
        Some(Arrived::ForHost(arriving.into_0rtt()))
    };
    let arrived = tokio::select! {
        arrived = timeout_at(deadline, arrives) => arrived,
        () = place.given_up() => return,
    };
    match arrived {
        Ok(Some(Arrived::ForHost(connection))) => {
            let Some(door) = ways.door else {
                return connection.close(NO_REASON.into(), b"");
            };
            let closing = ways.closing;
            let served = door::serve(&connection, place, &*door, carried, closing, deadline);
            connection.close(served.await.into(), b"");
        }
        Ok(Some(Arrived::ForSsh(connection))) => {
            let Ways { term, port, .. } = ways;
            let served = serve_ssh(&connection, place, &term, port, &carried, deadline);
            connection.close(served.await.into(), b"");
        }
        Ok(None) | Err(_) => {}
    }
}

/// Passes whoever `connection` is from on to the SSH server at `port`, once
/// they have proven themselves by `deadline`, until it or the end of `term`
/// ends it. Answers what to close it with.
async fn serve_ssh(
    connection: &Connection,
    mut place: Place,
    term: &Term,
    port: u16,
    carried: &Arc<Semaphore>,
    deadline: Instant,
) -> u32 {
    let mut ended = term.ended.subscribe();
    let mut serving = pin!(async {
        let proven = tokio::select! {
            proven = prove(connection, &term.kept, deadline) => proven,
            () = place.given_up() => return NO_REASON,
        };
        drop(place);
        match proven {
            Some(stream) => {
                floti_route::trust(connection);
                carry(connection, stream, port, carried).await
            }
            None => RouteWire::REFUSED,
        }
    });
    tokio::select! {
        code = &mut serving => code,
        _ = ended.wait_for(|ended| *ended) => turn_away(connection, RouteWire::ENDED),
    }
}

/// Closes `connection` for the reason `code` says, and answers it. Call it
/// while its stream is still held: the stream's end would else reach the phone
/// before the reason.
fn turn_away(connection: &Connection, code: u32) -> u32 {
    connection.close(code.into(), b"");
    code
}

/// The stream that `connection` opens with the secret, by `deadline`. It is
/// closed when that is not what it opens with.
async fn prove(connection: &Connection, kept: &Kept, deadline: Instant) -> Option<Stream> {
    let opened = timeout_at(deadline, connection.accept_bi()).await;
    let (send, mut recv) = opened.ok()?.ok()?;
    if !gate::proves(&mut recv, &kept.secret, deadline).await {
        turn_away(connection, RouteWire::REFUSED);
        return None;
    }
    Some(tokio::io::join(recv, send))
}

/// Carries `stream` to the SSH server at `port` until it ends, and answers
/// what to close `connection`, which it is on, with.
async fn carry(
    connection: &Connection,
    mut stream: Stream,
    port: u16,
    carried: &Arc<Semaphore>,
) -> u32 {
    let Ok(_carried) = Arc::clone(carried).try_acquire_owned() else {
        return turn_away(connection, RouteWire::NO_SSH);
    };
    let ssh = async {
        let ssh = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        ssh.set_nodelay(true)?;
        Ok(ssh)
    };
    if !gate::pass(&mut stream, ssh).await {
        return turn_away(connection, RouteWire::NO_SSH);
    }
    // Closing drops what the phone has not yet taken.
    let (_recv, mut send) = stream.into_inner();
    let _ = send.finish();
    let _ = timeout(CLOSE_WAIT, send.stopped()).await;
    NO_REASON
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
