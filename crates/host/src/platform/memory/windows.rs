//! Memory on Windows.

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::Memory;

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Memory for Native {
    fn total(&self) -> Option<u64> {
        let mut found = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `found` is a valid place for the answer and says its size.
        let answered = unsafe { GlobalMemoryStatusEx(&mut found) };
        (answered != 0).then_some(found.ullTotalPhys)
    }
}
