//! Codex's own records of its live sessions, read.
//!
//! A `codex` TUI is a client of a server: the app-server daemon it starts on
//! demand and every later TUI shares (or, run with `--no-daemon`, one of its
//! own). The server holds each thread it has loaded, and records that as
//! `<CODEX_HOME>/thread-writer-locks/<thread id>.lock`, a file it keeps a
//! lock on while the thread is loaded. A file nobody holds is not a live
//! thread: a server that died, or let a thread go, can leave its file.
//! Which process holds one is asked of the OS without opening or locking it
//! ([`FileHolders`]), so a thread being loaded at that instant is never in
//! Floti's way. Codex 0.177.3 lets a thread go about a minute after the last
//! TUI showing it ends, and its record lasts that long.
//!
//! Nothing records which TUI shows a thread, so the process a record names
//! is the server's: shared between the sessions it holds, and no session's
//! own ([`LiveRecord::shared_process`]). A session's key is its thread id.
//!
//! Its folder comes from the thread's row in `state_<n>.sqlite` (`threads`:
//! `cwd`, `source`, `cli_version`, `created_at_ms`), read only, the highest
//! `<n>` there is, and only while a thread is held and Codex has the database
//! open ([`state_database`]); otherwise the folder is unknown. Codex writes the row from the thread's first message on;
//! before that the record says so ([`LiveRecord::details_pending`]). The
//! row's `name` is not read: Codex fills it itself with a summary of the
//! conversation, and nothing tells a name the user gave from that. Nor is its
//! title, preview or first message. A thread whose `source` is not a word (a
//! sub-agent's or a reviewer's, `{"subagent":...}`) belongs to another
//! session and is not listed.
//!
//! The registry reads nothing else under `CODEX_HOME`: not `auth.json`, not
//! `.sandbox-secrets`, not the rollouts.
//!
//! Asking the OS costs a Restart Manager session on Windows, so the registry
//! is read on a cadence of its own ([`EVERY`], by [`Cached`]), off the
//! activity pass every backend's status rides on, which reads its last
//! answer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use floti_protocol::Knowable;
use rusqlite::{Connection, OpenFlags, params_from_iter};

use crate::agent::LiveRecord;
use crate::platform::file_holders::FileHolders;

/// The folder of lock files, under `CODEX_HOME`.
pub const LOCKS_DIR: &str = "thread-writer-locks";

/// How often the registry is read again.
pub const EVERY: Duration = Duration::from_secs(3);

/// How long a read of the state database waits on Codex writing it.
const BUSY_WAIT: Duration = Duration::from_millis(200);

/// What a thread's row says, as far as the registry reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ThreadRow {
    cwd: Option<String>,
    source: Option<String>,
    version: Option<String>,
    created_at_ms: Option<u64>,
}

/// Every live Codex session under `config_dir`. No lock folder is a Codex
/// that has never loaded a thread: known, and empty. Unknown when the folder
/// cannot be read or the OS cannot say who holds a file in it.
pub fn registry(config_dir: &Path, holders: &dyn FileHolders) -> Knowable<Vec<LiveRecord>> {
    let dir = config_dir.join(LOCKS_DIR);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Knowable::Known(Vec::new());
        }
        Err(_) => return Knowable::Unknown,
    };
    let mut locks = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some((file, thread)) = lock_file(&path) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        locks.push((file, thread, path));
    }
    // One question over every file first: Codex leaves files it let go, and
    // asking each costs a Restart Manager session on Windows.
    let paths: Vec<&Path> = locks.iter().map(|(.., path)| path.as_path()).collect();
    match holders.any_held(&paths) {
        Knowable::Known(true) => {}
        Knowable::Known(false) => return Knowable::Known(Vec::new()),
        Knowable::Unknown => return Knowable::Unknown,
    }
    let mut held = Vec::new();
    for (file, thread, path) in locks {
        let Knowable::Known(mut by) = holders.holders(&path) else {
            return Knowable::Unknown;
        };
        by.sort_by_key(|holder| holder.pid);
        let Some(holder) = by.into_iter().next() else {
            continue;
        };
        held.push((file, thread, path, holder));
    }
    if held.is_empty() {
        return Knowable::Known(Vec::new());
    }
    held.sort_by(|a, b| a.0.cmp(&b.0));

    let threads: Vec<&str> = held.iter().map(|(_, thread, ..)| thread.as_str()).collect();
    let rows = state_database(config_dir).and_then(|db| thread_rows(&db, &threads));
    let mut live = Vec::with_capacity(held.len());
    for (file, thread, path, holder) in held {
        let row = rows.as_ref().and_then(|rows| rows.get(&thread));
        if row.is_some_and(|row| !row.source.as_deref().is_none_or(is_word)) {
            continue;
        }
        live.push(LiveRecord {
            file,
            key: thread.clone(),
            pid: holder.pid,
            shared_process: true,
            // No row where the rows could be read: Codex has not written it
            // yet. Where they could not, the folder is unknown, not pending.
            details_pending: rows.is_some() && row.is_none(),
            proc_start: holder.started,
            conversation_id: Some(thread),
            cwd: row.and_then(|row| row.cwd.clone()),
            name: None,
            version: row.and_then(|row| row.version.clone()),
            entrypoint: row.and_then(|row| row.source.clone()),
            started_at_ms: row
                .and_then(|row| row.created_at_ms)
                .or_else(|| created_ms(&path)),
            activity: None,
            waiting_for: None,
            status_since_ms: None,
            background: None,
        });
    }
    Knowable::Known(live)
}

/// A read of the registry, run by [`Cached`] on its cadence.
type Read = Box<dyn FnOnce() + Send>;

/// Runs a read: on a thread of its own in the host, in place in a test.
/// False when it could not be started.
type Runner = Box<dyn Fn(Read) -> bool + Send + Sync>;

/// What [`Cached`] last read, and whether a read is under way.
#[derive(Default)]
struct Answer {
    records: Option<Knowable<Vec<LiveRecord>>>,
    read_at: Option<Instant>,
    reading: bool,
}

/// The registry read every [`EVERY`] at most, off the caller's thread. A
/// caller gets the last answer at once; the first is read in place, so a
/// host's first pass has one.
pub struct Cached {
    config_dir: PathBuf,
    holders: Arc<dyn FileHolders>,
    every: Duration,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
    run: Runner,
    answer: Arc<Mutex<Answer>>,
}

impl std::fmt::Debug for Cached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cached")
            .field("config_dir", &self.config_dir)
            .field("every", &self.every)
            .finish_non_exhaustive()
    }
}

impl Cached {
    /// Codex's registry under `config_dir`, as the OS says who holds its
    /// files, read every [`EVERY`] on a thread of its own.
    pub fn new(config_dir: PathBuf, holders: Arc<dyn FileHolders>) -> Self {
        Self::with(
            config_dir,
            holders,
            EVERY,
            Box::new(Instant::now),
            Box::new(|read: Read| {
                std::thread::Builder::new()
                    .name("codex-registry".into())
                    .spawn(read)
                    .is_ok()
            }),
        )
    }

    /// As [`Cached::new`], with the cadence, the clock and how a read runs
    /// given.
    fn with(
        config_dir: PathBuf,
        holders: Arc<dyn FileHolders>,
        every: Duration,
        clock: Box<dyn Fn() -> Instant + Send + Sync>,
        run: Runner,
    ) -> Self {
        Self {
            config_dir,
            holders,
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
        let config_dir = self.config_dir.clone();
        let holders = Arc::clone(&self.holders);
        let into = Arc::clone(&self.answer);
        let read = move || {
            let records = registry(&config_dir, holders.as_ref());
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

/// The file's name and its thread id, for a `<thread>.lock` file; `None` for
/// anything else, Codex's own `.coordination.lock` included.
fn lock_file(path: &Path) -> Option<(String, String)> {
    let file = path.file_name()?.to_str()?;
    let stem = file
        .len()
        .checked_sub(".lock".len())
        .filter(|&at| file.is_char_boundary(at) && file[at..].eq_ignore_ascii_case(".lock"))
        .map(|at| &file[..at])?;
    let is_thread = !stem.is_empty()
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    is_thread.then(|| (file.to_owned(), stem.to_ascii_lowercase()))
}

/// Whether a thread's `source` is a plain word (`cli`, `exec`, `vscode`),
/// as a session's is; a sub-agent's is JSON.
fn is_word(source: &str) -> bool {
    !source.is_empty()
        && source
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The newest `state_<n>.sqlite` under `config_dir`, opened read only, and
/// only while Codex has it open: `None` otherwise. Codex keeps it in WAL
/// mode, and a reader that opens it while nobody has it open makes its
/// `-wal` and `-shm` files and, read only, leaves them behind, a write into
/// Codex's folder. While Codex has it open both are there, and a reader only
/// takes read locks in them.
fn state_database(config_dir: &Path) -> Option<Connection> {
    let newest: PathBuf = std::fs::read_dir(config_dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            let number: u32 = name
                .strip_prefix("state_")?
                .strip_suffix(".sqlite")?
                .parse()
                .ok()?;
            Some((number, entry.path()))
        })
        .max_by_key(|(number, _)| *number)?
        .1;
    let beside = |suffix: &str| {
        let mut name = newest.clone().into_os_string();
        name.push(suffix);
        PathBuf::from(name).is_file()
    };
    if !(beside("-wal") && beside("-shm")) {
        return None;
    }
    let db = Connection::open_with_flags(
        newest,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    db.busy_timeout(BUSY_WAIT).ok()?;
    Some(db)
}

/// The rows of `threads` in `db`, by id: `None` when the table cannot be
/// read in the shape this reads.
fn thread_rows(db: &Connection, threads: &[&str]) -> Option<HashMap<String, ThreadRow>> {
    let mut rows = HashMap::new();
    if threads.is_empty() {
        return Some(rows);
    }
    let marks = vec!["?"; threads.len()].join(",");
    let mut query = db
        .prepare(&format!(
            "SELECT id, cwd, source, cli_version, created_at_ms FROM threads WHERE lower(id) IN ({marks})"
        ))
        .ok()?;
    let found = query
        .query_map(params_from_iter(threads.iter()), |row| {
            let id: String = row.get(0)?;
            let text = |at: usize| -> rusqlite::Result<Option<String>> {
                Ok(row
                    .get::<_, Option<String>>(at)?
                    .filter(|text| !text.is_empty()))
            };
            Ok((
                id.to_ascii_lowercase(),
                ThreadRow {
                    cwd: text(1)?.map(|cwd| plain_path(&cwd)),
                    source: text(2)?,
                    version: text(3)?,
                    created_at_ms: row
                        .get::<_, Option<i64>>(4)?
                        .and_then(|ms| u64::try_from(ms).ok()),
                },
            ))
        })
        .ok()?;
    for row in found {
        let (id, row) = row.ok()?;
        rows.insert(id, row);
    }
    Some(rows)
}

/// A folder as a person writes it: Codex keeps Windows folders in their
/// long-path form, `\\?\C:\work` and `\\?\UNC\server\share`.
fn plain_path(path: &str) -> String {
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
}

/// When the lock file was made, epoch ms: when its thread was loaded, for a
/// thread with no row yet.
fn created_ms(path: &Path) -> Option<u64> {
    let metadata = std::fs::metadata(path).ok()?;
    let at = metadata.created().or_else(|_| metadata.modified()).ok()?;
    u64::try_from(at.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

#[cfg(test)]
mod tests;
