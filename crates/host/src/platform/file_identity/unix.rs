//! Which file is which on macOS and Linux: its device and inode.

use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::{FileIdentities, FileIdentity};

/// The macOS and Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

fn identity(meta: &Metadata) -> FileIdentity {
    FileIdentity {
        volume: meta.dev(),
        file: meta.ino(),
    }
}

impl FileIdentities for Native {
    fn of(&self, file: &File) -> io::Result<FileIdentity> {
        Ok(identity(&file.metadata()?))
    }

    fn at(&self, path: &Path) -> io::Result<FileIdentity> {
        Ok(identity(&std::fs::metadata(path)?))
    }
}
