//! Starting a program on Windows: an npm batch shim runs as the Node script
//! it would run, with Node itself; any other batch file goes through
//! `cmd.exe` with its line in a variable; anything else runs as it is.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::command_line::CommandLineRules;
use super::{Program, ProgramLauncher, as_given, batch, npm_shim};

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl ProgramLauncher for Native {
    fn resolve(&self, program: &OsStr, args: &[OsString]) -> Program {
        match find_program(program) {
            Some(found) if batch::is_batch_file(&found) => {
                if let Some((node, script)) = node_script(&found) {
                    return Program {
                        program: node.into_os_string(),
                        args: std::iter::once(script.into_os_string())
                            .chain(args.iter().cloned())
                            .collect(),
                        env: Vec::new(),
                    };
                }
                Program {
                    program: comspec(),
                    args: batch::cmd_args(),
                    env: vec![(batch::LINE_VAR.into(), batch::line(&found, args).into())],
                }
            }
            _ => as_given(program, args),
        }
    }

    fn find(&self, program: &OsStr) -> Option<PathBuf> {
        find_program(program)
    }

    /// One command line of 32,767 UTF-16 units, with room for a launcher
    /// script's own start of its program, and `cmd.exe`'s 8,191 for a batch
    /// file's line.
    fn command_line_rules(&self) -> CommandLineRules {
        CommandLineRules::WINDOWS
    }

    fn windowless(&self, command: &mut std::process::Command) {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    fn append_as_written(&self, command: &mut std::process::Command, line: &str) {
        use std::os::windows::process::CommandExt;
        command.raw_arg(line);
    }

    #[cfg(any(test, feature = "testkit"))]
    fn write_wrapper_script(
        &self,
        folder: &Path,
        name: &str,
        program: &Path,
        leading: &[&Path],
    ) -> String {
        let file = format!("{name}.cmd");
        let words: String = std::iter::once(program)
            .chain(leading.iter().copied())
            .map(|word| format!("\"{}\" ", word.display()))
            .collect();
        let script = format!("@{words}%*\r\n");
        std::fs::write(folder.join(&file), script).expect("write a batch file");
        file
    }

    #[cfg(any(test, feature = "testkit"))]
    fn write_npm_bin(&self, prefix: &Path, name: &str, script: &Path, node: &Path) -> PathBuf {
        let beside = prefix.join("node.exe");
        if std::fs::hard_link(node, &beside).is_err() {
            std::fs::copy(node, &beside).expect("put Node beside the shim");
        }
        let relative: Vec<String> = script
            .strip_prefix(prefix)
            .expect("the script is under the prefix")
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let shim = prefix.join(format!("{name}.cmd"));
        std::fs::write(&shim, npm_shim::written(&relative.join("\\"))).expect("write the shim");
        shim
    }
}

/// The Node and the script an npm shim `shim` runs. `None` for a batch file
/// that is not such a shim, or with no `node.exe` to run it.
fn node_script(shim: &Path) -> Option<(PathBuf, PathBuf)> {
    let text = std::fs::read(shim).ok()?;
    let script = npm_shim::script_of(shim, &String::from_utf8_lossy(&text))?;
    let node = node_for(shim, std::env::var_os("PATH").as_deref())?;
    Some((node, script))
}

/// The Node a shim runs on: the `node.exe` beside it where there is one, as
/// the shim prefers, else the first `node.exe` in `path`. Only an `.exe`:
/// a `node.cmd` or `node.bat` earlier on `PATH` would put the arguments
/// back through `cmd.exe`, so it is passed over.
fn node_for(shim: &Path, path: Option<&OsStr>) -> Option<PathBuf> {
    const NODE: &str = "node.exe";
    let beside = shim.with_file_name(NODE);
    if beside.is_file() {
        return Some(beside);
    }
    std::env::split_paths(path?)
        .map(|dir| dir.join(NODE))
        .find(|node| node.is_file())
}

/// `%ComSpec%`, or `cmd.exe` on `PATH` when it is not set.
fn comspec() -> OsString {
    std::env::var_os("ComSpec")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "cmd.exe".into())
}

/// Where `program` is, as `CreateProcess` and a shell would look: as given
/// when it names a folder, otherwise in each `PATH` folder, trying each
/// `PATHEXT` extension when it has none of its own.
fn find_program(program: &OsStr) -> Option<PathBuf> {
    let program = Path::new(program);
    let extensions = extensions(program);
    let candidates = |dir: &Path| -> Vec<PathBuf> {
        extensions
            .iter()
            .map(|ext| {
                let mut name = dir.join(program).into_os_string();
                name.push(ext);
                PathBuf::from(name)
            })
            .collect()
    };
    if program.components().count() > 1 || program.is_absolute() {
        return candidates(Path::new(""))
            .into_iter()
            .find(|path| path.is_file());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| candidates(&dir))
        .find(|path| path.is_file())
}

/// The extensions to try: none for a name that has one, `PATHEXT`'s for a
/// name that does not.
fn extensions(program: &Path) -> Vec<OsString> {
    if program.extension().is_some() {
        return vec![OsString::new()];
    }
    let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
    pathext
        .split(';')
        .filter(|ext| !ext.is_empty())
        .map(|ext| OsString::from(ext.to_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    fn touch(path: &Path) -> PathBuf {
        std::fs::write(path, b"").unwrap();
        path.to_owned()
    }

    #[test]
    fn a_shim_runs_on_the_node_exe_beside_it_or_the_first_on_path_never_a_batch_node() {
        let dirs = TestDirs::new();
        let shims = dirs.folder("npm prefix");
        let shim = touch(&shims.join("codex.cmd"));
        let early = dirs.folder("early & 'bin'");
        touch(&early.join("node.cmd"));
        touch(&early.join("node.bat"));
        touch(&early.join("node"));
        let late = dirs.folder("late bin");
        let node = touch(&late.join("node.exe"));
        let path = std::env::join_paths([&early, &late]).unwrap();

        assert_eq!(node_for(&shim, Some(&path)), Some(node));
        let only_batch = std::env::join_paths([&early]).unwrap();
        assert_eq!(node_for(&shim, Some(&only_batch)), None);
        assert_eq!(node_for(&shim, None), None);

        let beside = touch(&shims.join("node.exe"));
        assert_eq!(node_for(&shim, Some(&path)), Some(beside));
    }
}
