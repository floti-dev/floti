//! Starting a program on macOS and Linux: as it is. A script with a shebang
//! runs through its interpreter without anyone quoting anything.

use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::command_line::CommandLineRules;
use super::{Program, ProgramLauncher, as_given};

/// Linux's `MAX_ARG_STRLEN`: the most one argument or variable may be, with
/// its NUL, in pages.
const PAGES_PER_STRING: usize = 32;

/// `sysconf(name)`, or `fallback` where the system answers no limit.
fn sysconf_or(name: libc::c_int, fallback: usize) -> usize {
    // SAFETY: sysconf reads a limit.
    let answer = unsafe { libc::sysconf(name) };
    usize::try_from(answer)
        .ok()
        .filter(|&value| value > 0)
        .unwrap_or(fallback)
}

/// The rules of this system's `execve`: `_SC_ARG_MAX` for the arguments
/// and environment together, and, with `per_string`, Linux's limit on one
/// string. POSIX's least `ARG_MAX`, 4,096, where the system answers none.
pub(super) fn rules(per_string: bool) -> CommandLineRules {
    CommandLineRules::Unix {
        total: sysconf_or(libc::_SC_ARG_MAX, 4_096),
        per_string: per_string.then(|| PAGES_PER_STRING * sysconf_or(libc::_SC_PAGESIZE, 4_096)),
        pointer: std::mem::size_of::<usize>(),
    }
}

/// The implementation macOS and Linux share.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl ProgramLauncher for Native {
    fn resolve(&self, program: &OsStr, args: &[OsString]) -> Program {
        as_given(program, args)
    }

    /// As `execvp` looks: as given for a name with a slash in it, otherwise
    /// in each `PATH` folder, for a file with an execute bit set.
    fn find(&self, program: &OsStr) -> Option<PathBuf> {
        let named = Path::new(program);
        if named.components().count() > 1 || named.is_absolute() {
            return runnable(named).then(|| named.to_path_buf());
        }
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(|dir| dir.join(named))
            .find(|candidate| runnable(candidate))
    }

    /// Linux's, whose launcher this is: `_SC_ARG_MAX` for everything, and
    /// 32 pages for one string. macOS's launcher gives its own.
    fn command_line_rules(&self) -> CommandLineRules {
        rules(true)
    }

    #[cfg(any(test, feature = "testkit"))]
    fn write_wrapper_script(
        &self,
        folder: &Path,
        name: &str,
        program: &Path,
        leading: &[&Path],
    ) -> String {
        let words: String = std::iter::once(program)
            .chain(leading.iter().copied())
            .map(|word| format!("'{}' ", word.display().to_string().replace('\'', r"'\''")))
            .collect();
        let path = folder.join(name);
        std::fs::write(&path, format!("#!/bin/sh\nexec {words}\"$@\"\n"))
            .expect("write a shell script");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("make the script runnable");
        name.to_owned()
    }

    #[cfg(any(test, feature = "testkit"))]
    fn write_npm_bin(&self, prefix: &Path, name: &str, script: &Path, node: &Path) -> PathBuf {
        let bin = prefix.join("bin");
        std::fs::create_dir_all(&bin).expect("make the bin folder");
        bin.join(self.write_wrapper_script(&bin, name, node, &[script]))
    }
}

/// A file, following links, with an execute bit set.
fn runnable(path: &Path) -> bool {
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}
