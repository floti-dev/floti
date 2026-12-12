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
//! `<n>` there is. Codex writes the row from the thread's first message on;
//! before that the record says so ([`LiveRecord::details_pending`]). The
//! row's `name` is not read: Codex fills it itself with a summary of the
//! conversation, and nothing tells a name the user gave from that. Nor is its
//! title, preview or first message. A thread whose `source` is not a word (a
//! sub-agent's or a reviewer's, `{"subagent":...}`) belongs to another
//! session and is not listed.
//!
//! The registry reads nothing else under `CODEX_HOME`: not `auth.json`, not
//! `.sandbox-secrets`, not the rollouts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use floti_protocol::Knowable;
use rusqlite::{Connection, OpenFlags, params_from_iter};

use crate::agent::LiveRecord;
use crate::platform::file_holders::FileHolders;

/// The folder of lock files, under `CODEX_HOME`.
pub const LOCKS_DIR: &str = "thread-writer-locks";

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
    let mut held = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some((file, thread)) = lock_file(&path) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let Knowable::Known(mut by) = holders.holders(&path) else {
            return Knowable::Unknown;
        };
        by.sort_by_key(|holder| holder.pid);
        let Some(holder) = by.into_iter().next() else {
            continue;
        };
        held.push((file, thread, path, holder));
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

/// The newest `state_<n>.sqlite` under `config_dir`, opened read only.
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
