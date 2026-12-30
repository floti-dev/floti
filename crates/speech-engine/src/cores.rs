//! The computer's processor cores: how many there are, and how many of them
//! are its fast ones, on a computer that has two kinds, and how many threads
//! that makes for a model.

/// The cores of this computer, not the two logical ones many of them are.
pub fn all() -> usize {
    num_cpus::get_physical()
}

/// How many of them are as fast as the fastest, or `None` when the system does
/// not say.
#[cfg(target_os = "macos")]
pub fn fast() -> Option<usize> {
    let mut cores: libc::c_int = 0;
    let mut size = size_of_val(&cores);
    // SAFETY: the name ends in a zero, and `size` is that of `cores`, which
    // the call writes an int to.
    let answer = unsafe {
        libc::sysctlbyname(
            c"hw.perflevel0.physicalcpu".as_ptr(),
            (&raw mut cores).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    usize::try_from(cores).ok().filter(|_| answer == 0)
}

/// How many of them are as fast as the fastest, or `None` when the system does
/// not say.
#[cfg(target_os = "windows")]
pub fn fast() -> Option<usize> {
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore,
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };

    let mut bytes = 0;
    // SAFETY: with no room given, it only says how much it needs.
    unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            std::ptr::null_mut(),
            &raw mut bytes,
        )
    };
    // In eights, as its records are aligned.
    let mut room = vec![0_u64; (bytes as usize).div_ceil(8)];
    let first = room
        .as_mut_ptr()
        .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
    // SAFETY: there is room for as many bytes as it was told.
    if unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, first, &raw mut bytes) }
        == 0
    {
        return None;
    }
    let mut speeds = Vec::new();
    let mut at = 0;
    while at < bytes as usize {
        // SAFETY: a record starts at `at`, which is inside what was written:
        // the first is at the start, and each says where the next begins.
        // Being asked about cores, the call writes the kind that describes one.
        let (size, speed) = unsafe {
            let record = first.byte_add(at);
            (
                (*record).Size,
                (*record).Anonymous.Processor.EfficiencyClass,
            )
        };
        if size == 0 {
            return None;
        }
        speeds.push(speed);
        at += size as usize;
    }
    let fastest = speeds.iter().max()?;
    Some(speeds.iter().filter(|speed| *speed == fastest).count())
}

/// How many of them are as fast as the fastest, or `None` when the system does
/// not say.
#[cfg(target_os = "linux")]
pub fn fast() -> Option<usize> {
    // Each core once, by the logical ones it is.
    let mut speeds = std::collections::BTreeMap::new();
    for cpu in std::fs::read_dir("/sys/devices/system/cpu").ok()?.flatten() {
        let read = |name: &str| std::fs::read_to_string(cpu.path().join(name)).ok();
        if let (Some(core), Some(speed)) = (read("topology/core_cpus_list"), read("cpu_capacity")) {
            speeds.insert(core, speed.trim().parse::<u32>().ok()?);
        }
    }
    // Two fast ones may differ a little.
    let fastest = *speeds.values().max()?;
    Some(
        speeds
            .values()
            .filter(|speed| **speed > fastest / 4 * 3)
            .count(),
    )
}

/// How many threads a model gets on this computer.
pub fn threads() -> usize {
    let cores = all();
    let allowed = std::thread::available_parallelism().map_or(1, usize::from);
    threads_for(cores, fast().unwrap_or(cores), allowed)
}

/// How many threads a model gets on a computer with so many `cores`, of which
/// `fast` are its fast ones, where this process may use `allowed` logical ones.
///
/// It is slower with two threads for each core, with more than eight, and with
/// slow cores beside four fast ones. Where there are fewer fast ones, slow ones
/// make up the four.
fn threads_for(cores: usize, fast: usize, allowed: usize) -> usize {
    fast.max(4).min(cores).min(allowed).clamp(1, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computer_has_cores_and_no_more_fast_ones_than_that() {
        let (fast, all) = (fast(), all());
        println!("{fast:?} of {all} cores are fast");
        assert!(all > 0);
        assert!(fast.is_none_or(|fast| (1..=all).contains(&fast)));
        // These two always say.
        assert!(fast.is_some() || cfg!(target_os = "linux"));
    }

    #[test]
    fn a_model_gets_a_thread_for_each_fast_core_and_eight_at_most() {
        assert_eq!(threads_for(6, 6, 12), 6);
        assert_eq!(threads_for(16, 16, 32), 8);
        assert_eq!(threads_for(8, 4, 8), 4);
        // Too few fast ones, and too few of any.
        assert_eq!(threads_for(10, 2, 12), 4);
        assert_eq!(threads_for(2, 2, 4), 2);
        // A container that may use less than the computer has.
        assert_eq!(threads_for(16, 16, 2), 2);
        assert_eq!(threads_for(0, 0, 0), 1);
    }
}
