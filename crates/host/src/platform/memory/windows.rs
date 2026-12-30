//! Memory on Windows.

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::Memory;

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

/// What Windows says of its memory now.
fn status() -> Option<MEMORYSTATUSEX> {
    let mut found = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `found` is a valid place for the answer and says its size.
    let answered = unsafe { GlobalMemoryStatusEx(&mut found) };
    (answered != 0).then_some(found)
}

impl Memory for Native {
    fn total(&self) -> Option<u64> {
        status().map(|found| found.ullTotalPhys)
    }

    fn free(&self) -> Option<u64> {
        // What may still be promised is less where the page file is small.
        status().map(|found| found.ullAvailPhys.min(found.ullAvailPageFile))
    }
}
