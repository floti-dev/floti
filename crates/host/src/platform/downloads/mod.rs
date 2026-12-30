//! What a big download needs of the disk: whether it fits, and, for a
//! program, that it may be run.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::fs::File;
use std::io;
use std::path::Path;

/// The OS's side of a download.
pub trait Downloads: Send + Sync {
    /// How many bytes the user may still write to the disk `folder` is on, or
    /// `None` when the OS would not say.
    fn free(&self, folder: &Path) -> Option<u64>;

    /// Waits until what was written to `file` is on the disk.
    fn flush(&self, file: &File) -> io::Result<()> {
        file.sync_data()
    }

    /// Lets the program at `path`, just downloaded, be run.
    fn let_run(&self, path: &Path) -> io::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::{Downloads, Native};
    use crate::testkit::TestDirs;

    #[test]
    fn a_folder_has_room_and_one_that_is_not_there_is_not_known() {
        let dirs = TestDirs::new();
        assert!(Native.free(dirs.root()).expect("its disk answers") > 0);
        assert_eq!(Native.free(&dirs.root().join("not there")), None);
    }

    #[test]
    fn a_program_is_let_run() {
        let dirs = TestDirs::new();
        let program = dirs.root().join("a program");
        std::fs::write(&program, "x").unwrap();
        Native.let_run(&program).unwrap();
    }
}
