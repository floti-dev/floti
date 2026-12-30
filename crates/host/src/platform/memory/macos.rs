//! Memory on macOS. Free are the pages nobody uses, those that hold a file and
//! those a program said may go. What it calls inactive holds programs' own
//! memory too, and is not counted.

use std::mem::MaybeUninit;

use super::Memory;

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Memory for Native {
    fn total(&self) -> Option<u64> {
        let mut total = 0u64;
        let mut size = size_of_val(&total);
        // SAFETY: the name ends in a zero, `total` is a valid place for the
        // answer and `size` says how large it is.
        let answered = unsafe {
            let place = (&raw mut total).cast();
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                place,
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (answered == 0).then_some(total)
    }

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
        // The free pages have those read ahead from files among them, which
        // are counted as a file's.
        let unused = found.free_count.saturating_sub(found.speculative_count);
        let pages = u64::from(unused)
            + u64::from(found.external_page_count)
            + u64::from(found.purgeable_count);
        (answered == libc::KERN_SUCCESS).then_some(pages * page)
    }
}
