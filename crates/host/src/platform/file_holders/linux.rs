//! Who holds a file on Linux: the locks `/proc/locks` lists on its device and
//! inode. Only a lock counts; a process with the file open and no lock on it
//! does not.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use floti_protocol::Knowable;

use super::{FileHolders, Holder, proc_locks_holders};

pub struct Native;

impl FileHolders for Native {
    fn holders(&self, path: &Path) -> Knowable<Vec<Holder>> {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Knowable::Known(Vec::new());
            }
            Err(_) => return Knowable::Unknown,
        };
        let Ok(text) = std::fs::read_to_string("/proc/locks") else {
            return Knowable::Unknown;
        };
        let dev = metadata.dev();
        let device = (libc::major(dev), libc::minor(dev));
        Knowable::Known(
            proc_locks_holders(&text, device, metadata.ino())
                .into_iter()
                .map(|pid| Holder { pid, started: None })
                .collect(),
        )
    }
}
