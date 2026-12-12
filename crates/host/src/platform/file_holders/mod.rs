//! Which processes hold a file, asked of the OS without opening or locking
//! the file: how an agent's lock file says whether the session it stands for
//! is live (Codex's `thread-writer-locks/<thread>.lock`, held while its
//! server has the thread loaded). Taking the lock to test it would be a write
//! into the agent's own protocol, and a session starting at that instant
//! would fail to take it.
//!
//! - Windows: the Restart Manager (`RmGetList`), which names each process
//!   with the file open, with its start time, read-only. A session of it
//!   costs tens of milliseconds, so many files are asked in one.
//! - Linux: `/proc/locks`, which names the process holding each lock by the
//!   device and inode of its file.
//! - macOS: no implementation yet, so Unknown.
//!
//! "Could not ask" is Unknown and "nobody holds it" is empty; the two are
//! never merged.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::path::Path;

use floti_protocol::Knowable;

/// One process holding a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    /// When it started, in the OS's own count (a FILETIME on Windows), which
    /// keeps a reused pid from passing for it; `None` where the OS's answer
    /// carries none.
    pub started: Option<String>,
}

/// The OS's way to say which processes hold a file.
pub trait FileHolders: Send + Sync {
    /// Every process holding `path`: with it open on Windows, with a lock on
    /// it on Linux. Empty when none does or the file is gone; Unknown when
    /// the OS could not be asked.
    fn holders(&self, path: &Path) -> Knowable<Vec<Holder>>;

    /// Whether any process holds any of `paths`, in one question where the
    /// OS can answer it so: a caller asks this first and asks file by file
    /// only when it is true. Unknown when the OS could not be asked.
    fn any_held(&self, paths: &[&Path]) -> Knowable<bool> {
        for path in paths {
            match self.holders(path) {
                Knowable::Known(holders) if holders.is_empty() => {}
                Knowable::Known(_) => return Knowable::Known(true),
                Knowable::Unknown => return Knowable::Unknown,
            }
        }
        Knowable::Known(false)
    }
}

/// The pids `/proc/locks` names as holding a lock on the file at `device`
/// (major and minor) and `inode`. A line for a process waiting on a lock
/// (`->`) holds nothing, and one with no pid (an open file description's
/// lock, `-1`) names no process.
pub fn proc_locks_holders(text: &str, device: (u32, u32), inode: u64) -> Vec<u32> {
    let mut pids = Vec::new();
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        // `1: FLOCK  ADVISORY  WRITE 1234 08:01:5678 0 EOF`, and a waiter's
        // `1: -> FLOCK ...`.
        if fields.next().is_none() {
            continue;
        }
        let Some(kind) = fields.next() else { continue };
        if kind == "->" {
            continue;
        }
        let (Some(_mode), Some(_access), Some(pid), Some(file)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        let mut parts = file.split(':');
        let (Some(major), Some(minor), Some(number), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let read = (
            u32::from_str_radix(major, 16),
            u32::from_str_radix(minor, 16),
            number.parse::<u64>(),
        );
        if let (Ok(major), Ok(minor), Ok(number)) = read
            && (major, minor) == device
            && number == inode
            && pid > 0
            && !pids.contains(&pid)
        {
            pids.push(pid);
        }
    }
    pids
}
