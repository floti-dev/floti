//! The drive on macOS: the device the folder's volume is mounted from, and
//! what its parents in the I/O Registry say of it.

use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::string::{CFString, CFStringRef};

use super::{Drives, Medium, from_macos};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOBSDNameMatching(main_port: u32, options: u32, name: *const c_char) -> CFDictionaryRef;
    fn IOServiceGetMatchingService(main_port: u32, matching: CFDictionaryRef) -> u32;
    fn IORegistryEntrySearchCFProperty(
        entry: u32,
        plane: *const c_char,
        key: CFStringRef,
        allocator: *const c_void,
        options: u32,
    ) -> CFTypeRef;
    fn IOObjectRelease(object: u32) -> i32;
}

/// `kIORegistryIterateRecursively | kIORegistryIterateParents`.
const UP_THE_TREE: u32 = 0x1 | 0x2;

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Drives for Native {
    fn medium(&self, folder: &Path) -> Option<Medium> {
        let path = CString::new(folder.as_os_str().as_bytes()).ok()?;
        let mut found = MaybeUninit::<libc::statfs>::zeroed();
        // SAFETY: the path ends in a zero and `found` is a valid place for the
        // answer. All zeros is a valid value.
        let (answered, found) = unsafe {
            let answered = libc::statfs(path.as_ptr(), found.as_mut_ptr());
            (answered, found.assume_init())
        };
        if answered != 0 {
            return None;
        }
        if found.f_flags & libc::MNT_LOCAL as u32 == 0 {
            return Some(Medium::Unsaid);
        }
        // SAFETY: the OS ends the name in a zero.
        let from = unsafe { CStr::from_ptr(found.f_mntfromname.as_ptr()) };
        let Some(device) = from.to_bytes().strip_prefix(b"/dev/") else {
            return Some(Medium::Unsaid);
        };
        let device = CString::new(device).ok()?;
        // SAFETY: the name ends in a zero. The dictionary made is taken by the
        // search, and 0 is the default port.
        let service =
            unsafe { IOServiceGetMatchingService(0, IOBSDNameMatching(0, 0, device.as_ptr())) };
        if service == 0 {
            return Some(Medium::Unsaid);
        }
        let interconnect = told(service, "Protocol Characteristics", "Physical Interconnect");
        let medium = told(service, "Device Characteristics", "Medium Type");
        // SAFETY: the service is ours and released once.
        unsafe { IOObjectRelease(service) };
        Some(from_macos(interconnect.as_deref(), medium.as_deref()))
    }
}

/// The string under `name` in the dictionary `property` of `service` or of
/// what it is part of.
fn told(service: u32, property: &str, name: &str) -> Option<String> {
    let property = CFString::new(property);
    // SAFETY: the service is held, the plane's name ends in a zero and the key
    // is a string. A null allocator is the default one.
    let found = unsafe {
        IORegistryEntrySearchCFProperty(
            service,
            c"IOService".as_ptr(),
            property.as_concrete_TypeRef(),
            std::ptr::null(),
            UP_THE_TREE,
        )
    };
    if found.is_null() {
        return None;
    }
    // SAFETY: the search gives a reference that is ours.
    let found = unsafe { CFType::wrap_under_create_rule(found) };
    let dictionary = found.downcast::<CFDictionary>()?;
    let name = CFString::new(name);
    let value = *dictionary.find(name.as_CFTypeRef())?;
    // SAFETY: a dictionary of the registry holds Core Foundation objects, and
    // this one is held for as long as the dictionary.
    let value = unsafe { CFType::wrap_under_get_rule(value) };
    Some(value.downcast::<CFString>()?.to_string())
}
