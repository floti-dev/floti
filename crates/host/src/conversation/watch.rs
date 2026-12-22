//! When a conversation's record may have grown or appeared: the OS's watch on
//! the folder it is in, or would be under.
//!
//! The folder is watched rather than the file: an agent may replace the
//! file, and a watch on a file that went tells nothing more. A folder the OS
//! will not watch is no failure, since a tail is also read at every poll and
//! searches for its record now and then.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::Notify;

/// What a [`RecordWatch`] watches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watched {
    /// A record, for what is added to it.
    Record(PathBuf),
    /// Everything under `root`, for a record of conversation `id`
    /// (lower-cased) to appear.
    Under { root: PathBuf, id: String },
}

impl Watched {
    /// Whether an event at `path` may be about it. By name: an OS may spell
    /// the folder another way.
    fn is_about(&self, path: &Path) -> bool {
        match self {
            Self::Record(file) => path.file_name() == file.file_name(),
            Self::Under { id, .. } => path.to_string_lossy().to_lowercase().contains(id),
        }
    }

    fn folder(&self) -> Option<(&Path, RecursiveMode)> {
        match self {
            Self::Record(file) => Some((file.parent()?, RecursiveMode::NonRecursive)),
            Self::Under { root, .. } => Some((root, RecursiveMode::Recursive)),
        }
    }
}

/// A watch. Dropping it stops it.
pub struct RecordWatch {
    on: Watched,
    /// Something was written since [`appeared`](Self::appeared) was asked.
    touched: Arc<AtomicBool>,
    /// Held for as long as it watches; `None` where the OS would not.
    _watcher: Option<RecommendedWatcher>,
}

impl RecordWatch {
    /// Watches `on`, waking `wake` at each event that may have changed it,
    /// and once now for what was written before the watch began.
    pub fn start(on: Watched, wake: Arc<Notify>) -> Self {
        let touched = Arc::new(AtomicBool::new(true));
        let watcher = notify::recommended_watcher({
            let (on, touched, wake) = (on.clone(), Arc::clone(&touched), Arc::clone(&wake));
            move |event: notify::Result<Event>| {
                let about = match &event {
                    Ok(event) if event.need_rescan() => true,
                    Ok(event) if matches!(event.kind, EventKind::Access(_)) => false,
                    Ok(event) => event.paths.iter().any(|path| on.is_about(path)),
                    Err(_) => true,
                };
                if about {
                    touched.store(true, Ordering::SeqCst);
                    wake.notify_one();
                }
            }
        })
        .ok()
        .and_then(|mut watcher| {
            let (folder, mode) = on.folder()?;
            watcher.watch(folder, mode).ok()?;
            Some(watcher)
        });
        wake.notify_one();
        Self {
            on,
            touched,
            _watcher: watcher,
        }
    }

    pub fn on(&self) -> &Watched {
        &self.on
    }

    /// Whether a record waited for may have appeared since this was last
    /// asked, or since before the watch began.
    pub fn appeared(&self) -> bool {
        matches!(self.on, Watched::Under { .. }) && self.touched.swap(false, Ordering::SeqCst)
    }
}
