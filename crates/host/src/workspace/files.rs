//! The Files view: a project's tree with git's letters on it, one file read
//! for viewing, every file for a quick-open list, and a watch that keeps all
//! of that current while a session changes the files under it.
//!
//! **Read-only.** Nothing here writes a file.
//!
//! **Anywhere on the computer.** A file is read and a folder listed wherever it
//! is, but for what holds a sign-in or a key ([`Readable`]). A folder the host
//! does not know is watched for the files in it and not below.

pub mod changes;
pub mod dir;
pub mod git;
pub mod listing;
pub mod paths;
pub mod status;
pub mod view;
pub mod watch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use floti_protocol::channels::workspace::{
    ContentDirListing, FileListing, FileView, FilesChange, FilesStatus,
};

use self::watch::{FileWatches, WatchedRoot};
use crate::agent_config::{AgentConfigFolders, normalize};
use crate::session::ClientId;
use crate::workspace::content::guard::ContentGuard;
use crate::workspace::reading::{Place, Readable, is_device};
use crate::workspace::roots::key;

/// Why a file in no known folder has no Edit.
const NOT_SAVED_THERE: &str = "Floti saves files only in the folders it knows.";

/// How long a project's file list is reused, unless a watch says it moved.
pub const LIST_TTL: Duration = Duration::from_secs(30);

type Lists = Mutex<HashMap<String, (FileListing, Instant)>>;

/// The Files view's requests.
pub struct FilesService {
    reading: Arc<Readable>,
    agent_config: Arc<AgentConfigFolders>,
    guard: ContentGuard,
    lists: Arc<Lists>,
    watches: FileWatches,
}

impl FilesService {
    /// `tell` delivers a change under a watched root to the one client
    /// watching it. A file at or under `agent_config` is read as read-only.
    pub fn new(
        reading: Arc<Readable>,
        agent_config: Arc<AgentConfigFolders>,
        tell: impl Fn(ClientId, &FilesChange) + Send + Sync + 'static,
    ) -> Self {
        let lists: Arc<Lists> = Arc::default();
        let stale = Arc::clone(&lists);
        let watches = FileWatches::new(Arc::new(move |client, key: &str, change: &FilesChange| {
            // A file appeared, went or was renamed, as far as an event can
            // tell, so the quick-open list is rebuilt on its next ask.
            lock(&stale).remove(key);
            tell(client, change);
        }));
        Self {
            reading,
            guard: ContentGuard::new(Arc::clone(&agent_config)),
            agent_config,
            lists,
            watches,
        }
    }

    /// The folder `root` as the host knows it, or, for one it does not know,
    /// as it is given.
    fn folder(&self, root: &str) -> Result<PathBuf, String> {
        match self.reading.roots().known(root) {
            Ok(known) => Ok(known.path),
            Err(_) => self.reading.allowed(Path::new(root)),
        }
    }

    /// One folder of the tree under `root`.
    pub fn dir(&self, root: &str, rel_path: &str) -> Result<ContentDirListing, String> {
        Ok(dir::read_content_dir(&self.folder(root)?, rel_path))
    }

    /// Every changed path under `root`.
    pub fn status(&self, root: &str) -> Result<FilesStatus, String> {
        Ok(status::read_files_status(&self.folder(root)?))
    }

    /// `path`, read for the view as part of `root` where it is inside it:
    /// read-only, saying why, where a save of it would be refused.
    pub fn read(&self, root: &str, path: &str) -> Result<FileView, String> {
        self.view(&self.reading.place(root, Path::new(path))?)
    }

    /// The same for `client`, which is told when the file changes from then on
    /// while it watches the folder it is in, a file still being written too.
    pub fn read_for(&self, client: ClientId, root: &str, path: &str) -> Result<FileView, String> {
        let place = self.reading.place(root, Path::new(path))?;
        self.watches.reading(client, &place.path);
        self.view(&place)
    }

    fn view(&self, place: &Place) -> Result<FileView, String> {
        Ok(FileView {
            read_only: self.read_only(&place.path)?,
            ..view::read_file_view(&self.reading, place)?
        })
    }

    fn read_only(&self, path: &Path) -> Result<Option<String>, String> {
        if let Some(why) = self.agent_config.holding(path) {
            return Ok(Some(why));
        }
        Ok(match self.reading.roots().spelled(path)? {
            Some(root) => self.guard.check(&root.path, path).err(),
            None => Some(NOT_SAVED_THERE.to_owned()),
        })
    }

    /// Every file in `root`, reused for [`LIST_TTL`] unless a watch says it
    /// moved.
    pub fn list(&self, root: &str) -> Result<FileListing, String> {
        let root = self.folder(root)?;
        let key = key(&root);
        if let Some((listing, at)) = lock(&self.lists).get(&key)
            && at.elapsed() < LIST_TTL
        {
            return Ok(listing.clone());
        }
        let listing = listing::list_project_files(&root);
        lock(&self.lists).insert(key, (listing.clone(), Instant::now()));
        Ok(listing)
    }

    /// `client` has `roots` on screen, all of them, and any other it watched
    /// is let go. One the host knows is watched with all that is below it,
    /// and any other only for the files in it.
    pub fn watch(&self, client: ClientId, roots: &[String]) {
        let wanted = roots
            .iter()
            .filter_map(|root| {
                if let Ok(known) = self.reading.roots().known(root) {
                    return Some((known.path, true));
                }
                let root = Path::new(root);
                (root.is_absolute() && !is_device(root)).then(|| (normalize(root), false))
            })
            .map(|(root, is_deep)| WatchedRoot {
                key: key(&root),
                root,
                is_deep,
            })
            .collect();
        self.watches.set(client, wanted);
    }

    /// `client` is gone, and its watches with it.
    pub fn forget(&self, client: ClientId) {
        self.watches.forget(client);
    }

    /// The keys of the roots `client` watches.
    pub fn watching(&self, client: ClientId) -> Vec<String> {
        self.watches.watching(client)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
