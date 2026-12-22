//! When a conversation's record may have grown: the OS's watch on the folder
//! it is in.
//!
//! The folder is watched rather than the file, and not what is under it: an
//! agent may replace the file, and a watch on a file that went tells nothing
//! more. A folder the OS will not watch is no failure, since a tail is also
//! read at every poll.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::Notify;

/// A watch on one record. Dropping it stops it.
pub struct RecordWatch {
    file: PathBuf,
    /// Held for as long as it watches; `None` where the OS would not.
    _watcher: Option<RecommendedWatcher>,
}

impl RecordWatch {
    /// Watches `file`, waking `wake` at each event that may have changed it.
    pub fn start(file: &Path, wake: Arc<Notify>) -> Self {
        let name = file.file_name().map(OsString::from);
        let watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            let touched = match &event {
                Ok(event) if event.need_rescan() => true,
                Ok(event) if matches!(event.kind, EventKind::Access(_)) => false,
                // By name: an OS may spell the folder another way.
                Ok(event) => event
                    .paths
                    .iter()
                    .any(|path| path.file_name() == name.as_deref()),
                Err(_) => true,
            };
            if touched {
                wake.notify_one();
            }
        })
        .ok()
        .and_then(|mut watcher| {
            watcher
                .watch(file.parent()?, RecursiveMode::NonRecursive)
                .ok()?;
            Some(watcher)
        });
        Self {
            file: file.to_path_buf(),
            _watcher: watcher,
        }
    }

    /// The record it watches.
    pub fn file(&self) -> &Path {
        &self.file
    }
}
