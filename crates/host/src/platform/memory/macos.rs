//! Free memory on macOS: the pages nobody uses, and those the system would
//! take back first.

use std::mem::MaybeUninit;

use super::Memory;

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Memory for Native {
    // libc has these for good and names another crate for new ones.
    #[allow(deprecated)]
    fn free(&self) -> Option<u64> {
        let mut found = MaybeUninit::<libc::vm_statistics64>::zeroed();
        let mut size = libc::HOST_VM_INFO64_COUNT;
        // SAFETY: `found` is a valid place for the answer and `size` says how
        // large it is, in the units the call takes. All zeros is a valid value.
        let (answered, found) = unsafe {
            let host = libc::mach_host_self();
            let place = found.as_mut_ptr().cast();
            let answered = libc::host_statistics64(host, libc::HOST_VM_INFO64, place, &mut size);
            (answered, found.assume_init())
        };
        // SAFETY: it only answers a number.
        let page = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
        let pages = u64::from(found.free_count) + u64::from(found.inactive_count);
        (answered == libc::KERN_SUCCESS).then_some(pages * page)
    }
}
