//! Whether two names lead to one file: a hard link has a name of its own, and
//! a share of this computer names every file on it again.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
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

use std::fs::File;
use std::io;
use std::path::Path;

/// One file of this computer, whatever it is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    /// The volume or device it is on.
    pub volume: u64,
    /// Its number there.
    pub file: u64,
}

/// The OS's way to tell a file from every other.
pub trait FileIdentities {
    /// Which file `file` is.
    fn of(&self, file: &File) -> io::Result<FileIdentity>;

    /// Which file is at `path`, links followed. Nothing of it is read.
    fn at(&self, path: &Path) -> io::Result<FileIdentity>;
}
