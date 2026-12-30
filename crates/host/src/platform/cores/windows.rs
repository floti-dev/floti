//! The cores on Windows.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationAll,
};

use super::{Cores, Processors, records};

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Processors for Native {
    fn cores(&self) -> Option<Cores> {
        let mut size = 0u32;
        // SAFETY: with no buffer it says the size it needs.
        let answered =
            unsafe { GetLogicalProcessorInformationEx(RelationAll, null_mut(), &mut size) };
        // SAFETY: it only reads the thread's last error.
        if answered != 0 || unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
            return None;
        }
        // Of 64-bit words, so that the records in it are aligned.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer holds `size` bytes.
        let answered = unsafe {
            GetLogicalProcessorInformationEx(RelationAll, buffer.as_mut_ptr().cast(), &mut size)
        };
        if answered == 0 {
            return None;
        }
        // SAFETY: it wrote `size` bytes at the buffer's start.
        let bytes =
            unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size as usize) };
        records::parse(bytes)
    }
}
