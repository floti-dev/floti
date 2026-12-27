//! Each client's watched roots, and the bursts of changes under them.
//!
//! A client names every root it has on screen in each request, and a root it
//! leaves out is let go, so a reloaded window that names fewer cannot leak
//! the watches the one before it asked for. A client whose connection ends
//! leaves no watch behind.
//!
//! A burst is told 250 ms after its *first* event, not its last: a session
//! writing a file every 100 ms would otherwise hold a trailing debounce open
//! for as long as it kept working, and the view beside it would go stale for
//! exactly the stretch somebody is watching. Past 1,000 paths a burst is
//! told as null, "re-read whatever you are showing". Under `.git` only the
//! index, `HEAD` and refs count, as the one path `.git`: a stage, a commit or
//! a checkout; objects, logs and packs say nothing a refresh would show.
//!
//! **A file still being written.** Windows tells of a file's writes only once
//! its writer closes it, which a command that logs does at its end. So the
//! files a client has read under a root it watches are looked at each second
//! too, and one that changed is told as any other is.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime};

use floti_protocol::channels::workspace::FilesChange;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::session::ClientId;

/// How long a burst of events is gathered, from its first.
pub const SETTLE: Duration = Duration::from_millis(250);

/// Past this many distinct paths in one burst, the client is told
/// "everything".
pub const BURST_MAX: usize = 1000;

/// How often the files a client has read are looked at.
pub const LOOK: Duration = Duration::from_secs(1);

/// How many files a client has read are looked at, the latest.
const READ_MAX: usize = 32;

/// Tells one client what changed under a root it watches. `key` is the
/// root's [`key`](crate::workspace::roots::key), for the caller's caches.
pub type FilesSink = Arc<dyn Fn(ClientId, &str, &FilesChange) + Send + Sync>;

/// One root, as a client watches it.
pub struct WatchedRoot {
    /// The root as the host knows it, as it is told back.
    pub root: PathBuf,
    /// The root's key, which a request names it by.
    pub key: String,
    /// Whether what is below its folders is watched too.
    pub is_deep: bool,
}

/// What one watch gathers between tellings.
#[derive(Default)]
struct Burst {
    pending: BTreeSet<String>,
    overflow: bool,
    /// A telling is due.
    armed: bool,
    /// Cleared when the watch goes, so a telling already due says nothing.
    live: bool,
}

/// One root's changes, on their way to the client that watches it.
struct Telling {
    client: ClientId,
    key: String,
    /// The root as it is told back.
    root: String,
    /// The root as the OS may spell it in its events: macOS reports a
    /// temporary folder under /private/var, which is /var as written.
    spellings: Vec<PathBuf>,
    burst: Mutex<Burst>,
    sink: FilesSink,
}

impl Telling {
    /// Adds to the burst what `add` does, and tells it once it has settled
    /// where `add` answers that there is something to tell.
    fn gather(self: &Arc<Self>, add: impl FnOnce(&mut Burst, &[PathBuf]) -> bool) {
        let mut burst = lock(&self.burst);
        if !burst.live || !add(&mut burst, &self.spellings) || burst.armed {
            return;
        }
        burst.armed = true;
        let due = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(SETTLE);
            due.tell();
        });
    }

    fn tell(&self) {
        let paths = {
            let mut burst = lock(&self.burst);
            if !burst.live {
                return;
            }
            burst.armed = false;
            let pending = std::mem::take(&mut burst.pending);
            let overflow = std::mem::replace(&mut burst.overflow, false);
            (!overflow).then(|| pending.into_iter().collect())
        };
        let root = self.root.clone();
        (self.sink)(self.client, &self.key, &FilesChange { root, paths });
    }
}

struct Watch {
    telling: Arc<Telling>,
    is_deep: bool,
    /// Held for its handle; dropping it stops the OS's watch.
    _watcher: RecommendedWatcher,
}

impl Watch {
    /// What a change of the file `path` is told as here, if it is.
    fn names(&self, path: &Path) -> Option<String> {
        below(&self.telling.spellings, path)
            .filter(|rel| self.is_deep || !rel.contains('/'))
            .and_then(reported)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        lock(&self.telling.burst).live = false;
    }
}

/// How a file stood: its size and when it was last written, or nothing where
/// there is none.
type Stood = Option<(u64, Option<SystemTime>)>;

/// Opens the file, as its size in the folder's list stays what it was while
/// it is being written.
fn stands(path: &Path) -> Stood {
    let found = std::fs::metadata(path).ok()?;
    Some((found.len(), found.modified().ok()))
}

/// What one client watches, and the files it has read, the latest last.
#[derive(Default)]
struct Watching {
    watches: HashMap<String, Watch>,
    read: VecDeque<(PathBuf, Stood)>,
}

impl Watching {
    fn is_watched(&self, path: &Path) -> bool {
        self.watches
            .values()
            .any(|watch| watch.names(path).is_some())
    }
}

#[derive(Default)]
struct Clients {
    by_id: HashMap<ClientId, Watching>,
    /// A thread looks at the files that were read, as long as one is watched.
    is_looking: bool,
}

/// Every client's watches.
pub struct FileWatches {
    clients: Arc<Mutex<Clients>>,
    sink: FilesSink,
}

impl FileWatches {
    pub fn new(sink: FilesSink) -> Self {
        Self {
            clients: Arc::default(),
            sink,
        }
    }

    /// `client` watches `roots` and nothing else: any other root it watched
    /// is let go, and one it already watches keeps its watch.
    pub fn set(&self, client: ClientId, roots: Vec<WatchedRoot>) {
        let mut clients = lock(&self.clients);
        let watching = clients.by_id.entry(client).or_default();
        let wanted: HashMap<String, (PathBuf, bool)> = roots
            .into_iter()
            .map(|root| (root.key, (root.root, root.is_deep)))
            .collect();
        // One whose folder became known, or is no longer, is watched anew.
        watching.watches.retain(|key, watch| {
            wanted
                .get(key)
                .is_some_and(|(_, is_deep)| *is_deep == watch.is_deep)
        });
        for (key, (root, is_deep)) in wanted {
            if watching.watches.contains_key(&key) {
                continue;
            }
            // A root that cannot be watched (gone, or on a filesystem that
            // does not report changes) is still readable: the view works,
            // it just does not update by itself.
            if let Some(watch) = arm(client, &key, &root, is_deep, Arc::clone(&self.sink)) {
                watching.watches.insert(key, watch);
            }
        }
        if watching.watches.is_empty() && watching.read.is_empty() {
            clients.by_id.remove(&client);
        }
        self.keep_looking(&mut clients);
    }

    /// `client` is about to read the file `path`: from here on a change of it
    /// is told while it is under a root the client watches.
    pub fn reading(&self, client: ClientId, path: &Path) {
        let stood = stands(path);
        let mut clients = lock(&self.clients);
        let read = &mut clients.by_id.entry(client).or_default().read;
        read.retain(|(held, _)| held != path);
        read.push_back((path.to_path_buf(), stood));
        if read.len() > READ_MAX {
            read.pop_front();
        }
        self.keep_looking(&mut clients);
    }

    /// Looks each [`LOOK`] from now on, until nothing that was read is
    /// watched.
    fn keep_looking(&self, clients: &mut Clients) {
        let has_some = |each: &Watching| each.read.iter().any(|(path, _)| each.is_watched(path));
        if clients.is_looking || !clients.by_id.values().any(has_some) {
            return;
        }
        clients.is_looking = true;
        let clients: Weak<Mutex<Clients>> = Arc::downgrade(&self.clients);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(LOOK);
                if !clients.upgrade().is_some_and(|clients| look(&clients)) {
                    return;
                }
            }
        });
    }

    /// `client` is gone: every watch it held goes with it.
    pub fn forget(&self, client: ClientId) {
        let gone = lock(&self.clients).by_id.remove(&client);
        drop(gone);
    }

    /// The keys of the roots `client` watches, sorted.
    pub fn watching(&self, client: ClientId) -> Vec<String> {
        let mut keys: Vec<String> = lock(&self.clients)
            .by_id
            .get(&client)
            .map(|watching| watching.watches.keys().cloned().collect())
            .unwrap_or_default();
        keys.sort();
        keys
    }
}

/// Tells of each file that was read, is watched and does not stand as it did
/// when it was last read or looked at. False once there is none to look at.
fn look(clients: &Mutex<Clients>) -> bool {
    let watched: Vec<(ClientId, PathBuf)> = {
        let mut clients = lock(clients);
        let found: Vec<_> = clients
            .by_id
            .iter()
            .flat_map(|(client, each)| {
                each.read
                    .iter()
                    .filter(|(path, _)| each.is_watched(path))
                    .map(|(path, _)| (*client, path.clone()))
            })
            .collect();
        clients.is_looking = !found.is_empty();
        found
    };
    for (client, path) in &watched {
        // A folder on a computer that is away takes its time: nothing waits on
        // it but this.
        let stands = stands(path);
        let mut clients = lock(clients);
        let Some(watching) = clients.by_id.get_mut(client) else {
            continue;
        };
        let Some((_, stood)) = watching.read.iter_mut().find(|(held, _)| held == path) else {
            continue;
        };
        if *stood == stands {
            continue;
        }
        *stood = stands;
        for watch in watching.watches.values() {
            if let Some(rel) = watch.names(path) {
                watch.telling.gather(|burst, _| {
                    burst.pending.insert(rel);
                    true
                });
            }
        }
    }
    !watched.is_empty()
}

/// Starts the OS's watch on `root` for `client`, with all that is below it
/// where it `is_deep`.
fn arm(client: ClientId, key: &str, root: &Path, is_deep: bool, sink: FilesSink) -> Option<Watch> {
    let telling = Arc::new(Telling {
        client,
        key: key.to_owned(),
        root: root.display().to_string(),
        spellings: std::iter::once(root.to_path_buf())
            .chain(std::fs::canonicalize(root).ok())
            .collect(),
        burst: Mutex::new(Burst {
            live: true,
            ..Burst::default()
        }),
        sink,
    });
    let gathering = Arc::clone(&telling);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        gathering.gather(|burst, spellings| gather(burst, spellings, event));
    })
    .ok()?;
    let mode = if is_deep {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    watcher.watch(root, mode).ok()?;
    Some(Watch {
        telling,
        is_deep,
        _watcher: watcher,
    })
}

/// Adds what `event` says changed to `burst`, and answers whether it said
/// anything worth telling.
fn gather(burst: &mut Burst, spellings: &[PathBuf], event: notify::Result<Event>) -> bool {
    let event = match event {
        Ok(event) => event,
        // The handle lost, or the root itself deleted: told as
        // "everything", and the client asks again with its roots.
        Err(_) => {
            burst.overflow = true;
            return true;
        }
    };
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    // Events the OS dropped, or one that names nothing: anything may have
    // changed.
    let mut counted = event.need_rescan() || event.paths.is_empty();
    if counted {
        burst.overflow = true;
    }
    for path in &event.paths {
        match below(spellings, path) {
            Some(rel) => {
                if let Some(rel) = reported(rel) {
                    burst.pending.insert(rel);
                    counted = true;
                }
            }
            None => {
                burst.overflow = true;
                counted = true;
            }
        }
    }
    if burst.pending.len() > BURST_MAX {
        burst.overflow = true;
    }
    counted
}

/// `path` relative to whichever spelling of the root it is under,
/// forward-slashed; empty for the root itself; `None` when it is under none.
fn below(spellings: &[PathBuf], path: &Path) -> Option<String> {
    spellings.iter().find_map(|root| {
        let mut parts = path.components();
        let under = root.components().all(|part| {
            parts.next().is_some_and(|other| {
                part.as_os_str().to_string_lossy().to_lowercase()
                    == other.as_os_str().to_string_lossy().to_lowercase()
            })
        });
        under.then(|| {
            parts
                .filter_map(|part| match part {
                    Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/")
        })
    })
}

/// What a changed root-relative path is told as: itself, `.git` for the
/// repository's index, `HEAD` or refs, or nothing for the root itself and
/// anything else under `.git`.
pub fn reported(rel: String) -> Option<String> {
    if rel.is_empty() {
        return None;
    }
    if rel == ".git" || rel.starts_with(".git/") {
        let meaningful = rel.starts_with(".git/index")
            || rel.starts_with(".git/HEAD")
            || rel.starts_with(".git/refs/");
        return meaningful.then(|| ".git".to_owned());
    }
    Some(rel)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn only_the_index_head_and_refs_count_under_git_and_as_git() {
        assert_eq!(reported("src/a.ts".into()), Some("src/a.ts".into()));
        assert_eq!(reported(".git/index".into()), Some(".git".into()));
        assert_eq!(reported(".git/HEAD".into()), Some(".git".into()));
        assert_eq!(reported(".git/refs/heads/main".into()), Some(".git".into()));
        assert_eq!(reported(".git/objects/ab/cdef".into()), None);
        assert_eq!(reported(".git/logs/HEAD".into()), None);
        assert_eq!(reported(".git".into()), None);
        assert_eq!(reported(String::new()), None);
        assert_eq!(
            reported(".github/x.yml".into()),
            Some(".github/x.yml".into())
        );
    }

    #[test]
    fn a_path_is_told_relative_to_the_root_however_the_os_spells_the_root() {
        let dirs = TestDirs::new();
        let root = dirs.folder("watched root");
        let spellings = vec![root.clone()];
        assert_eq!(
            below(&spellings, &root.join("src").join("a b.ts")).as_deref(),
            Some("src/a b.ts")
        );
        assert_eq!(below(&spellings, &root).as_deref(), Some(""));
        assert_eq!(below(&spellings, &dirs.folder("elsewhere").join("x")), None);
    }

    fn modified(paths: Vec<PathBuf>) -> notify::Result<Event> {
        let mut event = Event::new(EventKind::Modify(notify::event::ModifyKind::Any));
        event.paths = paths;
        Ok(event)
    }

    #[test]
    fn a_burst_past_a_thousand_paths_is_told_as_everything_and_git_churn_says_nothing() {
        let root = PathBuf::from("/watched root");
        let spellings = vec![root.clone()];
        let mut burst = Burst::default();

        let churn = modified(vec![root.join(".git").join("objects").join("ab")]);
        assert!(
            !gather(&mut burst, &spellings, churn),
            "git's churn is not worth telling"
        );
        let read = Event::new(EventKind::Access(notify::event::AccessKind::Any));
        assert!(
            !gather(&mut burst, &spellings, Ok(read)),
            "a read changes nothing"
        );
        assert!(burst.pending.is_empty() && !burst.overflow);

        let paths = (0..BURST_MAX).map(|n| root.join(format!("f{n}"))).collect();
        assert!(gather(&mut burst, &spellings, modified(paths)));
        assert_eq!(burst.pending.len(), BURST_MAX);
        assert!(!burst.overflow, "a thousand paths are still named");
        assert!(gather(
            &mut burst,
            &spellings,
            modified(vec![root.join("one more")])
        ));
        assert!(burst.overflow, "past a thousand, everything");
    }

    #[test]
    fn a_change_outside_every_spelling_of_the_root_or_an_error_is_told_as_everything() {
        let root = PathBuf::from("/watched root");
        let mut burst = Burst::default();
        assert!(gather(
            &mut burst,
            std::slice::from_ref(&root),
            modified(vec![PathBuf::from("/elsewhere/x")])
        ));
        assert!(burst.overflow);
        let mut burst = Burst::default();
        assert!(gather(
            &mut burst,
            &[root],
            Err(notify::Error::generic("lost"))
        ));
        assert!(burst.overflow);
    }

    #[test]
    fn a_client_watches_the_roots_it_names_and_leaves_none_when_it_goes() {
        let dirs = TestDirs::new();
        let one = dirs.folder("one");
        let two = dirs.folder("two");
        let watches = FileWatches::new(Arc::new(|_, _, _| {}));
        let root = |path: &Path, key: &str| WatchedRoot {
            root: path.to_path_buf(),
            key: key.to_owned(),
            is_deep: true,
        };
        let client = ClientId(1);
        let other = ClientId(2);
        watches.set(client, vec![root(&one, "one"), root(&two, "two")]);
        watches.set(other, vec![root(&one, "one")]);
        assert_eq!(watches.watching(client), vec!["one", "two"]);
        watches.set(client, vec![root(&two, "two")]);
        assert_eq!(watches.watching(client), vec!["two"], "one is let go");
        assert_eq!(
            watches.watching(other),
            vec!["one"],
            "another client's watch stays"
        );
        watches.set(client, vec![root(&dirs.root().join("not there"), "gone")]);
        assert!(
            watches.watching(client).is_empty(),
            "a root that cannot be watched is skipped"
        );
        watches.set(client, vec![root(&two, "two")]);
        watches.forget(client);
        assert!(watches.watching(client).is_empty());
        watches.forget(other);
        assert!(watches.watching(other).is_empty());
    }

    #[test]
    fn a_file_that_was_read_is_told_of_while_its_writer_still_has_it() {
        use std::io::Write as _;
        use std::sync::mpsc;

        let dirs = TestDirs::new();
        let folder = dirs.folder("task outputs");
        let output = folder.join("b1.output");
        let mut writer = std::fs::File::create(&output).unwrap();
        let (tell, told) = mpsc::channel();
        let watches = FileWatches::new(Arc::new(move |client, _, change: &FilesChange| {
            let _ = tell.send((client, change.paths.clone()));
        }));
        // Only this test looks.
        lock(&watches.clients).is_looking = true;
        let watch = |is_deep| {
            vec![WatchedRoot {
                root: folder.clone(),
                key: "outputs".into(),
                is_deep,
            }]
        };
        let client = ClientId(1);
        watches.reading(client, &output);
        assert!(!look(&watches.clients), "read, but nothing is watched");
        watches.set(client, watch(false));

        for line in ["one", "two"] {
            writeln!(writer, "{line}").unwrap();
            assert!(look(&watches.clients));
            let next = told.recv_timeout(crate::testkit::PATIENCE).unwrap();
            assert_eq!(next, (client, Some(vec!["b1.output".into()])));
        }

        // Below a folder that is watched for the files in it, nothing is.
        let deeper = dirs.folder("task outputs/more").join("b2.output");
        std::fs::write(&deeper, "").unwrap();
        watches.forget(client);
        watches.reading(client, &deeper);
        watches.set(client, watch(false));
        assert!(!look(&watches.clients));
        watches.set(client, watch(true));
        assert!(look(&watches.clients));
        watches.set(client, Vec::new());
        assert!(!look(&watches.clients), "let go, it is not looked at");
    }
}
