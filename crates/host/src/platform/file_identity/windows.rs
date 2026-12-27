//! Which file is which on Windows: its volume's serial number and its index
//! there, which a share of this computer answers as the disk does.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
};

use super::{FileIdentities, FileIdentity};

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl FileIdentities for Native {
    fn of(&self, file: &File) -> io::Result<FileIdentity> {
        let mut found = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open for as long as `file` is borrowed, and
        // `found` is a valid place for the answer.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut found) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(FileIdentity {
            volume: found.dwVolumeSerialNumber.into(),
            file: (u64::from(found.nFileIndexHigh) << 32) | u64::from(found.nFileIndexLow),
        })
    }

    fn at(&self, path: &Path) -> io::Result<FileIdentity> {
        // With no access asked for, nothing can be read through the handle.
        self.of(&OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn a_share_of_this_computer_names_the_same_file() {
        let dirs = TestDirs::new();
        let file = dirs.folder("a folder").join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let spelled = file.display().to_string();
        let share = format!(r"\\localhost\{}$\{}", &spelled[..1], &spelled[3..]);
        // Only where this account can reach the share.
        if let Ok(over) = Native.at(Path::new(&share)) {
            assert_eq!(over, Native.at(&file).unwrap());
        }
    }
}
