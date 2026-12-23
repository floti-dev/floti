//! The connection there is to each host, one at most, whoever made it: the app
//! in JavaScript, or the watch while the app is behind. So the watch goes on
//! with the app's connection, and the app with the watch's.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use tokio::sync::watch;

use crate::connection::Connection;
use crate::listeners::ConnectionListener;
use crate::router::Router;

/// Who made a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Maker {
    App,
    Watch,
}

/// The process's one registry.
pub(crate) static OPEN: LazyLock<Registry> = LazyLock::new(Registry::new);

type TellMade = Box<dyn Fn(String) + Send>;

pub(crate) struct Registry {
    /// Each host's, the newest last. There are two only while the app, back in
    /// front, has a new one race the old: it ends the one it does not keep.
    held: Mutex<HashMap<String, Vec<Arc<Connection>>>>,
    /// Whether the app's connections go on as in front. They do until the app
    /// is said to be behind with the watch on.
    front: watch::Sender<bool>,
    /// Told the host of each connection that is made.
    told: Mutex<Option<TellMade>>,
}

impl Registry {
    fn new() -> Self {
        Self {
            held: Mutex::default(),
            front: watch::Sender::new(true),
            told: Mutex::default(),
        }
    }

    fn held(&self) -> MutexGuard<'_, HashMap<String, Vec<Arc<Connection>>>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Follows whether the app's connections go on as in front.
    pub fn follow_front(&self) -> watch::Receiver<bool> {
        self.front.subscribe()
    }

    /// The app came to the front, or went behind the watch. Behind, hosts send nothing
    /// for it. In front, the watch adds no connection from here on, however
    /// far it had got with one.
    pub fn set_front(&self, front: bool) {
        let held = self.held();
        if self.front.send_replace(front) == front {
            return;
        }
        for connection in held.values().flatten() {
            connection.shared().with(|router| {
                if front {
                    router.resume_app();
                } else {
                    router.pause_app();
                }
            });
        }
    }

    /// Calls `told` with the host of each connection made from here on.
    pub fn tell(&self, told: impl Fn(String) + Send + 'static) {
        *self.told.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(told));
    }

    /// Holds `connection` as `host`'s. False for one the watch made and there
    /// is no place for: it is to be ended.
    pub fn made(&self, host: &str, connection: &Arc<Connection>) -> bool {
        let mut held = self.held();
        let open = held.entry(host.to_owned()).or_default();
        open.retain(|each| each.is_open());
        let front = *self.front.borrow();
        if connection.maker() == Maker::Watch && (front || !open.is_empty()) {
            return false;
        }
        open.push(Arc::clone(connection));
        if !front {
            connection.shared().with(Router::pause_app);
        }
        drop(held);
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(told) = &*told {
            told(host.to_owned());
        }
        true
    }

    /// `host`'s connection, while it is open.
    pub fn open(&self, host: &str) -> Option<Arc<Connection>> {
        let held = self.held();
        let open = held.get(host)?.iter().rev();
        open.into_iter().find(|each| each.is_open()).cloned()
    }

    /// Every connection that is open.
    pub fn all_open(&self) -> Vec<Arc<Connection>> {
        let held = self.held();
        let open = held.values().flatten().filter(|each| each.is_open());
        open.cloned().collect()
    }
}

/// The connection there is to the host the app knows as `host_id`, for an app
/// that has none of its own to it: the watch made it, or the app did before
/// its JavaScript was loaded again. `listener` is told of it from here on, and
/// whatever an earlier app followed on it has ended.
#[uniffi::export]
#[allow(
    clippy::needless_pass_by_value,
    reason = "it crosses from JavaScript by value"
)]
pub fn held_connection(
    host_id: String,
    listener: Arc<dyn ConnectionListener>,
) -> Option<Arc<Connection>> {
    let connection = OPEN.open(&host_id)?;
    connection.hand_to(listener).then_some(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "studio";

    #[test]
    fn the_watch_adds_none_in_front_and_none_beside_one_that_is_open() {
        let registry = Registry::new();
        let watchs = Connection::opened(Maker::Watch);
        assert!(!registry.made(HOST, &watchs));
        registry.set_front(false);
        assert!(registry.made(HOST, &watchs));
        assert!(!registry.made(HOST, &Connection::opened(Maker::Watch)));
        assert_eq!(registry.all_open().len(), 1);

        watchs.leave();
        assert!(registry.open(HOST).is_none());
        let next = Connection::opened(Maker::Watch);
        assert!(registry.made(HOST, &next));
        let open = registry.open(HOST).unwrap();
        assert_eq!(open.number(), next.number());
    }

    #[test]
    fn the_apps_new_connection_is_held_beside_the_one_it_races() {
        let registry = Registry::new();
        let old = Connection::opened(Maker::App);
        let new = Connection::opened(Maker::App);
        assert!(registry.made(HOST, &old) && registry.made(HOST, &new));
        assert_eq!(registry.open(HOST).unwrap().number(), new.number());
        new.leave();
        assert_eq!(registry.open(HOST).unwrap().number(), old.number());
    }
}
