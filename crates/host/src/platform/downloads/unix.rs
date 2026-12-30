//! What macOS and Linux share: `statvfs` and a file's mode.

use std::ffi::CString;
use std::fs::{Permissions, set_permissions};
use std::io;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

// Its fields are narrower on macOS than on Linux.
#[allow(clippy::unnecessary_cast)]
pub fn free(folder: &Path) -> Option<u64> {
    let folder = CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut found = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `folder` ends with a zero and `found` is a valid place for the
    // answer; both outlive the call.
    if unsafe { libc::statvfs(folder.as_ptr(), found.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: the call that succeeded filled it in.
    let found = unsafe { found.assume_init() };
    Some(found.f_bavail as u64 * found.f_frsize as u64)
}

pub fn let_run(path: &Path) -> io::Result<()> {
    set_permissions(path, Permissions::from_mode(0o755))
}
