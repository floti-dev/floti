//! Running an agent's program as the OS needs it run.
//!
//! On Windows an agent CLI is often installed as a batch file (`codex.cmd`,
//! which npm and scoop write), and a batch file only runs through `cmd.exe`,
//! which parses its command line under rules of its own. The Windows
//! implementation finds the program on `PATH`. An npm shim runs as the Node
//! script it would have run, with Node itself ([`npm_shim`]), so no argument
//! passes through `cmd.exe` at all; any other batch file runs through
//! `cmd.exe` with the line it should read handed over in a variable
//! ([`batch`]), so no argument is re-parsed by a shell, though a `"` in one
//! cannot reach the program. On macOS and Linux a program runs as it is.

pub mod batch;
pub mod command_line;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod npm_shim;
#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// What the program `name` is called as a file.
pub fn file_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A program ready to start: what to run, its arguments, and variables it
/// needs on top of the session's environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

impl Program {
    /// Whether it is a batch file run through `cmd.exe`, which does not pass
    /// every argument on as it is ([`batch::changes`]).
    pub fn runs_through_batch(&self) -> bool {
        self.env.iter().any(|(name, _)| name == batch::LINE_VAR)
    }
}

/// The OS's way to start a program by name with an argument list.
pub trait ProgramLauncher {
    /// What to start for `program` with `args`, each argument reaching the
    /// program as one argument, unchanged.
    fn resolve(&self, program: &OsStr, args: &[OsString]) -> Program;

    /// The file `program` names, found as the OS would start it: as given
    /// when it names a folder, otherwise in each `PATH` folder. Only a file
    /// this user may run counts. `None` when there is none.
    fn find(&self, program: &OsStr) -> Option<PathBuf>;

    /// How this OS limits the command line a program starts with
    /// ([`command_line`]), for checking a launch before it is started.
    fn command_line_rules(&self) -> command_line::CommandLineRules;

    /// Folders a user's command-line programs are installed in that a
    /// program started at sign-in may not have on its `PATH`, looked in
    /// before it: `~/.local/bin` everywhere, which native installers use.
    fn user_bin_folders(&self, home: &Path) -> Vec<PathBuf> {
        vec![home.join(".local").join("bin")]
    }

    /// Makes `command`, a program about to be started outside a terminal
    /// with its output read, open no window: on Windows a console program
    /// started by a process with no console (a host a desktop started runs
    /// detached, with none) would otherwise open one of its own. Nothing
    /// else about how it starts changes.
    fn windowless(&self, command: &mut std::process::Command) {
        let _ = command;
    }

    /// Appends `line` to `command` for a program that reads the rest of its
    /// own command line as written, such as `wsl.exe` after `--` ("Pass the
    /// remaining command line as is"). On Windows, where a program is given
    /// one command line and splits it itself, the line goes on as it is,
    /// never quoted as one argument; on macOS and Linux, where a program is
    /// given a list of arguments, it is one more argument.
    fn append_as_written(&self, command: &mut std::process::Command, line: &str) {
        command.arg(line);
    }

    /// For a test: writes in `folder` the script this OS's users write to
    /// run another program, which runs `program` with `leading` and then
    /// every argument it is given: a batch file on Windows, a shell script
    /// with its execute bit set on macOS and Linux. Answers the script's file
    /// name.
    #[cfg(any(test, feature = "testkit"))]
    fn write_wrapper_script(
        &self,
        folder: &Path,
        name: &str,
        program: &Path,
        leading: &[&Path],
    ) -> String;

    /// For a test: writes under the npm prefix `prefix` the program npm's
    /// global install leaves for a package's bin `script` (a path under
    /// `prefix`), named `name`, run under `node`: on Windows npm's batch shim
    /// ([`npm_shim`]) with `node` beside it as `node.exe`, as an install
    /// that brings its own Node has; on macOS and Linux an executable
    /// `bin/<name>` that runs `node` on the script. Answers the program.
    #[cfg(any(test, feature = "testkit"))]
    fn write_npm_bin(&self, prefix: &Path, name: &str, script: &Path, node: &Path) -> PathBuf;
}

/// The longest file read as a possible npm shim: a shim is a few hundred
/// bytes, and a program's binary is never read whole to find out.
const SHIM_AT_MOST: u64 = 4096;

/// How many folders above an npm package's script its `package.json` is
/// looked for in: `bin/codex.js` has it one folder up.
const PACKAGE_DEPTH: usize = 3;

/// What a program file is on disk now, for noticing that it was replaced
/// without running it: the file it runs (an npm shim's script, else the
/// program itself), its size, when it was last written and created, and for
/// a script of an npm package the version its `package.json` names. An
/// update in place keeps the path, and npm writes a package's files with a
/// fixed modified time and often the same script from one version to the
/// next; where the file system keeps no creation time, the package's version
/// is what tells the two installs apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIdentity {
    file: PathBuf,
    len: u64,
    modified: Option<std::time::SystemTime>,
    created: Option<std::time::SystemTime>,
    package_version: Option<String>,
}

impl FileIdentity {
    /// `program`'s identity, read from the disk with no process started;
    /// `None` when the file cannot be read.
    pub fn of(program: &Path) -> Option<Self> {
        let file = shim_script(program).unwrap_or_else(|| program.to_path_buf());
        let meta = std::fs::metadata(&file).ok()?;
        Some(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            created: meta.created().ok(),
            package_version: package_version(&file),
            file,
        })
    }
}

/// The version the `package.json` of the npm package `file` is a script of
/// names: the nearest one above it, links resolved, as npm links a package's
/// bin to its script. `None` for a file that is no JavaScript, or in no
/// package with a version.
fn package_version(file: &Path) -> Option<String> {
    let script = file
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| matches!(ext, "js" | "mjs" | "cjs"));
    if !script {
        return None;
    }
    let real = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let manifest = real
        .ancestors()
        .skip(1)
        .take(PACKAGE_DEPTH)
        .map(|folder| folder.join("package.json"))
        .find(|manifest| manifest.is_file())?;
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(manifest).ok()?).ok()?;
    manifest.get("version")?.as_str().map(str::to_owned)
}

/// The script `program` runs under Node, where it is an npm batch shim.
fn shim_script(program: &Path) -> Option<PathBuf> {
    use std::io::Read as _;
    let file = std::fs::File::open(program).ok()?;
    if file.metadata().ok()?.len() > SHIM_AT_MOST {
        return None;
    }
    let mut text = String::new();
    file.take(SHIM_AT_MOST).read_to_string(&mut text).ok()?;
    npm_shim::script_of(program, &text)
}

/// `program` with `args`, unchanged.
pub(crate) fn as_given(program: &OsStr, args: &[OsString]) -> Program {
    Program {
        program: program.to_owned(),
        args: args.to_vec(),
        env: Vec::new(),
    }
}
