//! Memory on macOS.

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
}
