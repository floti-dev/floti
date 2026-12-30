//! The phone's endpoints: one for a single connection, or one that is kept for
//! the next to the same host ([`Kept`]).
//!
//! A kept one has the ticket the host gave it, with which QUIC takes the first
//! bytes along in its first packet, and may still be joined to the relay. While
//! nothing goes over it, it is joined to none: iroh closes the way to a relay it
//! was taken from after a minute, and then nothing is sent, and no radio woken,
//! until the next connection.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use iroh::endpoint::Builder;
use iroh::{Endpoint, EndpointId, RelayConfig, RelayUrl};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::endpoint::{Asks, builder, transport};

/// How long the relays have to be told that a connection ended.
const GOODBYE: Duration = Duration::from_secs(2);

/// Counts the times the phone moved to another network.
static NETWORK: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::Sender::new(0));

/// Tells every endpoint there is that the phone moved to another network. An
/// app on a phone is not told by the system in the way iroh listens for.
pub fn network_changed() {
    NETWORK.send_modify(|times| *times += 1);
}

/// The endpoints that led to a host's door last, one for each host, until the
/// host is forgotten.
#[derive(Default)]
pub struct Kept(Mutex<Endpoints>);

#[derive(Default)]
struct Endpoints {
    open: HashMap<EndpointId, Arc<Open>>,
    /// How many times a host was forgotten.
    forgotten: u64,
}

/// Going to a host, from before the first try to reach it. What it leads to is
/// kept only if no host was forgotten since: it may have been this one.
#[derive(Clone, Copy)]
pub struct Visit<'a> {
    kept: &'a Kept,
    forgotten: u64,
}

impl Kept {
    /// One that has an endpoint for the host whose door proves `endpoint` which
    /// goes there by `relays` alone, though the host is on this computer.
    #[cfg(feature = "testkit")]
    pub async fn by_relays_alone(endpoint: &[u8; 32], relays: &[String]) -> Self {
        let host = EndpointId::from_bytes(endpoint).expect("a key");
        let relays = crate::endpoint::relay_urls(relays).expect("relays");
        let builder = builder(relays.clone(), transport(), Asks::Little);
        let used = InUse::bound(builder.clear_ip_transports(), relays).await;
        let kept = Self::default();
        kept.visit().keep(host, &used.expect("an endpoint"));
        kept
    }

    /// Begins to go to a host.
    pub fn visit(&self) -> Visit<'_> {
        Visit {
            kept: self,
            forgotten: self.lock().forgotten,
        }
    }

    /// Lets go of the endpoint for the host whose door proves `endpoint`, with
    /// its key and the host's tickets. It closes once no connection uses it.
    pub fn forget(&self, endpoint: &[u8; 32]) {
        let host = EndpointId::from_bytes(endpoint);
        let mut kept = self.lock();
        kept.forgotten += 1;
        let gone = host.ok().and_then(|host| kept.open.remove(&host));
        drop(kept);
        drop(gone);
    }

    fn lock(&self) -> MutexGuard<'_, Endpoints> {
        lock(&self.0)
    }
}

impl Visit<'_> {
    /// The one for `host`, unless it knows a relay that is not in `relays`,
    /// which the user's host has left.
    pub(crate) fn of(&self, host: &EndpointId, relays: &[RelayUrl]) -> Option<InUse> {
        let mut kept = self.kept.lock();
        let open = kept.open.get(host)?;
        let known = lock(&open.known);
        if known.iter().all(|relay| relays.contains(relay)) {
            drop(known);
            return Some(InUse::of(Arc::clone(open)));
        }
        drop(known);
        kept.open.remove(host);
        None
    }

    /// Keeps the one `used` is of for `host`, in place of any other.
    pub(crate) fn keep(&self, host: EndpointId, used: &InUse) {
        let mut kept = self.kept.lock();
        if kept.forgotten == self.forgotten {
            kept.open.insert(host, Arc::clone(&used.0));
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An endpoint, closed once nobody has it.
pub(crate) struct Open {
    pub endpoint: Endpoint,
    runtime: Handle,
    following: AbortHandle,
    /// Every relay it was ever joined to.
    known: Mutex<Vec<RelayUrl>>,
    /// Those it is joined to now.
    joined: tokio::sync::Mutex<Vec<RelayUrl>>,
    /// How many use it.
    uses: AtomicUsize,
}

impl Open {
    async fn join(&self, relays: &[RelayUrl]) {
        let mut joined = self.joined.lock().await;
        for relay in relays {
            if joined.contains(relay) {
                continue;
            }
            let config = Arc::new(RelayConfig::from(relay.clone()));
            self.endpoint.insert_relay(relay.clone(), config).await;
            joined.push(relay.clone());
            let mut known = lock(&self.known);
            if !known.contains(relay) {
                known.push(relay.clone());
            }
        }
    }

    /// Leaves its relays, unless somebody uses it again by now.
    async fn rest(&self) {
        let mut joined = self.joined.lock().await;
        if self.uses.load(Ordering::SeqCst) > 0 {
            return;
        }
        for relay in joined.drain(..) {
            self.endpoint.remove_relay(&relay).await;
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.following.abort();
        let endpoint = self.endpoint.clone();
        self.runtime.spawn(async move {
            // One whose network has gone cannot tell anybody.
            let _ = tokio::time::timeout(GOODBYE, endpoint.close()).await;
        });
    }
}

/// An endpoint while a connection is made or goes over it.
pub(crate) struct InUse(Arc<Open>);

impl InUse {
    /// A new one, joined to `relays`. `None` where the system gives it no
    /// socket.
    pub async fn bind(relays: Vec<RelayUrl>) -> Option<Self> {
        let builder = builder(relays.clone(), transport(), Asks::Little);
        Self::bound(builder, relays).await
    }

    async fn bound(builder: Builder, relays: Vec<RelayUrl>) -> Option<Self> {
        let endpoint = builder.bind().await.ok()?;
        let runtime = Handle::current();
        let following = {
            let endpoint = endpoint.clone();
            let mut network = NETWORK.subscribe();
            let follow = async move {
                while network.changed().await.is_ok() {
                    endpoint.network_change().await;
                }
            };
            runtime.spawn(follow).abort_handle()
        };
        Some(Self::of(Arc::new(Open {
            endpoint,
            runtime,
            following,
            known: Mutex::new(relays.clone()),
            joined: tokio::sync::Mutex::new(relays),
            uses: AtomicUsize::new(0),
        })))
    }

    fn of(open: Arc<Open>) -> Self {
        open.uses.fetch_add(1, Ordering::SeqCst);
        Self(open)
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.0.endpoint
    }

    /// Joins it to those of `relays` it is not joined to.
    pub async fn join(&self, relays: &[RelayUrl]) {
        self.0.join(relays).await;
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        let last = self.0.uses.fetch_sub(1, Ordering::SeqCst) == 1;
        // One that nobody keeps closes here.
        if last && Arc::strong_count(&self.0) > 1 {
            let open = Arc::clone(&self.0);
            self.0.runtime.spawn(async move { open.rest().await });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::endpoint::relay_urls;

    const HOST: [u8; 32] = [7; 32];

    #[tokio::test]
    async fn one_that_is_kept_leaves_its_relays_once_nobody_uses_it_and_no_sooner() {
        // Nobody answers there, and none is needed.
        let relays = relay_urls(&["http://127.0.0.1:9".to_owned()]).unwrap();
        let host = iroh::SecretKey::from_bytes(&HOST).public();
        let kept = Kept::default();
        let used = InUse::bind(relays.clone()).await.unwrap();
        let visit = kept.visit();
        visit.keep(host, &used);
        let open = Arc::clone(&used.0);
        let too = visit.of(&host, &relays).unwrap();
        drop(used);
        open.rest().await;
        assert_eq!(*open.joined.lock().await, relays);
        drop(too);
        let left = async {
            while !open.joined.lock().await.is_empty() {
                tokio::task::yield_now().await;
            }
        };
        let left = tokio::time::timeout(Duration::from_secs(60), left).await;
        left.expect("it leaves them");
        assert!(!open.endpoint.is_closed());

        let again = visit.of(&host, &relays).unwrap();
        again.join(&relays).await;
        assert_eq!(*open.joined.lock().await, relays);
        // The host has another relay now, and nobody contacts its old one.
        let others = relay_urls(&["http://127.0.0.1:10".to_owned()]).unwrap();
        assert!(visit.of(&host, &others).is_none());
        assert!(visit.of(&host, &relays).is_none());
    }

    #[tokio::test]
    async fn one_of_a_forgotten_host_closes_and_a_visit_from_before_keeps_none() {
        let host = iroh::SecretKey::from_bytes(&HOST).public();
        let kept = Kept::default();
        let visit = kept.visit();
        let used = InUse::bind(Vec::new()).await.unwrap();
        visit.keep(host, &used);
        let endpoint = used.endpoint().clone();
        kept.forget(host.as_bytes());
        assert!(!endpoint.is_closed(), "a connection goes over it");
        // One that was on its way there meanwhile.
        visit.keep(host, &used);
        assert!(kept.visit().of(&host, &[]).is_none());
        drop(used);
        let closed = tokio::time::timeout(Duration::from_secs(60), endpoint.closed()).await;
        closed.expect("it closes");

        let used = InUse::bind(Vec::new()).await.unwrap();
        kept.visit().keep(host, &used);
        assert!(kept.visit().of(&host, &[]).is_some());
    }
}
