//! The ports somebody stopped sharing, in an owner-only file: a session
//! outlives a restart of the host, an update's included, and what was stopped
//! is not shared again by that.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::book::Key;
use crate::platform::private_files::{Native, PrivateFiles};

/// The file, in the host's data folder.
pub(super) const FILE: &str = "shares.stopped.json";

/// Ports that are not shared by themselves, each while its session runs, so
/// that a server started again is not either.
pub(super) struct Stopped {
    file: PathBuf,
    ports: BTreeSet<Key>,
}

impl Stopped {
    /// What `file` holds. One that cannot be read holds none.
    pub fn load(file: PathBuf) -> Self {
        let ports = Native
            .read(&file)
            .map_err(|err| err.to_string())
            .and_then(|bytes| {
                bytes.map_or_else(
                    || Ok(BTreeSet::new()),
                    |bytes| serde_json::from_slice(&bytes).map_err(|err| err.to_string()),
                )
            })
            .unwrap_or_else(|why| {
                log_line!("floti host: the ports not to be shared are not known: {why}");
                BTreeSet::new()
            });
        Self { file, ports }
    }

    pub fn has(&self, key: &Key) -> bool {
        self.ports.contains(key)
    }

    pub fn insert(&mut self, key: Key) {
        self.change(|ports| {
            ports.insert(key);
        });
    }

    pub fn remove(&mut self, key: &Key) {
        self.change(|ports| {
            ports.remove(key);
        });
    }

    /// Forgets those of sessions that are not `running`.
    pub fn keep(&mut self, running: &[u64]) {
        self.change(|ports| ports.retain(|(session, _)| running.contains(session)));
    }

    /// Holds from now on, even where the file cannot be written.
    fn change(&mut self, change: impl FnOnce(&mut BTreeSet<Key>)) {
        let before = self.ports.clone();
        change(&mut self.ports);
        if self.ports == before {
            return;
        }
        let bytes = serde_json::to_vec(&self.ports).expect("ports are JSON");
        if let Err(err) = Native.write(&self.file, &bytes) {
            log_line!("floti host: the ports not to be shared are kept only until it stops: {err}");
        }
    }
}
