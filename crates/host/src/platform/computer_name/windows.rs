//! The computer's name on Windows: the device name Settings > System shows.
//! `%COMPUTERNAME%` is that name cut to 15 letters, in capitals.

use windows_sys::Win32::System::SystemInformation::{
    ComputerNamePhysicalDnsHostname, GetComputerNameExW,
};

use super::{ComputerName, named};

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl ComputerName for Native {
    fn read(&self) -> Option<String> {
        let mut buffer = [0u16; 256];
        let mut length = buffer.len() as u32;
        // SAFETY: the call writes at most `length` units into `buffer`, and
        // how many it wrote into `length`; both are alive for it.
        let read = unsafe {
            GetComputerNameExW(
                ComputerNamePhysicalDnsHostname,
                buffer.as_mut_ptr(),
                &mut length,
            )
        };
        if read == 0 {
            return None;
        }
        named(&String::from_utf16_lossy(buffer.get(..length as usize)?))
    }
}
