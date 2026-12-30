//! Downloads on Windows, where a file needs no leave to run.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

use super::Downloads;

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Downloads for Native {
    fn free(&self, folder: &Path) -> Option<u64> {
        let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        // SAFETY: `folder` ends with a zero and `free` is a valid place for
        // the answer; both outlive the call, which takes null for the rest.
        let answered = unsafe {
            GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, ptr::null_mut(), ptr::null_mut())
        };
        (answered != 0).then_some(free)
    }

    fn let_run(&self, _path: &Path) -> io::Result<()> {
        Ok(())
    }
}
