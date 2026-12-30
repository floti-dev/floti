//! What kind of drive a folder is on, for what reads a lot from it.
//!
//! Nothing calls this yet but its tests.

pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(test)]
mod tests;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::path::Path;

/// The OS's side of it.
pub trait Drives: Send + Sync {
    /// What the drive `folder` is on is, or `None` when it could not be
    /// looked at, as when the folder is not there. A disk that is asleep can
    /// be slow to answer, so it is not for a thread that must not wait.
    fn medium(&self, folder: &Path) -> Option<Medium>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Medium {
    HardDisk,
    SolidState,
    /// The drive does not say: it is on the network, behind a USB bridge or a
    /// RAID, or virtual.
    Unsaid,
}

/// The bus numbers of Windows' `STORAGE_BUS_TYPE` behind which there is no
/// one drive to speak of: iSCSI, RAID, virtual, file-backed virtual and
/// Storage Spaces.
const NO_ONE_DRIVE: [i32; 5] = [9, 8, 14, 15, 16];

const BUS_NVME: i32 = 17;

/// What Windows' bus and seek penalty make of a drive.
pub fn from_windows(bus: Option<i32>, seek_penalty: Option<bool>) -> Medium {
    match (bus, seek_penalty) {
        (Some(bus), _) if NO_ONE_DRIVE.contains(&bus) => Medium::Unsaid,
        (_, Some(true)) => Medium::HardDisk,
        (_, Some(false)) | (Some(BUS_NVME), None) => Medium::SolidState,
        _ => Medium::Unsaid,
    }
}

/// What macOS's `Physical Interconnect` and `Medium Type` make of a drive.
pub fn from_macos(interconnect: Option<&str>, medium: Option<&str>) -> Medium {
    match medium {
        _ if interconnect == Some("Virtual Interface") => Medium::Unsaid,
        Some("Solid State") => Medium::SolidState,
        Some("Rotational") => Medium::HardDisk,
        _ => Medium::Unsaid,
    }
}
