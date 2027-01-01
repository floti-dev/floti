//! Which of the computer's processors the models run on. Two threads on one
//! core get little more done than one, and threads that sleep between two steps
//! of a model are woken wherever there is room, beside each other on one core too.
//! So the system is asked for one processor of each fast core, behind one cache
//! where that has enough of them. It took a third off the wait and off the
//! processor time. It is a wish and no bond: with all of those taken, a thread
//! still runs elsewhere.

/// Asks for them, for as many threads, before any is started. Windows is the
/// only system that takes such a wish for a whole program, and elsewhere
/// nothing is done.
pub fn ask_for(threads: usize) {
    #[cfg(windows)]
    system::keep_to(&chosen(&system::processors(), threads));
    #[cfg(not(windows))]
    let _ = threads;
}

/// One that the system runs threads on, of which a core may have two.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cpu {
    id: u32,
    core: (u16, u8),
    /// Which of the largest caches it has.
    cache: (u16, u8),
    /// Higher is faster; the same where there is one kind of core.
    speed: u8,
}

/// Those that so many threads are kept to, or none when there are too few cores
/// to keep them apart.
#[cfg(any(windows, test))]
fn chosen(there: &[Cpu], threads: usize) -> Vec<u32> {
    let mut cores: Vec<Cpu> = Vec::new();
    for cpu in there {
        if !cores.iter().any(|other| other.core == cpu.core) {
            cores.push(*cpu);
        }
    }
    let fastest = cores.iter().map(|cpu| cpu.speed).max();
    let fast = cores.iter().filter(|cpu| Some(cpu.speed) == fastest);
    let fast: Vec<Cpu> = fast.copied().collect();
    let mut caches: Vec<_> = fast.iter().map(|cpu| cpu.cache).collect();
    caches.sort_unstable();
    caches.dedup();
    let behind_one = caches.into_iter().map(|cache| {
        let behind = fast.iter().filter(|cpu| cpu.cache == cache);
        behind.copied().collect::<Vec<_>>()
    });
    // A model gets a few slow cores where there are too few fast ones.
    behind_one
        .chain([fast.clone(), cores])
        .find(|cpus| cpus.len() >= threads)
        .unwrap_or_default()
        .iter()
        .map(|cpu| cpu.id)
        .collect()
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::System::SystemInformation::{
        CpuSetInformation, GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessDefaultCpuSets};

    use super::Cpu;

    /// None when the system does not say.
    pub fn processors() -> Vec<Cpu> {
        let mut bytes = 0;
        // SAFETY: with no room given, it only says how much it needs.
        unsafe {
            GetSystemCpuSetInformation(
                std::ptr::null_mut(),
                0,
                &raw mut bytes,
                GetCurrentProcess(),
                0,
            )
        };
        // In eights, as its records are aligned.
        let mut room = vec![0_u64; (bytes as usize).div_ceil(8)];
        let first = room.as_mut_ptr().cast::<SYSTEM_CPU_SET_INFORMATION>();
        // SAFETY: there is room for as many bytes as it is told.
        let said = unsafe {
            GetSystemCpuSetInformation(first, bytes, &raw mut bytes, GetCurrentProcess(), 0)
        };
        let (mut found, mut at) = (Vec::new(), 0);
        while said != 0 && at + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= bytes as usize {
            // SAFETY: a whole record starts at `at`: the first is at the start, and
            // each says where the next begins.
            let record = unsafe { *first.byte_add(at) };
            if record.Size == 0 {
                break;
            }
            if record.Type == CpuSetInformation {
                // SAFETY: it is of the kind that describes a processor.
                let cpu = unsafe { record.Anonymous.CpuSet };
                found.push(Cpu {
                    id: cpu.Id,
                    core: (cpu.Group, cpu.CoreIndex),
                    cache: (cpu.Group, cpu.LastLevelCacheIndex),
                    speed: cpu.EfficiencyClass,
                });
            }
            at += record.Size as usize;
        }
        found
    }

    pub fn keep_to(ids: &[u32]) {
        if !ids.is_empty() {
            // Without it the models are only slower, so a failure is let be.
            // SAFETY: it reads as many of `ids` as there are.
            unsafe {
                SetProcessDefaultCpuSets(GetCurrentProcess(), ids.as_ptr(), ids.len() as u32)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cores` of two processors each, from `first` on.
    fn cores(first: u8, cores: u8, cache: u8, speed: u8) -> Vec<Cpu> {
        let cpus = (first..first + cores).flat_map(|core| [(core, 0), (core, 1)]);
        cpus.map(|(core, second)| Cpu {
            id: 256 + u32::from(core) * 2 + second,
            core: (0, core),
            cache: (0, cache),
            speed,
        })
        .collect()
    }

    #[test]
    fn threads_get_a_core_each_behind_one_cache_where_it_has_enough() {
        let two_caches = [cores(0, 8, 0, 0), cores(8, 8, 8, 0)].concat();
        let first: Vec<u32> = (0..8).map(|core| 256 + core * 2).collect();
        assert_eq!(chosen(&two_caches, 8), first);
        assert_eq!(chosen(&two_caches, 9).len(), 16);
    }

    #[test]
    fn slow_cores_are_left_out_unless_there_are_too_few_fast_ones() {
        let both = [cores(0, 4, 0, 0), cores(4, 4, 0, 1)].concat();
        assert_eq!(chosen(&both, 4), [264, 266, 268, 270]);
        let few = [cores(0, 2, 0, 1), cores(2, 8, 0, 0)].concat();
        assert_eq!(chosen(&few, 4).len(), 10);
        assert!(chosen(&cores(0, 2, 0, 0), 4).is_empty());
        assert!(chosen(&[], 4).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn windows_says_which_processors_there_are() {
        let cpus = system::processors();
        println!("{} processors", cpus.len());
        assert!(!cpus.is_empty());
    }
}
