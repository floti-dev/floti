//! The program behind the batch file npm puts on `PATH` for OpenCode 2.
//!
//! The package brings a program of the computer's own kind, so npm's batch
//! file names an `.exe` and no script. Floti runs that program itself, so that
//! no argument passes through `cmd.exe`. On macOS and Linux npm leaves a link
//! to it, which runs as it is.

use std::path::{Path, PathBuf};

use crate::platform::launcher::batch;

/// How npm's batch files write the folder they are in.
const OWN_FOLDER: [&str; 2] = ["%dp0%\\", "%~dp0\\"];

/// The most of a batch file that is read.
const AT_MOST: u64 = 64 * 1024;

/// The program the batch file `executable` starts, where it is one that names
/// a program there is; `None` for anything else.
pub fn program_behind(executable: &Path) -> Option<PathBuf> {
    use std::io::Read as _;
    if !batch::is_batch_file(executable) {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(executable)
        .ok()?
        .take(AT_MOST)
        .read_to_string(&mut text)
        .ok()?;
    let mut program = executable.parent()?.to_path_buf();
    program.extend(named(&text)?.split('\\'));
    program.is_file().then_some(program)
}

/// The path, from the batch file's folder, of the program its last line with
/// one passes every argument to.
fn named(text: &str) -> Option<&str> {
    text.lines().rev().find_map(|line| {
        let quoted = line
            .trim_end()
            .strip_suffix("%*")?
            .trim_end()
            .strip_suffix('"')?;
        let path = &quoted[quoted.rfind('"')? + 1..];
        OWN_FOLDER
            .iter()
            .find_map(|folder| path.strip_prefix(folder))
            .filter(|path| !path.contains('%') && path.to_ascii_lowercase().ends_with(".exe"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn the_program_npms_batch_file_names_is_run_where_it_is_there() {
        let dirs = TestDirs::new();
        let prefix = dirs.folder("npm prefix");
        let shim = |name: &str, line: &str| {
            let file = prefix.join(name);
            std::fs::write(&file, format!("@ECHO off\r\nCALL :find_dp0\r\n{line}\r\n")).unwrap();
            file
        };
        let today = shim(
            "opencode.cmd",
            r#""%dp0%\node_modules\@opencode\cli\bin\opencode.exe"   %*"#,
        );
        assert_eq!(program_behind(&today), None, "it is not there");

        let program = prefix.join("node_modules/@opencode/cli/bin/opencode.exe");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "").unwrap();
        let found = program_behind(&today).expect("the program");
        assert_eq!(
            std::fs::canonicalize(found).unwrap(),
            std::fs::canonicalize(&program).unwrap()
        );

        for other in [
            shim(
                "a.cmd",
                r#""%_prog%"  "%dp0%\node_modules\opencode-ai\bin\opencode" %*"#,
            ),
            shim("b.cmd", r#""%ELSEWHERE%\opencode.exe" %*"#),
            shim(
                "c.txt",
                r#""%dp0%\node_modules\@opencode\cli\bin\opencode.exe" %*"#,
            ),
            prefix.join("none.cmd"),
        ] {
            assert_eq!(program_behind(&other), None, "{}", other.display());
        }
    }
}
