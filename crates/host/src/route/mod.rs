//! How the host is reached from anywhere, while its `reachAnywhere` setting is
//! on: an iroh endpoint of its own, joined to a relay, that passes a phone on
//! to this computer's SSH server and to nothing else.
//!
//! - Whoever connects must open with the address's secret ([`gate`]). Until
//!   then nothing they send is read past it, no connection is made for them,
//!   and they are cut off after [`PROOF_WAIT`]. [`UNPROVEN_MAX`] may be at it
//!   at once, and one more takes the place of the oldest ([`unproven`]).
//! - They are then passed on to `127.0.0.1` at the host's own `reachSshPort`.
//!   Nothing they send can name a port, or anything else to connect to.
//! - SSH lets them in or does not, as on any other route. The host keeps no
//!   list of them and approves nobody.
//! - The key and the secret are in an owner-only file ([`kept`]), sent to
//!   clients over the protocol and to nobody else, and never logged. They stay
//!   through a restart and with the setting off; New address replaces both.
//! - With the setting off there is no endpoint: no socket, no relay, no name
//!   looked up.
//!
//! A computer that slept or changed networks joins its relay again by itself,
//! which is iroh's work, and an endpoint that could not be opened is tried
//! again ([`RETRY`]). A phone that is gone without saying so is let go, with
//! its connection to the SSH server, once it has been silent for iroh's 30
//! seconds.

mod gate;
mod kept;
#[cfg(test)]
mod tests;
mod unproven;

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channels::route::{RouteState, RouteWire};
use floti_protocol::channels::workspace::{DEFAULT_REACH_SSH_PORT, HostSettings};
use floti_route::{Connection, Host, Incoming, RecvStream, SendStream};
use tokio::net::TcpStream;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout, timeout_at};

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

/// Closes a connection with nothing said of why: a phone may try again.
const NO_REASON: u32 = 0;

/// What SSH is carried on.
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
                serving: Mutex::new(None),
            }),
        }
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

    /// Replaces the address, and answers the state with the new one.
    pub fn new_address(&self) -> Result<RouteState> {
        let mut now = lock(&self.shared.now);
        if !now.on {
            return Err(Error::Refused(
                "This computer is not set to be reached from anywhere.".to_owned(),
            ));
        }
        now.kept = Some(Kept::replace(&self.shared.file)?);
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
        let state = RouteState {
            address: address.as_ref().map(|address| {
                Host::address(
                    &address.kept.key,
                    &address.kept.secret,
                    address.relays.clone(),
                )
            }),
            joined: false,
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
        if !matches!(&*self.shared.want.borrow(), Want::Address(wanted) if wanted == address) {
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
        let ended = watch::Sender::new(false);
        let joined = |joined| route.told(&address, joined, None);
        tokio::select! {
            () = accept(&route, &host, &address.kept, &ended) => {
                log_line!("floti host: the way to it from anywhere closed; it is opened again.");
                route.told(&address, false, None);
                sleep(RETRY).await;
                continue;
            }
            () = host.follow_joined(joined) => {}
            _ = wanted.changed() => {}
        }
        if *wanted.borrow() == Want::Stop {
            host.close().await;
            return;
        }
        host.stop_accepting();
        let gone = tokio::spawn(leave(host, ended));
        leaving = Some((address.kept, gone));
    }
}

/// Ends what `host` still carries, once whoever has to be told has been.
async fn leave(host: Host, ended: watch::Sender<bool>) {
    sleep(LEAVE_WAIT).await;
    ended.send_replace(true);
    // Each carried connection says why it ends before its endpoint goes.
    let _ = timeout(CLOSE_WAIT, ended.closed()).await;
    host.close().await;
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

/// Serves everybody who connects to `host`, for as long as it is open.
async fn accept(route: &Route, host: &Host, kept: &Kept, ended: &watch::Sender<bool>) {
    let unproven = Arc::new(Unproven::default());
    let carried = Arc::new(Semaphore::new(CARRIED_MAX));
    while let Some(incoming) = host.accept().await {
        let place = unproven.enter();
        let (kept, carried) = (kept.clone(), Arc::clone(&carried));
        let port = route.shared.ssh_port.load(Ordering::SeqCst);
        let ended = ended.subscribe();
        tokio::spawn(serve_one(incoming, place, kept, port, carried, ended));
    }
}

/// Serves whoever `incoming` is from until they, or `ended`, end it.
async fn serve_one(
    incoming: Incoming,
    mut place: Place,
    kept: Kept,
    port: u16,
    carried: Arc<Semaphore>,
    mut ended: watch::Receiver<bool>,
) {
    let deadline = Instant::now() + PROOF_WAIT;
    let arrived = tokio::select! {
        arrived = timeout_at(deadline, incoming) => arrived,
        () = place.given_up() => return,
    };
    let Ok(Ok(connection)) = arrived else {
        return;
    };
    let serving = async {
        let proven = tokio::select! {
            proven = prove(&connection, &kept, deadline) => proven,
            () = place.given_up() => return NO_REASON,
        };
        drop(place);
        match proven {
            Some(stream) => {
                floti_route::trust(&connection);
                carry(stream, port, &carried).await
            }
            None => RouteWire::REFUSED,
        }
    };
    let code = tokio::select! {
        code = serving => code,
        _ = ended.wait_for(|ended| *ended) => RouteWire::ENDED,
    };
    connection.close(code.into(), b"");
}

/// The stream that `connection` opens with the secret, by `deadline`.
async fn prove(connection: &Connection, kept: &Kept, deadline: Instant) -> Option<Stream> {
    let opened = timeout_at(deadline, connection.accept_bi()).await;
    let (send, mut recv) = opened.ok()?.ok()?;
    let proven = gate::proves(&mut recv, &kept.secret, deadline).await;
    proven.then(|| tokio::io::join(recv, send))
}

/// Carries `stream` to the SSH server at `port` until it ends, and answers
/// what to close its connection with.
async fn carry(mut stream: Stream, port: u16, carried: &Arc<Semaphore>) -> u32 {
    let Ok(_carried) = Arc::clone(carried).try_acquire_owned() else {
        return RouteWire::NO_SSH;
    };
    let ssh = async {
        let ssh = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        ssh.set_nodelay(true)?;
        Ok(ssh)
    };
    if !gate::pass(&mut stream, ssh).await {
        return RouteWire::NO_SSH;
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
