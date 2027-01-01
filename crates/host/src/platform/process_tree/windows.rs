//! Ending a process tree on Windows: the processes under the root by parent
//! process id, as `taskkill /T` finds them.
//!
//! The forced ending suspends each process it finds, walks the tree again
//! until nothing new appears and then ends all of it, so that nothing a
//! process starts while the tree is ending is left out ([`end_tree_now`]).
//! The polite ending is `taskkill /T` without `/F`, which asks each process's
//! windows to close. A console program has none, so for a session the polite
//! ending that counts is the session closing its pseudoconsole, which sends
//! every program attached to it the console's close event.
//!
//! A host that is killed ends no tree. Its pseudoconsoles close with it, and
//! that close event reaches the programs attached to them, but not a program
//! a session started with no console of its own: a GUI app, or a tool a CLI
//! starts with its window hidden, which would run on with nobody to reach
//! it. So the host puts itself in a job object that ends every process in it
//! when the job's last handle closes, and keeps the only handle: whatever it
//! starts afterwards is in the job, each pseudoconsole's `conhost.exe`
//! included, and Windows closes the handle when the host ends, however it
//! ends.
//!
//! A host is started with no console at all (`DETACHED_PROCESS`), never with
//! `CREATE_NO_WINDOW`, which gives a console program a console of its own,
//! hidden. Every console program a host with no console starts outside a
//! terminal is started with `CREATE_NO_WINDOW`, or it would open a window.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use floti_protocol::Knowable;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, GetLastError, HANDLE, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS, GetCurrentProcess,
    GetExitCodeProcess, IDLE_PRIORITY_CLASS, OpenProcess, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};

use super::{Detached, Ending, Outliving, ProcessTree, Started, start_outliving};
use crate::platform::process_table::{self, FixedStart, ProcessTable as _};
use crate::{Error, Result};

/// Whether this process's tree ends with it: decided at the first ask, and
/// the same answer every time after.
static TREE_ENDS_WITH_THIS_PROCESS: OnceLock<Knowable<bool>> = OnceLock::new();

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl ProcessTree for Native {
    fn end_tree(&self, root_pid: u32, how: Ending) -> Result<()> {
        if root_pid == 0 {
            return Ok(());
        }
        if how == Ending::Forced {
            end_tree_now(&LiveTable, root_pid);
            if self.is_alive(root_pid) != Knowable::Known(true) {
                return Ok(());
            }
            return Err(Error::io(
                format!("end process tree {root_pid}"),
                std::io::Error::other("its root is still running"),
            ));
        }
        let pid = root_pid.to_string();
        // A polite request a console program cannot take fails by design, so
        // how taskkill exits says nothing.
        Command::new(taskkill())
            .args(["/PID", pid.as_str(), "/T"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|err| Error::io("run taskkill", err))?;
        Ok(())
    }

    fn is_alive(&self, pid: u32) -> Knowable<bool> {
        if pid == 0 {
            return Knowable::Unknown;
        }
        let Some(handle) =
            open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE)
        else {
            // SAFETY: reads the calling thread's last error.
            return match unsafe { GetLastError() } {
                ERROR_INVALID_PARAMETER => Knowable::Known(false),
                // It exists; it belongs to someone this user may not query.
                ERROR_ACCESS_DENIED => Knowable::Known(true),
                _ => Knowable::Unknown,
            };
        };
        // SAFETY: `handle` is a process handle opened above with SYNCHRONIZE,
        // waited on without blocking and closed once.
        let waited = unsafe { WaitForSingleObject(handle, 0) };
        unsafe { CloseHandle(handle) };
        match waited {
            WAIT_TIMEOUT => Knowable::Known(true),
            WAIT_OBJECT_0 => Knowable::Known(false),
            _ => Knowable::Unknown,
        }
    }

    fn fixed_start(&self, pid: u32) -> Option<FixedStart> {
        process_table::Native.fixed_start(pid)
    }

    fn end_tree_with_this_process(&self) -> Knowable<bool> {
        TREE_ENDS_WITH_THIS_PROCESS
            .get_or_init(|| match join_a_job_that_ends_with_this_process() {
                Ok(()) => Knowable::Known(true),
                Err(err) => {
                    log_line!(
                        "floti host: {}. Sessions still run, but if the host crashes, what they started keeps running.",
                        Error::io("tie what the host starts to its own life", err)
                    );
                    Knowable::Unknown
                }
            })
            .clone()
    }

    // The job holds every process the host starts, named or not.
    fn tie_tree(&self, _root_pid: u32) {}

    fn untie_tree(&self, _root_pid: u32) {}

    fn prepare_root(&self, command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW);
    }

    fn prepare_background_root(&self, command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS);
    }

    fn prepare_lasting_root(&self, command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB);
    }

    fn start_alone(&self, program: &Path, args: &[&str]) -> io::Result<Box<dyn Started>> {
        create_alone(
            program,
            args,
            CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB,
            None,
        )
    }

    fn start_detached(
        &self,
        program: &Path,
        args: &[&str],
        env_remove: &[&str],
    ) -> io::Result<Detached> {
        let environment =
            (!env_remove.is_empty()).then(|| environment_block(std::env::vars_os(), env_remove));
        let mut started = None;
        let outliving = start_outliving(
            &mut |breakaway| {
                let apart = if breakaway {
                    CREATE_BREAKAWAY_FROM_JOB
                } else {
                    0
                };
                let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | apart;
                started = Some(create_alone(program, args, flags, environment.as_deref())?);
                Ok(())
            },
            &this_job_ends_what_it_holds,
        )?;
        let process =
            started.ok_or_else(|| io::Error::other("the host's start answered with no process"))?;
        Ok(Detached { process, outliving })
    }

    // A pipe for its output would need every inheritable handle passed
    // with it, the ones this process was handed included. Out of this
    // process's job when it allows, so a job that ends what it holds cannot
    // end it; inside one that does not allow it, which it still outlives
    // unless that job ends what it holds.
    fn start_apart(&self, program: &Path, args: &[&str]) -> io::Result<Outliving> {
        apart(program, args).map(|started| started.outliving)
    }

    fn start_lasting(&self, program: &Path, args: &[&str]) -> io::Result<()> {
        apart(program, args)?.lasting().map(drop)
    }
}

/// Starts `program` as [`ProcessTree::start_apart`] says.
fn apart(program: &Path, args: &[&str]) -> io::Result<Detached> {
    let mut started = None;
    let outliving = start_outliving(
        &mut |breakaway| {
            let flags = if breakaway {
                CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB
            } else {
                CREATE_NO_WINDOW
            };
            started = Some(create_alone(program, args, flags, None)?);
            Ok(())
        },
        &this_job_ends_what_it_holds,
    )?;
    let process = started.ok_or_else(|| io::Error::other("the start answered with no process"))?;
    Ok(Detached { process, outliving })
}

/// The environment block `CreateProcessW` takes for `vars` with each of
/// `removed` left out, by name and ignoring case as Windows names them:
/// `NAME=value` entries in UTF-16, each ending in NUL, sorted by name
/// ignoring case as Windows keeps them, and one more NUL to end the block.
pub(super) fn environment_block(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    removed: &[&str],
) -> Vec<u16> {
    let upper = |name: &OsStr| name.to_string_lossy().to_uppercase();
    let mut kept: Vec<(OsString, OsString)> = vars
        .into_iter()
        .filter(|(name, _)| {
            !removed
                .iter()
                .any(|gone| name.to_string_lossy().eq_ignore_ascii_case(gone))
        })
        .collect();
    kept.sort_by_key(|(name, _)| upper(name));
    let mut block: Vec<u16> = Vec::new();
    for (name, value) in &kept {
        block.extend(name.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    if kept.is_empty() {
        // An empty block is still two NULs.
        block.push(0);
    }
    block.push(0);
    block
}

/// Starts `program` with `args` passing it no handle, with `flags`, and with
/// `environment` (a block [`environment_block`] made) or this process's.
/// `std::process::Command` always lets a child inherit every inheritable
/// handle, which would keep the pipes this process was handed open for as
/// long as the child runs: `CreateProcessW` is told to pass none.
fn create_alone(
    program: &Path,
    args: &[&str],
    flags: u32,
    environment: Option<&[u16]>,
) -> io::Result<Box<dyn Started>> {
    let mut line: Vec<u16> = Vec::new();
    let words = std::iter::once(program.as_os_str()).chain(args.iter().map(OsStr::new));
    for (at, word) in words.enumerate() {
        let units: Vec<u16> = word.encode_wide().collect();
        // Each word goes in double quotes, so none may hold one or end
        // with the backslash that would escape the closing one.
        if units.contains(&u16::from(b'"')) || units.last() == Some(&u16::from(b'\\')) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "cannot start {}: {} cannot be quoted",
                    program.display(),
                    word.display()
                ),
            ));
        }
        if at > 0 {
            line.push(u16::from(b' '));
        }
        line.push(u16::from(b'"'));
        line.extend(units);
        line.push(u16::from(b'"'));
    }
    line.push(0);
    let application: Vec<u16> = program.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: both are plain C structs for which all zeroes is valid.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = u32::try_from(std::mem::size_of::<STARTUPINFOW>()).unwrap_or(u32::MAX);
    let mut started: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let (flags, environment) = match environment {
        Some(block) => (
            flags | CREATE_UNICODE_ENVIRONMENT,
            block.as_ptr().cast::<std::ffi::c_void>(),
        ),
        None => (flags, std::ptr::null()),
    };
    // SAFETY: `application` and `line` are NUL-terminated and outlive
    // the call, `line` is writable as CreateProcessW asks, the environment
    // is this process's (null) or a UTF-16 block ending in two NULs that
    // outlives the call, as CREATE_UNICODE_ENVIRONMENT says, and the folder
    // is this process's (null).
    let made = unsafe {
        CreateProcessW(
            application.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            flags,
            environment,
            std::ptr::null(),
            &startup,
            &mut started,
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the thread handle CreateProcessW made, closed once.
    unsafe { CloseHandle(started.hThread) };
    Ok(Box::new(Alone(started.hProcess)))
}

/// Whether the job this process is in ends every process in it once its
/// last handle closes (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`). False out of
/// any job, or when Windows would not say.
fn this_job_ends_what_it_holds() -> bool {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
        .expect("the job's limits fit in a u32");
    // SAFETY: a null job is the one this process is in, and `limits` is the
    // structure this information class names, `size` bytes long.
    let read = unsafe {
        QueryInformationJobObject(
            std::ptr::null_mut(),
            JobObjectExtendedLimitInformation,
            std::ptr::from_mut(&mut limits).cast(),
            size,
            std::ptr::null_mut(),
        )
    };
    read != 0 && limits.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE != 0
}

/// The handle of a process [`Native::start_alone`] or
/// [`Native::start_detached`] started, closed when this is dropped.
struct Alone(HANDLE);

// SAFETY: a process handle may be waited on and closed from any thread.
unsafe impl Send for Alone {}

impl Started for Alone {
    fn exited(&mut self) -> Option<Option<i32>> {
        // SAFETY: `self.0` is a process handle with SYNCHRONIZE and
        // PROCESS_QUERY_INFORMATION, as CreateProcessW hands it.
        if unsafe { WaitForSingleObject(self.0, 0) } != WAIT_OBJECT_0 {
            return None;
        }
        let mut code = 0u32;
        // SAFETY: as above; `code` is written by the call.
        if unsafe { GetExitCodeProcess(self.0, &mut code) } == 0 {
            return Some(None);
        }
        Some(Some(code.cast_signed()))
    }

    fn end(&mut self) {
        // SAFETY: `self.0` is the process handle CreateProcessW handed,
        // with every access right, PROCESS_TERMINATE among them. One that
        // has exited already makes the call fail, which leaves it as it is.
        unsafe { TerminateProcess(self.0, 1) };
    }
}

impl Drop for Alone {
    fn drop(&mut self) {
        // SAFETY: the process handle CreateProcessW made, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// One process, held by a handle opened when it is named, so ending it later
/// ends that process even once Windows could have handed its id to another.
#[derive(Debug)]
pub struct OneProcess {
    handle: HANDLE,
    pid: u32,
}

// SAFETY: a process handle may be used and closed from any thread.
unsafe impl Send for OneProcess {}

impl OneProcess {
    /// Opens process `pid` to end it later.
    pub fn hold(pid: u32) -> io::Result<Self> {
        if pid == 0 || pid == std::process::id() {
            return Err(io::Error::other(format!("process {pid} is not one to end")));
        }
        open_process(
            pid,
            PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
        )
        .map(|handle| Self { handle, pid })
        .ok_or_else(io::Error::last_os_error)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Ends this process alone, at once, as a crash would
    /// (`TerminateProcess`): nothing it started, and nothing it could handle.
    /// A process that has already exited is not an error.
    pub fn end_now(&self) -> io::Result<()> {
        // SAFETY: `self.handle` is a process handle with PROCESS_TERMINATE.
        if unsafe { TerminateProcess(self.handle, 1) } != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        // SAFETY: as above, with SYNCHRONIZE, waited on without blocking.
        if unsafe { WaitForSingleObject(self.handle, 0) } == WAIT_OBJECT_0 {
            return Ok(());
        }
        Err(err)
    }
}

impl Drop for OneProcess {
    fn drop(&mut self) {
        // SAFETY: the handle `hold` opened, closed once.
        unsafe { CloseHandle(self.handle) };
    }
}

/// Puts this process in a new job that ends every process in it when its
/// last handle closes, and leaves the handle open for the rest of the
/// process's life. Nested jobs (Windows 8 on) let a process already in a job
/// join this one too; one whose job forbids that is refused.
///
/// A program that asks to leave the job (`CREATE_BREAKAWAY_FROM_JOB`) may,
/// as one on macOS or Linux may leave its session's process group to outlive
/// the host; refused, it would not start at all. Nothing the host starts
/// itself asks.
fn join_a_job_that_ends_with_this_process() -> io::Result<()> {
    // SAFETY: no attributes (so the handle is not inherited) and no name.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
    let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
        .expect("the job's limits fit in a u32");
    // SAFETY: `job` is the job created above, and `limits` is the structure
    // this information class names, `size` bytes long.
    let limited = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            size,
        )
    };
    // SAFETY: the pseudo-handle for this process has every access right.
    if limited == 0 || unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } == 0 {
        let err = io::Error::last_os_error();
        // SAFETY: `job` is open and closed once, here; nothing is in it.
        unsafe { CloseHandle(job) };
        return Err(err);
    }
    // The handle is never closed: Windows closes it when this process ends,
    // and that is what ends the job.
    Ok(())
}

/// `pid` opened with `access`, or `None` with the reason in the thread's
/// last error.
fn open_process(pid: u32, access: u32) -> Option<HANDLE> {
    // SAFETY: OpenProcess takes plain values and returns a handle or null.
    let handle = unsafe { OpenProcess(access, 0, pid) };
    (!handle.is_null()).then_some(handle)
}

/// `taskkill.exe` in the system folder, rather than whatever `PATH` finds
/// first under that name.
fn taskkill() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("taskkill.exe"))
        .unwrap_or_else(|| PathBuf::from("taskkill.exe"))
}

/// Every process running now that `root_pid` started, and every process
/// those started, by parent process id. Windows hands a dead process's id to
/// a new one without telling its children, so a process counts as a child
/// only when it started after its parent. Unknown when Windows would not
/// list the processes or say when `root_pid` started.
#[cfg(any(test, feature = "testkit"))]
pub fn descendants(root_pid: u32) -> Knowable<Vec<u32>> {
    if started_at(root_pid).is_none() {
        return Knowable::Unknown;
    }
    let Some(table) = process_rows() else {
        return Knowable::Unknown;
    };
    Knowable::Known(super::tree_under(&table, root_pid, |parent, pid| {
        match (started_at(parent), started_at(pid)) {
            (Some(parent), Some(child)) => child >= parent,
            _ => false,
        }
    }))
}

/// Whether process `pid` has a console, hidden or not, asked by attaching
/// this process to it (`AttachConsole`), which only a process with no
/// console of its own may do: `floti-fake-gui`, a program built with none,
/// asks it for the tests. A console it attached to is let go of at once.
/// `Err` when that could not be told, such as for a process that has ended.
pub fn console_of(pid: u32) -> io::Result<Knowable<bool>> {
    use windows_sys::Win32::Foundation::ERROR_INVALID_HANDLE;
    use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole};
    // SAFETY: plain calls on a process id.
    if unsafe { AttachConsole(pid) } != 0 {
        unsafe { FreeConsole() };
        return Ok(Knowable::Known(true));
    }
    let err = io::Error::last_os_error();
    if err.raw_os_error() == Some(ERROR_INVALID_HANDLE.cast_signed()) {
        Ok(Knowable::Known(false))
    } else {
        Err(err)
    }
}

/// When process `pid` started, in 100-nanosecond ticks since 1601, or
/// `None` when it cannot be opened.
fn started_at(pid: u32) -> Option<u64> {
    let handle = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let created = created_at(handle);
    // SAFETY: `handle` was opened above and is closed once, here.
    unsafe { CloseHandle(handle) };
    created
}

/// When the process `handle` is open on started, or `None` when Windows
/// will not say. The handle needs `PROCESS_QUERY_LIMITED_INFORMATION`.
fn created_at(handle: HANDLE) -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetProcessTimes;

    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `handle` is a process handle opened with the access
    // GetProcessTimes needs; the caller closes it.
    let read =
        unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) };
    (read != 0)
        .then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

/// What a forced end needs of the process table, so that its walk can be
/// tested against a table whose processes start and exit on cue.
trait Table {
    /// Every running process as (pid, parent pid), or `None` when Windows
    /// would not list them.
    fn rows(&self) -> Option<Vec<(u32, u32)>>;
    /// When `pid` started, or `None` when it has gone or cannot be opened.
    fn started(&self, pid: u32) -> Option<u64>;
    /// Suspends `pid` if it is still the process that started at `started`.
    fn suspend(&self, pid: u32, started: u64) -> bool;
    /// Lets a process suspended by [`Table::suspend`] run again.
    fn resume(&self, pid: u32, started: u64);
    /// Ends `pid` if it is still the process that started at `started`.
    fn terminate(&self, pid: u32, started: u64) -> bool;
}

/// How many times a forced end walks the tree before it ends what it has
/// found. Each walk after the first only finds what a process started before
/// it was suspended, so a tree is still after a pass or two.
const END_PASSES: usize = 16;

/// Ends `root` and every process under it, the processes `taskkill /T`
/// reaches: by parent process id, each a child only when it started after
/// its parent, since Windows hands a dead process's id to a new one.
///
/// A walk of the table and the kill that follows are not one step, and a
/// process started between them is in neither: Git Bash starts a program
/// suspended, outside the job when the job allows it, and resumes it after,
/// so a bash ended between the two leaves that program suspended for ever.
/// So each process found is suspended first, which stops it starting more,
/// the tree is walked again until a walk finds nothing new, and only then is
/// all of it ended. A process that has gone, or that this user may not touch,
/// is passed over; one suspended that will not end is let run again.
fn end_tree_now(table: &impl Table, root: u32) {
    let Some(root_started) = table.started(root) else {
        return;
    };
    let mut members = vec![(root, root_started, table.suspend(root, root_started))];
    for _ in 0..END_PASSES {
        let Some(rows) = table.rows() else {
            break;
        };
        let known = members.len();
        let mut grew = true;
        while grew {
            grew = false;
            for &(pid, parent) in &rows {
                if members.iter().any(|m| m.0 == pid) {
                    continue;
                }
                let Some(&(_, parent_started, _)) = members.iter().find(|m| m.0 == parent) else {
                    continue;
                };
                // A parent that has gone, or whose id is now another
                // process's, is no parent of what names it.
                if table.started(parent) != Some(parent_started) {
                    continue;
                }
                if let Some(started) = table.started(pid).filter(|&s| s > parent_started) {
                    members.push((pid, started, table.suspend(pid, started)));
                    grew = true;
                }
            }
        }
        if members.len() == known {
            break;
        }
    }
    for (pid, started, suspended) in members {
        if !table.terminate(pid, started) && suspended {
            table.resume(pid, started);
        }
    }
}

/// How long a forced end waits for Windows to finish ending one process.
const TERMINATE_WAIT_MS: u32 = 5_000;

/// The signature `NtSuspendProcess` and `NtResumeProcess` share: one process
/// handle in, an NTSTATUS out.
type NtProcessCall = unsafe extern "system" fn(HANDLE) -> i32;

/// The process table as Windows keeps it.
struct LiveTable;

impl LiveTable {
    /// Runs `act` on `pid` opened with `access`, if it is still the process
    /// that started at `started`.
    fn with_process(pid: u32, access: u32, started: u64, act: impl FnOnce(HANDLE) -> bool) -> bool {
        let Some(handle) = open_process(pid, access | PROCESS_QUERY_LIMITED_INFORMATION) else {
            return false;
        };
        let done = created_at(handle) == Some(started) && act(handle);
        // SAFETY: `handle` was opened above and is closed once, here.
        unsafe { CloseHandle(handle) };
        done
    }

    /// `NtSuspendProcess` or `NtResumeProcess` from ntdll, which every
    /// process has loaded, looked up rather than imported.
    fn ntdll_call(name: &std::ffi::CStr) -> Option<NtProcessCall> {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        let ntdll: Vec<u16> = "ntdll.dll".encode_utf16().chain(Some(0)).collect();
        // SAFETY: the name is NUL-terminated UTF-16; ntdll is loaded in every
        // process, so its handle needs no freeing.
        let module = unsafe { GetModuleHandleW(ntdll.as_ptr()) };
        if module.is_null() {
            return None;
        }
        // SAFETY: the module is ntdll's and the name a NUL-terminated string.
        let found = unsafe { GetProcAddress(module, name.as_ptr().cast()) }?;
        // SAFETY: both calls take one process handle and return an NTSTATUS.
        Some(unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, NtProcessCall>(found)
        })
    }

    fn ntdll(name: &std::ffi::CStr, pid: u32, started: u64) -> bool {
        let Some(call) = Self::ntdll_call(name) else {
            return false;
        };
        // SAFETY: the handle is open with PROCESS_SUSPEND_RESUME; a
        // non-negative NTSTATUS is success.
        Self::with_process(pid, PROCESS_SUSPEND_RESUME, started, |handle| unsafe {
            call(handle) >= 0
        })
    }
}

impl Table for LiveTable {
    fn rows(&self) -> Option<Vec<(u32, u32)>> {
        process_rows()
    }

    fn started(&self, pid: u32) -> Option<u64> {
        started_at(pid)
    }

    fn suspend(&self, pid: u32, started: u64) -> bool {
        Self::ntdll(c"NtSuspendProcess", pid, started)
    }

    fn resume(&self, pid: u32, started: u64) {
        Self::ntdll(c"NtResumeProcess", pid, started);
    }

    fn terminate(&self, pid: u32, started: u64) -> bool {
        // Ending is asked of Windows, which finishes it a moment later: the
        // end is waited for, so that what is ended is gone once this answers.
        // SAFETY: the handle is open with PROCESS_TERMINATE and SYNCHRONIZE.
        Self::with_process(
            pid,
            PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
            started,
            |handle| unsafe {
                TerminateProcess(handle, 1) != 0
                    && WaitForSingleObject(handle, TERMINATE_WAIT_MS) == WAIT_OBJECT_0
            },
        )
    }
}

/// Every running process as (pid, parent pid), or `None` when Windows would
/// not list them.
fn process_rows() -> Option<Vec<(u32, u32)>> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: takes plain values and returns a snapshot handle or
    // INVALID_HANDLE_VALUE.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut table = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).expect("an entry's size fits"),
        ..PROCESSENTRY32W::default()
    };
    // SAFETY: `snapshot` is open, `entry` is sized as the calls require, and
    // the snapshot is closed once after the walk.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while more {
        table.push((entry.th32ProcessID, entry.th32ParentProcessID));
        more = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snapshot) };
    Some(table)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB;

    use super::*;
    use crate::session::tests::fake_agent_exe;

    #[test]
    fn the_environment_block_leaves_out_the_named_variables_ignoring_case_and_ends_in_two_nuls() {
        let vars = [
            ("Path", r"C:\bin"),
            ("SSH_CONNECTION", "203.0.113.9 50022 192.0.2.1 22"),
            ("ssh_client", "203.0.113.9 50022 22"),
            ("APPDATA", r"C:\Users\me\AppData\Roaming"),
        ]
        .map(|(name, value)| (OsString::from(name), OsString::from(value)));
        let block = environment_block(vars, &["SSH_CONNECTION", "SSH_CLIENT"]);
        assert_eq!(&block[block.len() - 2..], &[0, 0]);
        let entries: Vec<String> = block[..block.len() - 1]
            .split(|&unit| unit == 0)
            .filter(|entry| !entry.is_empty())
            .map(String::from_utf16_lossy)
            .collect();
        // Sorted by name, ignoring case, as Windows keeps them.
        assert_eq!(
            entries,
            [r"APPDATA=C:\Users\me\AppData\Roaming", r"Path=C:\bin"]
        );
        assert_eq!(environment_block(Vec::new(), &[]), [0, 0]);
    }

    /// A process table a forced end walks, in which member 2 starts a child
    /// (3) just after the first walk has listed the processes, before
    /// anything is ended, as Git Bash starts a hook while its tree is being
    /// ended. Process 4 is in the tree and exits as soon as it is touched;
    /// 9 names the root as its parent but started before it, so it is
    /// another process that was handed a reused id; 50 is not in the tree.
    struct FakeTable {
        processes: RefCell<Vec<FakeProcess>>,
        walks: Cell<usize>,
    }

    #[derive(Debug, Clone, Copy)]
    struct FakeProcess {
        pid: u32,
        parent: u32,
        started: u64,
        alive: bool,
        suspended: bool,
        ever_suspended: bool,
        exits_when_touched: bool,
    }

    impl FakeTable {
        fn new() -> Self {
            let process = |pid, parent, started| FakeProcess {
                pid,
                parent,
                started,
                alive: true,
                suspended: false,
                ever_suspended: false,
                exits_when_touched: false,
            };
            let mut exiting = process(4, 1, 15);
            exiting.exits_when_touched = true;
            Self {
                processes: RefCell::new(vec![
                    process(1, 70, 10),
                    process(2, 1, 20),
                    exiting,
                    process(9, 1, 5),
                    process(50, 99, 12),
                ]),
                walks: Cell::new(0),
            }
        }

        fn alive(&self) -> Vec<u32> {
            let processes = self.processes.borrow();
            processes
                .iter()
                .filter(|p| p.alive)
                .map(|p| p.pid)
                .collect()
        }

        fn touch(&self, pid: u32, started: u64, act: impl FnOnce(&mut FakeProcess)) -> bool {
            let mut processes = self.processes.borrow_mut();
            let Some(process) = processes
                .iter_mut()
                .find(|p| p.pid == pid && p.alive && p.started == started)
            else {
                return false;
            };
            if process.exits_when_touched {
                process.alive = false;
                return false;
            }
            act(process);
            true
        }
    }

    impl Table for FakeTable {
        fn rows(&self) -> Option<Vec<(u32, u32)>> {
            let rows = self
                .processes
                .borrow()
                .iter()
                .filter(|p| p.alive)
                .map(|p| (p.pid, p.parent))
                .collect();
            self.walks.set(self.walks.get() + 1);
            let mut processes = self.processes.borrow_mut();
            let starter = processes.iter().find(|p| p.pid == 2).copied();
            if self.walks.get() == 1 && starter.is_some_and(|p| p.alive && !p.suspended) {
                processes.push(FakeProcess {
                    pid: 3,
                    parent: 2,
                    started: 30,
                    alive: true,
                    suspended: false,
                    ever_suspended: false,
                    exits_when_touched: false,
                });
            }
            Some(rows)
        }

        fn started(&self, pid: u32) -> Option<u64> {
            let processes = self.processes.borrow();
            processes
                .iter()
                .find(|p| p.pid == pid && p.alive)
                .map(|p| p.started)
        }

        fn suspend(&self, pid: u32, started: u64) -> bool {
            self.touch(pid, started, |p| {
                p.suspended = true;
                p.ever_suspended = true;
            })
        }

        fn resume(&self, pid: u32, started: u64) {
            self.touch(pid, started, |p| p.suspended = false);
        }

        fn terminate(&self, pid: u32, started: u64) -> bool {
            self.touch(pid, started, |p| p.alive = false)
        }
    }

    /// A forced end reaches a child a member started while the tree was
    /// being ended, skips a member that exits as it is touched, and touches
    /// nothing outside the tree.
    #[test]
    fn a_forced_end_ends_a_child_started_between_the_walk_and_the_kill_and_nothing_outside_the_tree()
     {
        let table = FakeTable::new();
        end_tree_now(&table, 1);
        assert_eq!(table.alive(), [9, 50], "{:#?}", table.processes.borrow());
        for process in table.processes.borrow().iter() {
            if [9, 50].contains(&process.pid) {
                assert!(!process.ever_suspended, "{process:?}");
            }
            assert!(!(process.alive && process.suspended), "{process:?}");
        }
    }

    /// The root having gone, there is no tree to find, and nothing is
    /// touched.
    #[test]
    fn a_forced_end_of_a_root_that_has_gone_touches_nothing() {
        let table = FakeTable::new();
        table.processes.borrow_mut()[0].alive = false;
        end_tree_now(&table, 1);
        assert_eq!(table.alive(), [2, 4, 9, 50]);
        assert_eq!(table.walks.get(), 0);
    }

    /// A program that asks to leave the job this process put itself in
    /// starts, outside it.
    #[test]
    fn a_program_that_asks_to_leave_the_job_starts() {
        assert_eq!(Native.end_tree_with_this_process(), Knowable::Known(true));
        let status = Command::new(fake_agent_exe())
            .arg("--fake-exit=0")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_BREAKAWAY_FROM_JOB)
            .status()
            .expect("a program that asks to leave the job may");
        assert!(status.success(), "{status}");
    }
}
