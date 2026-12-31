//! A handle on the parent process, which Windows names for every process even
//! after it has gone, and one on the agent's, waited on together. An id
//! Windows has handed to a process started after this one is a process that
//! ended.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, FILETIME, GetLastError, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, WaitForMultipleObjects,
};

use super::{Starter, Wait};

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Starter for Native {
    fn watch(&self, agent: Option<u32>) -> Wait {
        // SAFETY: the pseudo-handle for this process has every access right.
        let own = created_at(unsafe { GetCurrentProcess() });
        let mut held = Vec::new();
        for pid in [parent(), agent].into_iter().flatten().filter(|&p| p != 0) {
            match hold(pid, own) {
                Held::Running(handle) => held.push(handle),
                Held::Ended => return Box::new(|| true),
                Held::Unknown => {}
            }
        }
        Box::new(move || wait_for_any(&held))
    }
}

enum Held {
    Running(OwnedHandle),
    Ended,
    Unknown,
}

/// The process `pid`, which was running before this one started at `own`.
fn hold(pid: u32, own: Option<u64>) -> Held {
    // SAFETY: OpenProcess takes plain values and returns a handle or null.
    let handle = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        // SAFETY: reads the calling thread's last error.
        return match unsafe { GetLastError() } {
            ERROR_INVALID_PARAMETER => Held::Ended,
            _ => Held::Unknown,
        };
    }
    // SAFETY: the handle was opened above and nothing else owns it.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    match (created_at(handle.as_raw_handle()), own) {
        (Some(created), Some(own)) if created > own => Held::Ended,
        _ => Held::Running(handle),
    }
}

/// The id of the process that started this one.
fn parent() -> Option<u32> {
    // PROCESS_BASIC_INFORMATION as six pointer-sized fields, the last of
    // which is InheritedFromUniqueProcessId.
    let mut basic = [0usize; 6];
    let size = u32::try_from(size_of_val(&basic)).ok()?;
    // SAFETY: the pseudo-handle for this process, and `basic` is the
    // structure this information class fills, `size` bytes long.
    let status = unsafe {
        NtQueryInformationProcess(
            GetCurrentProcess(),
            ProcessBasicInformation,
            basic.as_mut_ptr().cast(),
            size,
            std::ptr::null_mut(),
        )
    };
    (status >= 0).then(|| u32::try_from(basic[5]).ok()).flatten()
}

/// When the process `handle` is open on started, or `None` when Windows will
/// not say.
fn created_at(handle: HANDLE) -> Option<u64> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `handle` may query the process's times, and the caller keeps it
    // open over the call.
    let read =
        unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) };
    (read != 0)
        .then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

/// Blocks until one of `held` has ended. False with none to wait on, or when
/// Windows will not wait.
fn wait_for_any(held: &[OwnedHandle]) -> bool {
    let handles: Vec<HANDLE> = held.iter().map(AsRawHandle::as_raw_handle).collect();
    let Some(count) = u32::try_from(handles.len()).ok().filter(|&n| n > 0) else {
        return false;
    };
    // SAFETY: `handles` holds `count` process handles with SYNCHRONIZE, which
    // `held` keeps open over the wait.
    let waited = unsafe { WaitForMultipleObjects(count, handles.as_ptr(), 0, INFINITE) };
    waited.wrapping_sub(WAIT_OBJECT_0) < count
}
