//! The drive on Windows: the volume the folder is on is asked its bus and
//! whether it has a seek penalty. The volume is opened for no access, which
//! needs no elevation and reads nothing of it.

use std::fs::OpenOptions;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetVolumeNameForVolumeMountPointW,
    GetVolumePathNameW,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_ID, STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
    StorageDeviceSeekPenaltyProperty,
};
use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOTE;

use super::{Drives, Medium, from_windows};

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

/// Longer than a volume's mount point or name is.
const PATH_UNITS: usize = 1024;

/// The part of `text` before its zero.
fn until_zero(text: &[u16]) -> &[u16] {
    let end = text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len());
    &text[..end]
}

impl Drives for Native {
    fn medium(&self, folder: &Path) -> Option<Medium> {
        // Follows the links, so that the drive is the one the files are on.
        let folder = std::fs::canonicalize(folder).ok()?;
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        if folder.to_string_lossy().starts_with(r"\\?\UNC\") {
            return Some(Medium::Unsaid);
        }
        let mut mount = [0u16; PATH_UNITS];
        // SAFETY: `path` ends in a zero and `mount` holds the units given.
        let found =
            unsafe { GetVolumePathNameW(path.as_ptr(), mount.as_mut_ptr(), PATH_UNITS as u32) };
        if found == 0 {
            return None;
        }
        // SAFETY: `mount` ends in a zero.
        if unsafe { GetDriveTypeW(mount.as_ptr()) } == DRIVE_REMOTE {
            return Some(Medium::Unsaid);
        }
        let mut name = [0u16; PATH_UNITS];
        // SAFETY: `mount` ends in a zero and `name` holds the units given.
        let named = unsafe {
            GetVolumeNameForVolumeMountPointW(mount.as_ptr(), name.as_mut_ptr(), PATH_UNITS as u32)
        };
        if named == 0 {
            return Some(Medium::Unsaid);
        }
        // With its last `\` it names the volume's root folder, without it the
        // volume.
        let name = until_zero(&name);
        let name = name.strip_suffix(&[u16::from(b'\\')]).unwrap_or(name);
        let volume = OpenOptions::new()
            .access_mode(0)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(PathBuf::from(std::ffi::OsString::from_wide(name)))
            .ok()?;
        let handle = volume.as_raw_handle();
        // SAFETY: each type is the one the property is answered with.
        let (device, penalty) = unsafe {
            (
                query::<STORAGE_DEVICE_DESCRIPTOR>(handle, StorageDeviceProperty),
                query::<DEVICE_SEEK_PENALTY_DESCRIPTOR>(handle, StorageDeviceSeekPenaltyProperty),
            )
        };
        Some(from_windows(
            device.map(|device| device.BusType),
            penalty.map(|penalty| penalty.IncursSeekPenalty),
        ))
    }
}

/// What the storage driver answers for one property.
///
/// # Safety
/// `T` must be the descriptor of `property`, and all zeros a valid value of
/// it.
unsafe fn query<T>(handle: *mut std::ffi::c_void, property: STORAGE_PROPERTY_ID) -> Option<T> {
    let asked = STORAGE_PROPERTY_QUERY {
        PropertyId: property,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    // SAFETY: all zeros is a value of `T`, as the caller says.
    let mut answer: T = unsafe { std::mem::zeroed() };
    let mut written = 0u32;
    // SAFETY: both places are valid for the sizes given, and the call ends
    // before it returns, as the handle is not opened for overlapped use.
    let answered = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const asked).cast(),
            size_of_val(&asked) as u32,
            (&raw mut answer).cast(),
            size_of::<T>() as u32,
            &mut written,
            null_mut(),
        )
    };
    // Something past the two sizes every answer starts with.
    (answered != 0 && written > 8).then_some(answer)
}
