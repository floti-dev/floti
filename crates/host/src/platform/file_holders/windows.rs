//! Who holds a file on Windows: the Restart Manager's list of the processes
//! with it open (`RmGetList`), each with its start time. It opens no handle
//! to the file and takes no lock; a session of its own is started for each
//! question, which may name many files, and ended with it.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use floti_protocol::Knowable;
use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};

use super::{FileHolders, Holder};

pub struct Native;

/// How many times the list is asked again when it grew between the asking
/// for its size and the reading.
const TRIES: usize = 4;

/// A Restart Manager session, ended when dropped.
struct Session(u32);

impl Session {
    fn start() -> Option<Self> {
        let mut handle = 0u32;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: both pointers are to live buffers of the sizes the call
        // documents: one u32 and CCH_RM_SESSION_KEY + 1 characters.
        let status = unsafe { RmStartSession(&raw mut handle, 0, key.as_mut_ptr()) };
        (status == ERROR_SUCCESS).then_some(Self(handle))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the handle came from RmStartSession and is ended once.
        unsafe { RmEndSession(self.0) };
    }
}

impl FileHolders for Native {
    fn holders(&self, path: &Path) -> Knowable<Vec<Holder>> {
        holders_of(&[path])
    }

    fn any_held(&self, paths: &[&Path]) -> Knowable<bool> {
        match holders_of(paths) {
            Knowable::Known(holders) => Knowable::Known(!holders.is_empty()),
            Knowable::Unknown => Knowable::Unknown,
        }
    }
}

/// Every process holding any of `paths`, asked in one Restart Manager
/// session. A file that is gone is held by nobody.
fn holders_of(paths: &[&Path]) -> Knowable<Vec<Holder>> {
    let wide: Vec<Vec<u16>> = paths
        .iter()
        .filter(|path| path.exists())
        .map(|path| {
            path.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        })
        .collect();
    if wide.is_empty() {
        return Knowable::Known(Vec::new());
    }
    let Ok(count) = u32::try_from(wide.len()) else {
        return Knowable::Unknown;
    };
    let Some(session) = Session::start() else {
        return Knowable::Unknown;
    };
    let files: Vec<*const u16> = wide.iter().map(|path| path.as_ptr()).collect();
    // SAFETY: `count` NUL-terminated paths, which outlive the call; no
    // applications or services.
    let status = unsafe {
        RmRegisterResources(
            session.0,
            count,
            files.as_ptr(),
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
        )
    };
    if status != ERROR_SUCCESS {
        return Knowable::Unknown;
    }
    let mut room = 0u32;
    for _ in 0..TRIES {
        // SAFETY: RM_PROCESS_INFO is plain data, so zeroed is a valid
        // value of it.
        let mut found: Vec<RM_PROCESS_INFO> = vec![unsafe { std::mem::zeroed() }; room as usize];
        let mut needed = 0u32;
        let mut count = room;
        let mut reasons = 0u32;
        // SAFETY: `found` has room for `count` entries, and the counts and
        // reasons point at live u32s.
        let status = unsafe {
            RmGetList(
                session.0,
                &raw mut needed,
                &raw mut count,
                if found.is_empty() {
                    std::ptr::null_mut()
                } else {
                    found.as_mut_ptr()
                },
                &raw mut reasons,
            )
        };
        match status {
            ERROR_SUCCESS => {
                found.truncate(count as usize);
                return Knowable::Known(
                    found
                        .iter()
                        .map(|info| {
                            let start = info.Process.ProcessStartTime;
                            let ticks = (u64::from(start.dwHighDateTime) << 32)
                                | u64::from(start.dwLowDateTime);
                            Holder {
                                pid: info.Process.dwProcessId,
                                started: Some(ticks.to_string()),
                            }
                        })
                        .collect(),
                );
            }
            ERROR_MORE_DATA => room = needed,
            _ => return Knowable::Unknown,
        }
    }
    Knowable::Unknown
}
