//! Ending a session's whole process tree: the program and everything it
//! started. On Windows the processes under it by parent process id; the
//! process group on macOS and Linux, where the pty makes each session's
//! program a group leader.
//!
//! The same concern ties the host's own tree to its life
//! ([`ProcessTree::end_tree_with_this_process`]), so a host that is killed or
//! crashes takes its sessions with it, as a stop does: a job object on
//! Windows, a guard process on macOS and Linux. The host itself ties only
//! its plugins' programs this way; every session's and plain terminal's
//! tree is the session keeper's (`crate::keeper`), which ties them to its
//! own life instead and is started to outlive the host
//! ([`ProcessTree::prepare_lasting_root`]).
//!
//! The same concern starts a host apart from what starts it
//! ([`ProcessTree::start_detached`]): with no console on Windows, so no
//! window opens for it and none can be closed to end it.
//!
//! Beside the trees, [`OneProcess`] ends one process alone, at once, as a
//! crash would (`TerminateProcess` on Windows, SIGKILL to that pid alone on
//! macOS and Linux), never its tree or group: what `floti end-old-host` ends
//! an older host with, so its session keeper and every program in it carry
//! on.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
pub use linux::{Native, OneProcess};
#[cfg(target_os = "macos")]
pub use macos::{Native, OneProcess};
#[cfg(target_os = "windows")]
pub use windows::{Native, OneProcess};

#[cfg(all(target_os = "linux", any(test, feature = "testkit")))]
pub use linux::descendants;
#[cfg(all(target_os = "macos", any(test, feature = "testkit")))]
pub use macos::descendants;
#[cfg(all(target_os = "windows", any(test, feature = "testkit")))]
pub use windows::descendants;

#[cfg(target_os = "linux")]
pub use linux::console_of;
#[cfg(target_os = "macos")]
pub use macos::console_of;
#[cfg(target_os = "windows")]
pub use windows::console_of;

use floti_protocol::Knowable;

use crate::Result;
use crate::platform::process_table::FixedStart;

/// Where a program started apart ([`ProcessTree::start_apart`]) runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outliving {
    /// Apart from this process: out of any job it is in, on Windows.
    Apart,
    /// In this process's Windows job, which refused to let it go. It still
    /// outlives this process, unless `ends_with_job`: the job ends what it
    /// holds once its last handle closes, which can be before it is done.
    InJob { ends_with_job: bool },
}

/// A program started to outlive this process, as
/// [`ProcessTree::start_detached`] starts a host, and where it runs.
pub struct Detached {
    /// Its process, to tell whether it has exited.
    pub process: Box<dyn Started>,
    /// Out of this process's Windows job, or in it.
    pub outliving: Outliving,
}

impl Detached {
    /// Whether it outlives this process: apart from it, or in a job that
    /// does not end what it holds once its last handle closes. A host in
    /// this host's own job, which a job above it refused to let go of, ends
    /// as soon as this host exits.
    pub fn outlives_this_process(&self) -> bool {
        !matches!(
            self.outliving,
            Outliving::InJob {
                ends_with_job: true
            }
        )
    }
}

impl Detached {
    /// The program, where it outlives this process. One that would not is
    /// ended at once, before it starts anything of its own, and is an error
    /// ([`ENDS_WITH_THIS_PROCESS`]).
    pub fn lasting(mut self) -> std::io::Result<Box<dyn Started>> {
        if self.outlives_this_process() {
            Ok(self.process)
        } else {
            self.process.end();
            Err(std::io::Error::other(ENDS_WITH_THIS_PROCESS))
        }
    }
}

/// Why a program [`ProcessTree::start_detached`] started would not outlive
/// this process, which a relaunch and `floti connect` fail with.
pub const ENDS_WITH_THIS_PROCESS: &str = "a job this process is in let it start only inside that job, which ends what it holds once this process exits, so it would end with it";

/// `ERROR_ACCESS_DENIED`, what Windows answers a start out of a job that
/// does not let what it holds break away.
pub const BREAKAWAY_REFUSED: i32 = 5;

/// Starts a program through `start`, which is told whether to start it out
/// of this process's job: out of it first, and when the job refuses
/// ([`BREAKAWAY_REFUSED`]), inside it, since a program in a job that does not
/// end what it holds still outlives this process. `ends_with_job` is asked
/// only then. Any other failure is the start's own.
pub fn start_outliving(
    start: &mut dyn FnMut(bool) -> std::io::Result<()>,
    ends_with_job: &dyn Fn() -> bool,
) -> std::io::Result<Outliving> {
    match start(true) {
        Ok(()) => Ok(Outliving::Apart),
        Err(err) if err.raw_os_error() == Some(BREAKAWAY_REFUSED) => {
            start(false)?;
            Ok(Outliving::InJob {
                ends_with_job: ends_with_job(),
            })
        }
        Err(err) => Err(err),
    }
}

/// How to end a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Ask it to end, so it can clean up (SIGTERM to the group, or
    /// `taskkill /T` without `/F`).
    Polite,
    /// End it now (SIGKILL, or on Windows each process of the tree
    /// suspended, then ended).
    Forced,
}

/// The OS's way to end a tree of processes.
pub trait ProcessTree {
    /// Ends the tree rooted at `root_pid`. A tree that has already ended is
    /// not an error.
    fn end_tree(&self, root_pid: u32, how: Ending) -> Result<()>;

    /// Whether `pid` is running. Unknown when the OS would not say, never a
    /// guess.
    fn is_alive(&self, pid: u32) -> Knowable<bool>;

    /// When `pid` started ([`ProcessTable::fixed_start`]), which tells it from
    /// an earlier process that had its id.
    ///
    /// [`ProcessTable::fixed_start`]: super::process_table::ProcessTable::fixed_start
    fn fixed_start(&self, pid: u32) -> Option<FixedStart> {
        let _ = pid;
        None
    }

    /// Ends the tree rooted at this process when this process ends, however
    /// it ends: from now on, every program it runs in a terminal (each named
    /// with [`ProcessTree::tie_tree`]) and everything those start end with
    /// it, killed or crashed as much as stopped. Asking again changes
    /// nothing.
    ///
    /// Known(true) once that holds. Unknown when the OS would not arrange
    /// it, which is said once on stderr and is no reason to stop: the
    /// process keeps working, and what it started can outlive a crash.
    fn end_tree_with_this_process(&self) -> Knowable<bool>;

    /// `root_pid`, a program this process has just started in a terminal,
    /// is running: once [`ProcessTree::end_tree_with_this_process`] has
    /// arranged it, its tree ends with this process until
    /// [`ProcessTree::untie_tree`].
    fn tie_tree(&self, root_pid: u32);

    /// The program `root_pid` has exited and been reaped, so its id may be
    /// handed to another process: its tree no longer ends with this one.
    fn untie_tree(&self, root_pid: u32);

    /// Makes `command`, about to be started outside a terminal, the root of
    /// a tree [`ProcessTree::end_tree`] can end: on macOS and Linux the
    /// leader of a process group of its own, since a group is the tree; on
    /// Windows, started with no console window, since the tree is found by
    /// parent. It holds no descriptor of this process's but its
    /// standard three. Nothing else about how it starts changes.
    fn prepare_root(&self, command: &mut std::process::Command) {
        let _ = command;
    }

    /// Makes `command` the root of a tree as [`ProcessTree::prepare_root`]
    /// does, and has it run only where nothing else wants the processor: work
    /// nobody waits for.
    fn prepare_background_root(&self, command: &mut std::process::Command) {
        self.prepare_root(command);
    }

    /// Makes `command` the root of a tree as [`ProcessTree::prepare_root`]
    /// does, and one that outlives this process: it is not tied to this
    /// process's life ([`ProcessTree::end_tree_with_this_process`]). The
    /// session keeper starts this way. On Windows it leaves this process's
    /// job; on macOS and Linux a program outside a terminal is never tied.
    fn prepare_lasting_root(&self, command: &mut std::process::Command) {
        self.prepare_root(command);
    }

    /// Makes `command` a lasting root ([`ProcessTree::prepare_lasting_root`])
    /// that is never this process's child, so nothing here ever has to reap
    /// it, however it ends and whatever this process becomes meanwhile: on
    /// macOS and Linux it is started through an intermediate that exits at
    /// once, and leads a session of its own, so it is reparented away from
    /// this process; an `exec` that keeps this process's id cannot leave it
    /// an unreaped child of the new image. The child `spawn` hands back is
    /// that intermediate, which has exited; the program's own id is what it
    /// says itself. Windows keeps no ended child for its parent, so there it
    /// is a lasting root. The session keeper starts this way.
    fn prepare_orphan_root(&self, command: &mut std::process::Command) {
        self.prepare_lasting_root(command);
    }

    /// Starts `program` with `args` alone: as a lasting root
    /// ([`ProcessTree::prepare_lasting_root`]), with nothing on its standard
    /// input, output and error, and holding nothing of this process's open,
    /// so a pipe this process was handed closes once this process and the
    /// pipe's other holders end, whatever it started. `floti update` opens
    /// the desktop app this way. On macOS and Linux every descriptor but the
    /// standard three is closed at exec already; Windows hands a child every
    /// handle marked inheritable unless it is started with none.
    fn start_alone(
        &self,
        program: &std::path::Path,
        args: &[&str],
    ) -> std::io::Result<Box<dyn Started>> {
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        self.prepare_lasting_root(&mut command);
        Ok(Box::new(command.spawn()?))
    }

    /// Starts a host, `program` with `args`, detached from this process: as
    /// [`ProcessTree::start_alone`] starts a program, and with each variable
    /// `env_remove` names left out of the environment it gets from this
    /// process. Every start of a host by floti goes through here: a relaunch
    /// ([`ProcessTree::replace_this_process`]) and `floti connect`.
    ///
    /// On Windows it has no console (`DETACHED_PROCESS`), so no window opens
    /// for it, however it was started, and none can be closed to end it;
    /// `CREATE_NO_WINDOW` would give it a console all the same, hidden. It
    /// leads a process group of its own (`CREATE_NEW_PROCESS_GROUP`), gets no
    /// handle of this process's, and leaves this process's job, or stays in
    /// it when the job refuses ([`start_outliving`]); the answer says which.
    /// On macOS and Linux it starts as `start_alone` starts a program, and
    /// is always [`Outliving::Apart`].
    fn start_detached(
        &self,
        program: &std::path::Path,
        args: &[&str],
        env_remove: &[&str],
    ) -> std::io::Result<Detached> {
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        for name in env_remove {
            command.env_remove(name);
        }
        self.prepare_lasting_root(&mut command);
        Ok(Detached {
            process: Box::new(command.spawn()?),
            outliving: Outliving::Apart,
        })
    }

    /// Starts `program` with `args` apart: with nothing on its standard
    /// input, output and error, holding nothing of this process's open, and
    /// never this process's child ([`ProcessTree::prepare_orphan_root`]), so
    /// it outlives this process and leaves nothing for an `exec` that keeps
    /// this process's id to reap. `floti update --from-desktop` starts this
    /// way. Windows starts it alone ([`ProcessTree::start_alone`]), which
    /// passes it no handle, out of this process's job, or inside it when the
    /// job refuses ([`start_outliving`]); the answer says which.
    fn start_apart(&self, program: &std::path::Path, args: &[&str]) -> std::io::Result<Outliving> {
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        self.prepare_orphan_root(&mut command);
        let mut intermediate = command.spawn()?;
        // On macOS and Linux it has exited already; reaped here.
        let _ = intermediate.wait();
        Ok(Outliving::Apart)
    }

    /// Starts `program` with `args` apart, as [`ProcessTree::start_apart`]
    /// does, or not at all: one that would end with this process is ended at
    /// once and is an error ([`Detached::lasting`]). What `floti restart` runs
    /// itself by where its own process ends with the host or the keeper.
    fn start_lasting(&self, program: &std::path::Path, args: &[&str]) -> std::io::Result<()> {
        self.start_apart(program, args).map(drop)
    }

    /// Starts `program` with `args` in this process's place: what a host
    /// stopped to be relaunched on a new floti does last. On macOS and Linux
    /// this process's image is replaced (`exec`), so the new program keeps
    /// this process's id and whatever started it, launchd, the systemd user
    /// unit or a desktop, goes on holding it. Windows has no `exec`: the
    /// program is started detached ([`ProcessTree::start_detached`]), with
    /// no console, and this returns once it has started, for the caller to
    /// exit. An `exec` that fails falls back to that too, saying so in the
    /// log, so a failed replacement still leaves a host: a LaunchAgent
    /// restarts nothing. A start that would end when this process does
    /// ([`Detached::outlives_this_process`]) is an error
    /// ([`ENDS_WITH_THIS_PROCESS`]), as a start that failed is: the new host
    /// would be gone as soon as this one exits, so it is ended at once
    /// ([`Started::end`]) rather than cut off partway through its start.
    fn replace_this_process(
        &self,
        program: &std::path::Path,
        args: &[&str],
    ) -> std::io::Result<()> {
        self.start_detached(program, args, &[])?.lasting().map(drop)
    }
}

/// A program [`ProcessTree::start_alone`] or
/// [`ProcessTree::start_detached`] started.
pub trait Started: Send {
    /// Its exit code once it has exited (no code when a signal ended it),
    /// nothing while it runs or when that cannot be told.
    fn exited(&mut self) -> Option<Option<i32>>;

    /// Ends it at once, if it still runs: a start that would not outlive
    /// this process is ended before it gets far enough to start anything of
    /// its own. One that has exited already is left as it is.
    fn end(&mut self);
}

impl Started for std::process::Child {
    fn exited(&mut self) -> Option<Option<i32>> {
        match self.try_wait() {
            Ok(Some(status)) => Some(status.code()),
            _ => None,
        }
    }

    fn end(&mut self) {
        if self.kill().is_ok() {
            let _ = self.wait();
        }
    }
}

/// Every process under `root` in `table`, a list of (pid, parent pid): its
/// children, theirs and so on. `is_child(parent, pid)` says whether a row
/// naming `parent` really is that process's child, for an OS that hands a
/// dead parent's pid to a new process without telling its children.
#[cfg(any(test, feature = "testkit"))]
fn tree_under(table: &[(u32, u32)], root: u32, is_child: impl Fn(u32, u32) -> bool) -> Vec<u32> {
    let mut found: Vec<u32> = Vec::new();
    let mut parents = vec![root];
    while let Some(parent) = parents.pop() {
        for &(pid, of) in table {
            if of == parent && pid != root && !found.contains(&pid) && is_child(parent, pid) {
                found.push(pid);
                parents.push(pid);
            }
        }
    }
    found
}
