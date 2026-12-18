//! The user's shell running one command line, as if they had typed it there.
//!
//! A command child (`floti agent run`) is a plain command on the user's own
//! shell: PowerShell on Windows (`pwsh.exe` where it is found, else
//! `powershell.exe`), the login shell on macOS and Linux (`$SHELL`, else
//! `/bin/sh`). What differs is which shell, how it is told to run a line and
//! quote the words of one, and how its exit code comes out, so each OS is a
//! file here. Each is plain arithmetic over the user's environment and the
//! shells found, so all three are compiled and tested on every OS; the build
//! picks one as [`Native`].

pub mod linux;
pub mod macos;
mod posix;
pub mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::ffi::OsString;
use std::path::PathBuf;

use super::folders::UserEnv;

#[cfg(test)]
mod tests;

/// The system's own command processor about to run one line, as an agent
/// that runs its hooks there starts it: `program` with `args`, then
/// `as_written` appended as the program reads it
/// (`ProgramLauncher::append_as_written`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemRun {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub as_written: String,
}

/// A shell and the arguments that make it run one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// Where a shell is looked for by file name, such as `pwsh.exe`: its path
/// where it is installed.
pub type FindShell<'a> = &'a dyn Fn(&str) -> Option<PathBuf>;

/// The kind of shell a user of this OS types lines into, for a line that
/// differs between them, such as an installer's one-line install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellFamily {
    /// PowerShell, on Windows.
    PowerShell,
    /// A POSIX shell (sh, bash, zsh), on macOS and Linux.
    Posix,
}

/// One OS's way to run a command line in the user's shell.
pub trait CommandShell {
    /// The kind of shell this OS's users type lines into.
    fn family(&self) -> ShellFamily;

    /// The shell for the user `env` describes, found through `find`, and its
    /// arguments to run `line` and exit with the line's own exit code.
    fn run_line(&self, env: &UserEnv, find: FindShell<'_>, line: &str) -> ShellCommand;

    /// `words` (a program and its arguments) as the one line this OS's shell
    /// reads back as exactly those words.
    fn command_line(&self, words: &[String]) -> String;

    /// `words` as the one line the system's own command processor reads
    /// back as exactly those words, for an agent that runs a command it is
    /// given there rather than in the user's shell (Antigravity's hooks):
    /// `cmd.exe /s /c` on Windows, `/bin/sh -c` on macOS and Linux.
    fn system_line(&self, words: &[String]) -> String;

    /// The system's command processor for the user `env` describes, started
    /// to run `line` the way such an agent starts it.
    fn system_run(&self, env: &UserEnv, line: &str) -> SystemRun;

    /// The commands of the user's own that the system's command processor
    /// runs before every line it is started with as [`Self::system_run`]
    /// starts it: on Windows cmd's `AutoRun`, which `cmd /s /c` runs since
    /// it is not given `/d`. Read only. `Some(Err)` when they could not be
    /// read; `None`, Unknown, on an OS where none is known of, the default.
    fn system_auto_run(&self) -> Option<Result<Vec<AutoRun>, String>> {
        None
    }
}

/// A command the system's command processor runs before every line
/// ([`CommandShell::system_auto_run`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoRun {
    /// Where it is set, such as
    /// `HKEY_CURRENT_USER\Software\Microsoft\Command Processor`.
    pub place: String,
    /// The one line, typed in this OS's shell, that takes it out.
    pub removal: String,
}
