//! The cores on macOS, from `sysctl`. An Apple processor's kinds are its
//! performance levels, of which level 0 is the fastest.

use std::ffi::CString;

use super::{Cores, Level, Processors, from_apple, from_intel_mac};

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

/// The number under `name`, which `sysctl` gives in 4 or 8 bytes.
fn number(name: &str) -> Option<u64> {
    let name = CString::new(name).ok()?;
    let mut value = 0u64;
    let mut size = size_of_val(&value);
    // SAFETY: the name ends in a zero, `value` is a valid place for the answer
    // and `size` says how large it is. A shorter number fills its low bytes,
    // as these computers are little-endian.
    let answered = unsafe {
        let place = (&raw mut value).cast();
        libc::sysctlbyname(name.as_ptr(), place, &mut size, std::ptr::null_mut(), 0)
    };
    (answered == 0).then_some(value)
}

fn count(name: &str) -> Option<u32> {
    u32::try_from(number(name)?).ok()
}

impl Processors for Native {
    fn cores(&self) -> Option<Cores> {
        if number("hw.optional.arm64") != Some(1) {
            let one_cache = number("hw.packages") == Some(1)
                && number("hw.l3cachesize").is_some_and(|size| size > 0);
            return from_intel_mac(count("hw.physicalcpu")?, one_cache);
        }
        let levels = (0..count("hw.nperflevels")?)
            .map(|level| {
                Some(Level {
                    cores: count(&format!("hw.perflevel{level}.physicalcpu"))?,
                    per_cache: count(&format!("hw.perflevel{level}.cpusperl2")),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        from_apple(&levels)
    }
}
