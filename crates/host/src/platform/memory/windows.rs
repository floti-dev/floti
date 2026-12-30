//! Free memory on Windows.

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::Memory;

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Memory for Native {
    fn free(&self) -> Option<u64> {
        let mut found = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `found` is a valid place for the answer and says its size.
        let answered = unsafe { GlobalMemoryStatusEx(&mut found) };
        // What may still be promised is less where the page file is small.
        (answered != 0).then(|| found.ullAvailPhys.min(found.ullAvailPageFile))
    }
}
