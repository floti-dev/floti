//! Antigravity's own record of its live sessions, read.
//!
//! An `agy` TUI makes `<state root>/presence/<conversation id>.lock` as it
//! opens, before any prompt, and holds a byte-range lock on it until it
//! exits; the file stays behind after. So a held file is a live agy, with or
//! without a turn yet, and one nobody holds is not. Which process holds it
//! is asked of the OS without opening, writing or locking the file
//! ([`FileHolders`]), so a TUI opening at that instant is never in agy's way.
//! The holder is agy's own process, so the record is the session's own and
//! joins a hosted session by its pid.
//!
//! A record carries no start time. agy opens the same presence file again
//! when a conversation is resumed (`--conversation`), so the file's age is
//! the conversation's, not the process's, and would make a resumed hosted
//! session's own record look older than its launch. A held lock is never a
//! crashed run's leftover, so there is nothing for a start time to guard.
//!
//! Nothing else is read: not the conversation's SQLite store, its
//! transcript, `antigravity-oauth-token`, or any other file in the state
//! root. agy records no folder for a session where Floti reads it, so an
//! outside session's folder is unknown.
//!
//! Asking the OS costs a Restart Manager session on Windows, so the registry
//! is read on a cadence of its own ([`Cached`]), off the activity pass every
//! backend's status rides on, which reads its last answer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_protocol::Knowable;

use crate::agent::LiveRecord;
use crate::agent::lock_registry::{Cached, HeldLock, Reader, held_locks};
use crate::platform::file_holders::FileHolders;

/// The folder of presence locks, under agy's state root.
pub const PRESENCE_DIR: &str = "presence";

/// Every live agy whose state root is `state_dir`. No presence folder is an
/// agy that has never opened: known, and empty. Unknown when the folder
/// cannot be read or the OS cannot say who holds a file in it.
pub fn registry(state_dir: &Path, holders: &dyn FileHolders) -> Knowable<Vec<LiveRecord>> {
    let held = match held_locks(&state_dir.join(PRESENCE_DIR), holders) {
        Knowable::Known(held) => held,
        Knowable::Unknown => return Knowable::Unknown,
    };
    Knowable::Known(
        held.into_iter()
            .map(
                |HeldLock {
                     file, id, holder, ..
                 }| LiveRecord {
                    file,
                    key: id.clone(),
                    pid: holder.pid,
                    shared_process: false,
                    details_pending: false,
                    proc_start: holder.started,
                    conversation_id: Some(id),
                    cwd: None,
                    name: None,
                    version: None,
                    entrypoint: None,
                    started_at_ms: None,
                    activity: None,
                    waiting_for: None,
                    status_since_ms: None,
                    background: None,
                },
            )
            .collect(),
    )
}

/// agy's registry under `state_dir`, as `holders` says who holds its files,
/// read on [`Cached`]'s cadence on a thread of its own.
pub fn cached(state_dir: PathBuf, holders: Arc<dyn FileHolders>) -> Cached {
    Cached::new(reader(state_dir, holders), "antigravity-registry")
}

/// What reads agy's registry under `state_dir` once.
fn reader(state_dir: PathBuf, holders: Arc<dyn FileHolders>) -> Reader {
    Arc::new(move || registry(&state_dir, holders.as_ref()))
}

#[cfg(test)]
mod tests;
