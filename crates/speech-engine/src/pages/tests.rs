use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::PoisonError;

use super::*;

const SIZE: usize = 32 << 20;

/// A made-up file of weights, mapped as the runtime maps one: private, and so
/// that it could be written to.
struct Mapped {
    folder: PathBuf,
    start: *mut u8,
}

impl Mapped {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("floti-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("made-up.weights");
        std::fs::write(&file, vec![7_u8; SIZE]).unwrap();
        let file = File::open(file).unwrap();
        // SAFETY: a new mapping of the whole of an open file, where the system
        // chooses.
        let start = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                SIZE,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE,
                file.as_raw_fd(),
                0,
            )
        };
        assert_ne!(start, libc::MAP_FAILED);
        Self {
            folder,
            start: start.cast(),
        }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: it is mapped until this is dropped, and borrowed with it.
        unsafe { std::slice::from_raw_parts_mut(self.start, SIZE) }
    }

    /// Reads a byte of each page, which puts all of them into memory.
    fn read(&mut self) -> u64 {
        self.bytes()
            .iter()
            .step_by(4096)
            .map(|&byte| u64::from(byte))
            .sum()
    }

    fn whole(&mut self) -> bool {
        self.bytes().iter().all(|&byte| byte == 7)
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: it is the whole of the mapping, which nothing borrows now.
        unsafe { libc::munmap(self.start.cast(), SIZE) };
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The bytes of the mapping at `start` that are in this program’s memory.
#[cfg(target_os = "linux")]
fn resident(start: *const u8) -> usize {
    let told = std::fs::read_to_string("/proc/self/smaps").unwrap();
    let head = format!("{:x}-", start as usize);
    let mut lines = told.lines().skip_while(|line| !line.starts_with(&head));
    let size = lines.find_map(|line| line.strip_prefix("Rss:")).unwrap();
    size.trim()
        .trim_end_matches(" kB")
        .parse::<usize>()
        .unwrap()
        * 1024
}

/// The bytes of all of this program that are in memory, as macOS counts them for
/// no one mapping.
#[cfg(target_os = "macos")]
fn resident(_: *const u8) -> usize {
    let mut told = std::mem::MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let room = size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY: it writes at most as many bytes as there is room for.
    let length = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            told.as_mut_ptr().cast(),
            room,
        )
    };
    assert_eq!(length, room);
    // SAFETY: it was filled.
    unsafe { told.assume_init() }.pti_resident_size as usize
}

#[test]
fn a_mapped_files_pages_leave_the_memory_and_read_the_same_after() {
    let _alone = ONE_LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut seen = Seen::default();
    let mut file = Mapped::new("pages");
    let pages = seen.new_ones();
    assert!(
        pages
            .0
            .iter()
            .any(|&(start, _)| start == file.start as usize)
    );

    assert_eq!(file.read(), 7 * (SIZE as u64 / 4096));
    let held = resident(file.start);
    pages.let_go();
    let left = resident(file.start);
    // macOS only puts them aside, and counts them as this program's until it
    // wants the room.
    if cfg!(target_os = "linux") {
        assert!(held.saturating_sub(left) > SIZE * 3 / 4, "{held} to {left}");
    }

    // Asked for, they stay out of it, and read as the file has them.
    system::ask(&pages.0);
    let asked = resident(file.start);
    assert!(asked.saturating_sub(left) < SIZE / 4, "{left} to {asked}");
    assert!(file.whole());
    pages.ask();
    assert!(file.whole());
}

#[cfg(target_os = "linux")]
#[test]
fn a_changed_page_is_never_let_go() {
    let _alone = ONE_LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut file = Mapped::new("changed");
    file.bytes()[SIZE / 2] = 9;
    Seen::default().new_ones().let_go();
    assert_eq!(file.bytes()[SIZE / 2], 9);
}

#[cfg(target_os = "macos")]
#[test]
fn probe() {
    let _alone = ONE_LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    fn footprint() -> u64 {
        let mut told = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
        // SAFETY: it writes one of the asked kind.
        unsafe {
            libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V2, told.as_mut_ptr().cast());
            told.assume_init().ri_phys_footprint
        }
    }
    let now = |step: &str| {
        eprintln!("PROBE {step}: resident {} footprint {}", resident(std::ptr::null()) >> 20, footprint() >> 20);
    };
    for (kind, protection) in [("rw", libc::PROT_READ | libc::PROT_WRITE), ("r", libc::PROT_READ)] {
        let mut file = Mapped::new(kind);
        // SAFETY: the whole mapping, which nothing else uses.
        let start = file.start;
        let set = |to| unsafe { libc::mprotect(start.cast(), SIZE, to) };
        set(protection);
        now(&format!("{kind} mapped"));
        system::ask(&[(file.start as usize, SIZE)]);
        now(&format!("{kind} asked first"));
        file.read();
        now(&format!("{kind} read"));
        system::let_go(file.start as usize, SIZE);
        now(&format!("{kind} madvise dontneed"));
        set(libc::PROT_NONE);
        set(protection);
        now(&format!("{kind} mprotect"));
        system::ask(&[(file.start as usize, SIZE)]);
        std::thread::sleep(std::time::Duration::from_millis(500));
        now(&format!("{kind} asked after"));
    }
}
