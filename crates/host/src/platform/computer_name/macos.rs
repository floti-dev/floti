//! The computer's name on macOS: the one in System Settings > General >
//! Sharing, or the host name without `.local` when that is not set.

use std::ffi::{CStr, c_char, c_void};
use std::ptr;

use super::{ComputerName, named, unix};

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl ComputerName for Native {
    fn read(&self) -> Option<String> {
        shared_name().or_else(|| {
            let host = unix::host_name()?;
            named(host.strip_suffix(".local").unwrap_or(&host))
        })
    }
}

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    fn SCDynamicStoreCopyComputerName(
        store: *const c_void,
        name_encoding: *mut u32,
    ) -> *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetCString(
        string: *const c_void,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> u8;
    fn CFRelease(object: *const c_void);
}

/// `kCFStringEncodingUTF8`.
const UTF_8: u32 = 0x0800_0100;

fn shared_name() -> Option<String> {
    let mut buffer: [c_char; 1024] = [0; 1024];
    // SAFETY: a null store has the call use one of its own, and a null
    // encoding asks for none. The string it answers is this function's to
    // release, once, after its last use.
    let written = unsafe {
        let name = SCDynamicStoreCopyComputerName(ptr::null(), ptr::null_mut());
        if name.is_null() {
            return None;
        }
        let written = CFStringGetCString(name, buffer.as_mut_ptr(), buffer.len() as isize, UTF_8);
        CFRelease(name);
        written
    };
    if written == 0 {
        return None;
    }
    // SAFETY: the call that succeeded ended what it wrote with a zero.
    let name = unsafe { CStr::from_ptr(buffer.as_ptr()) };
    named(name.to_str().ok()?)
}
