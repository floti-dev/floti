//! The app's open connection to each host, for what a person answers in a
//! notification while the app is still connected.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};

use crate::connection::Connection;

/// The process's one registry.
pub(crate) static OPEN: LazyLock<Registry> = LazyLock::new(Registry::default);

#[derive(Default)]
pub(crate) struct Registry {
    /// Each host's, the newest last. There are two only while the app, back in
    /// front, has a new one race the old: it ends the one it does not keep.
    held: Mutex<HashMap<String, Vec<Weak<Connection>>>>,
}

impl Registry {
    fn held(&self) -> MutexGuard<'_, HashMap<String, Vec<Weak<Connection>>>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Holds `connection` as `host`'s for as long as it is open.
    pub fn made(&self, host: &str, connection: Weak<Connection>) {
        let mut held = self.held();
        let open = held.entry(host.to_owned()).or_default();
        open.retain(|each| each.upgrade().is_some_and(|each| each.is_open()));
        open.push(connection);
    }

    /// `host`'s newest connection that is open.
    pub fn open(&self, host: &str) -> Option<Arc<Connection>> {
        let held = self.held();
        let mut newest_first = held.get(host)?.iter().rev().filter_map(Weak::upgrade);
        newest_first.find(|each| each.is_open())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "studio";

    #[tokio::test]
    async fn a_host_has_the_newest_connection_that_is_open() {
        let registry = Registry::default();
        let old = Connection::opened();
        let new = Connection::opened();
        for each in [&old, &new] {
            registry.made(HOST, Arc::downgrade(each));
        }
        assert!(Arc::ptr_eq(&registry.open(HOST).unwrap(), &new));
        new.close().await;
        assert!(Arc::ptr_eq(&registry.open(HOST).unwrap(), &old));
        // The registry keeps none open that the app let go of.
        drop(old);
        assert!(registry.open(HOST).is_none());
        assert!(registry.open("another").is_none());
    }
}
