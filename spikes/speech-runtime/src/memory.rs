//! The most memory this process has held at once, in MB.

#[cfg(windows)]
pub fn peak_mb() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: the structure is ours and `size` is its size; the handle is this process's own.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    counters.PeakWorkingSetSize as u64 >> 20
}

#[cfg(unix)]
pub fn peak_mb() -> u64 {
    // SAFETY: all zeros is a valid `rusage`, and the call only fills it in.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    // Bytes on macOS, KB on Linux.
    usage.ru_maxrss as u64 >> if cfg!(target_os = "macos") { 20 } else { 10 }
}
