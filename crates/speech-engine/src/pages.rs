//! The pages of the models' mapped weights. A model that has nothing to do does
//! without them: they stay in the system's cache while there is room, and come
//! back from there when they are read. Where there is none, they are read from
//! the disk, so those that will be wanted next are asked for early.

use std::sync::Arc;

/// Where those of one model are, each as its start and size.
pub struct Pages(Arc<[(usize, usize)]>);

/// Tells whose they are, as the models are loaded one after the other.
#[derive(Default)]
pub struct Seen(Vec<(usize, usize)>);

impl Seen {
    /// Those of every file of weights that was mapped since the last call, and
    /// takes them out of this program's memory: loading has read them.
    pub fn new_ones(&mut self) -> Pages {
        let mut found = system::mapped();
        found.retain(|region| !self.0.contains(region));
        self.0.extend(&found);
        let pages = Pages(found.into());
        pages.let_go();
        pages
    }
}

impl Pages {
    /// Takes them out of this program's memory.
    pub fn let_go(&self) {
        for &(start, size) in &*self.0 {
            system::let_go(start, size);
        }
    }

    /// Has the system read those it no longer holds, on a thread of its own.
    /// That puts none into this program's memory. Without a thread they are
    /// read as the model gets to them.
    pub fn ask(&self) {
        let regions = Arc::clone(&self.0);
        let thread = std::thread::Builder::new().name("ask for weights".into());
        drop(thread.spawn(move || system::ask(&regions)));
    }
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PrefetchVirtualMemory, VirtualQuery,
        VirtualUnlock, WIN32_MEMORY_RANGE_ENTRY,
    };
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    pub fn mapped() -> Vec<(usize, usize)> {
        let ends: Vec<u16> = ".weights".encode_utf16().collect();
        let mut found = Vec::new();
        let (mut at, mut name) = (0_usize, [0_u16; 1024]);
        let mut told = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: it writes to `told`, whose size it is given, and looks up any address.
        while unsafe { VirtualQuery(at as *const _, &raw mut told, size_of_val(&told)) } != 0 {
            let start = told.BaseAddress as usize;
            if told.Type == MEM_MAPPED && told.State == MEM_COMMIT {
                // SAFETY: it writes at most as many letters as there is room for.
                let length = unsafe {
                    K32GetMappedFileNameW(
                        GetCurrentProcess(),
                        told.BaseAddress,
                        name.as_mut_ptr(),
                        name.len() as u32,
                    )
                };
                if name[..length as usize].ends_with(&ends) {
                    found.push((start, told.RegionSize));
                }
            }
            at = start + told.RegionSize;
        }
        found
    }

    pub fn let_go(start: usize, size: usize) {
        // Pages that are not locked leave the memory of the program, and it says that it failed.
        // SAFETY: that changes nothing in them, and takes any address.
        unsafe { VirtualUnlock(start as *const _, size) };
    }

    pub fn ask(regions: &[(usize, usize)]) {
        let entry = |&(start, size): &(usize, usize)| WIN32_MEMORY_RANGE_ENTRY {
            VirtualAddress: start as *mut _,
            NumberOfBytes: size,
        };
        let entries: Vec<_> = regions.iter().map(entry).collect();
        // A refusal leaves them to be read as the model gets to them.
        // SAFETY: it reads as many entries as it is told there are, changes
        // nothing in what they name, and refuses an address that has nothing.
        unsafe {
            PrefetchVirtualMemory(GetCurrentProcess(), entries.len(), entries.as_ptr(), 0);
        }
    }
}

#[cfg(unix)]
mod system {
    #[cfg(target_os = "linux")]
    pub use super::linux::mapped;
    #[cfg(target_os = "macos")]
    pub use super::macos::mapped;

    /// What is found is a file's pages as the file has them, so they are only
    /// forgotten here and read from it again. A refusal leaves them, and macOS
    /// only puts them aside.
    pub fn let_go(start: usize, size: usize) {
        advise(start, size, libc::MADV_DONTNEED);
    }

    pub fn ask(regions: &[(usize, usize)]) {
        for &(start, size) in regions {
            advise(start, size, libc::MADV_WILLNEED);
        }
    }

    fn advise(start: usize, size: usize, advice: libc::c_int) {
        // SAFETY: neither advice given here changes what a mapping of a file
        // reads as, as long as none of its pages was changed, which `mapped`
        // sees to. An address that has nothing is refused.
        unsafe { libc::madvise(start as *mut _, size, advice) };
    }
}

#[cfg(target_os = "linux")]
mod linux {
    pub fn mapped() -> Vec<(usize, usize)> {
        std::fs::read_to_string("/proc/self/smaps")
            .map_or_else(|_| Vec::new(), |told| unchanged(&told))
    }

    /// The regions of weights in `smaps` that are as their file is. The runtime
    /// maps them so that it could write to them, and a page it had changed would
    /// be lost by letting go: such a region is left alone.
    pub fn unchanged(smaps: &str) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        // The region whose lines are being read.
        let mut region = None;
        for line in smaps.lines() {
            let mut words = line.split_ascii_whitespace();
            let first = words.next().unwrap_or_default();
            if let Some(name) = first.strip_suffix(':') {
                let holds = words.next().is_some_and(|much| much != "0");
                if holds && (name == "Anonymous" || name == "Swap") {
                    region = None;
                }
                continue;
            }
            found.extend(region.take());
            region = line.ends_with(".weights").then(|| bounds(first)).flatten();
        }
        found.extend(region);
        found
    }

    fn bounds(range: &str) -> Option<(usize, usize)> {
        let (start, end) = range.split_once('-')?;
        let start = usize::from_str_radix(start, 16).ok()?;
        let end = usize::from_str_radix(end, 16).ok()?;
        Some((start, end.checked_sub(start)?))
    }
}

#[cfg(target_os = "macos")]
mod macos {
    /// `PROC_PIDREGIONINFO` and what it answers, `struct proc_regioninfo`, of
    /// `<sys/proc_info.h>`, which libc does not have.
    const REGION: libc::c_int = 7;

    #[repr(C)]
    #[derive(Default)]
    struct Region {
        protections: [u32; 4],
        offset: u64,
        counts: [u32; 14],
        address: u64,
        size: u64,
    }

    pub fn mapped() -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let (mut at, mut path) = (0_u64, [0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize]);
        // SAFETY: it only gives the number of this process.
        let this = unsafe { libc::getpid() };
        loop {
            let mut region = Region::default();
            let room = size_of::<Region>() as libc::c_int;
            // SAFETY: it writes at most as many bytes as there is room for, of
            // the region at `at` or the next after it.
            let told =
                unsafe { libc::proc_pidinfo(this, REGION, at, (&raw mut region).cast(), room) };
            let Some(next) = region.address.checked_add(region.size) else {
                break;
            };
            if told != room || next <= at {
                break;
            }
            // SAFETY: it writes at most as many bytes as there is room for.
            let length = unsafe {
                libc::proc_regionfilename(
                    this,
                    region.address,
                    path.as_mut_ptr().cast(),
                    path.len() as u32,
                )
            };
            let length = usize::try_from(length).unwrap_or(0);
            // A private mapping loses nothing here: these systems only put its
            // pages aside, and keep a changed one.
            if path[..length].ends_with(b".weights") {
                found.push((region.address as usize, region.size as usize));
            }
            at = next;
        }
        found
    }
}

#[cfg(all(test, unix))]
mod tests;

/// Held by a test that looks for mapped weights, as that finds and lets go of
/// those of every test.
#[cfg(test)]
pub static ONE_LOOKS: std::sync::Mutex<()> = std::sync::Mutex::new(());
