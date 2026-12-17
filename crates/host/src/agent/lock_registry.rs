//! What a registry built on an agent's lock files shares: the lock files of
//! a folder that a process holds, asked of the OS without opening or locking
//! them ([`held_locks`]), and a registry read on a cadence of its own, off
//! the activity pass every backend's status rides on ([`Cached`]).
//!
//! Codex records a loaded thread as `thread-writer-locks/<thread>.lock` and
//! Antigravity a live TUI as `presence/<conversation>.lock`; both keep the
//! file after it is let go, so only a held one is live. Asking the OS who
//! holds a file costs a Restart Manager session on Windows, so the folder is
//! asked about in one question first, and file by file only when that says
//! any is held.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use floti_protocol::Knowable;

use crate::agent::LiveRecord;
use crate::platform::file_holders::{FileHolders, Holder};

/// One held lock file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldLock {
    /// The file's name.
    pub file: String,
    /// What it stands for, from its name, lowercased: a thread or a
    /// conversation id.
    pub id: String,
    pub path: PathBuf,
    /// The holder with the lowest pid, when more than one holds it.
    pub holder: Holder,
}

/// Every `<id>.lock` file in `dir` a process holds, by file name. No folder
/// is an agent that has never made one: known, and empty. Unknown when the
/// folder cannot be read or the OS cannot say who holds a file in it.
pub fn held_locks(dir: &Path, holders: &dyn FileHolders) -> Knowable<Vec<HeldLock>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Knowable::Known(Vec::new());
        }
        Err(_) => return Knowable::Unknown,
    };
    let mut locks = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some((file, id)) = lock_file(&path) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        locks.push((file, id, path));
    }
    let paths: Vec<&Path> = locks.iter().map(|(.., path)| path.as_path()).collect();
    match holders.any_held(&paths) {
        Knowable::Known(true) => {}
        Knowable::Known(false) => return Knowable::Known(Vec::new()),
        Knowable::Unknown => return Knowable::Unknown,
    }
    let mut held = Vec::new();
    for (file, id, path) in locks {
        let Knowable::Known(mut by) = holders.holders(&path) else {
            return Knowable::Unknown;
        };
        by.sort_by_key(|holder| holder.pid);
        let Some(holder) = by.into_iter().next() else {
            continue;
        };
        held.push(HeldLock {
            file,
            id,
            path,
            holder,
        });
    }
    held.sort_by(|a, b| a.file.cmp(&b.file));
    Knowable::Known(held)
}

/// The file's name and its id, for an `<id>.lock` file whose id is letters,
/// digits, `-` and `_`; `None` for anything else, Codex's own
/// `.coordination.lock` included.
fn lock_file(path: &Path) -> Option<(String, String)> {
    let file = path.file_name()?.to_str()?;
    let stem = file
        .len()
        .checked_sub(".lock".len())
        .filter(|&at| file.is_char_boundary(at) && file[at..].eq_ignore_ascii_case(".lock"))
        .map(|at| &file[..at])?;
    let is_id = !stem.is_empty()
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    is_id.then(|| (file.to_owned(), stem.to_ascii_lowercase()))
}

/// When a file was made, epoch ms: when the agent took the lock it stands
/// for, for a record that says nothing sooner.
pub fn created_ms(path: &Path) -> Option<u64> {
    let metadata = std::fs::metadata(path).ok()?;
    let at = metadata.created().or_else(|_| metadata.modified()).ok()?;
    u64::try_from(at.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

/// How often a [`Cached`] registry is read again.
pub const EVERY: Duration = Duration::from_secs(3);

/// A read of the registry, run by [`Cached`] on its cadence.
pub type Read = Box<dyn FnOnce() + Send>;

/// Runs a read: on a thread of its own in the host, in place in a test.
/// False when it could not be started.
pub type Runner = Box<dyn Fn(Read) -> bool + Send + Sync>;

/// What reads the registry once.
pub type Reader = Arc<dyn Fn() -> Knowable<Vec<LiveRecord>> + Send + Sync>;

/// What [`Cached`] last read, and whether a read is under way.
#[derive(Default)]
struct Answer {
    records: Option<Knowable<Vec<LiveRecord>>>,
    read_at: Option<Instant>,
    reading: bool,
}

/// A registry read every [`EVERY`] at most, off the caller's thread. A
/// caller gets the last answer at once; the first is read in place, so a
/// host's first pass has one.
pub struct Cached {
    read: Reader,
    every: Duration,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
    run: Runner,
    answer: Arc<Mutex<Answer>>,
}

impl std::fmt::Debug for Cached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cached")
            .field("every", &self.every)
            .finish_non_exhaustive()
    }
}

impl Cached {
    /// `read`, every [`EVERY`], on a thread named `thread`.
    pub fn new(read: Reader, thread: &'static str) -> Self {
        Self::with(
            read,
            EVERY,
            Box::new(Instant::now),
            Box::new(move |read: Read| {
                std::thread::Builder::new()
                    .name(thread.into())
                    .spawn(read)
                    .is_ok()
            }),
        )
    }

    /// As [`Cached::new`], with the cadence, the clock and how a read runs
    /// given.
    pub fn with(
        read: Reader,
        every: Duration,
        clock: Box<dyn Fn() -> Instant + Send + Sync>,
        run: Runner,
    ) -> Self {
        Self {
            read,
            every,
            clock,
            run,
            answer: Arc::default(),
        }
    }

    /// The last answer, a read started when it is older than the cadence.
    pub fn get(&self) -> Knowable<Vec<LiveRecord>> {
        let now = (self.clock)();
        let first = {
            let mut answer = self.answer.lock().unwrap_or_else(PoisonError::into_inner);
            let due = answer
                .read_at
                .is_none_or(|at| now.saturating_duration_since(at) >= self.every);
            if !due || answer.reading {
                return answer.records.clone().unwrap_or(Knowable::Unknown);
            }
            answer.reading = true;
            answer.records.is_none()
        };
        let reader = Arc::clone(&self.read);
        let into = Arc::clone(&self.answer);
        let read = move || {
            let records = reader();
            let mut answer = into.lock().unwrap_or_else(PoisonError::into_inner);
            *answer = Answer {
                records: Some(records),
                read_at: Some(now),
                reading: false,
            };
        };
        if first {
            read();
        } else if !(self.run)(Box::new(read)) {
            self.answer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .reading = false;
        }
        self.answer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .records
            .clone()
            .unwrap_or(Knowable::Unknown)
    }
}
