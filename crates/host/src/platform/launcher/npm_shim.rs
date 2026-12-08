//! The script an npm batch shim runs under Node, read from the shim's text.
//!
//! npm installs a command-line program on Windows as `<name>.cmd`, written by
//! its `cmd-shim`, which runs `node` (its own `node.exe` beside the shim, else
//! `node` on `PATH`) on a script under the shim's folder:
//!
//! ```text
//! endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\node_modules\@openai\codex\bin\codex.js" %*
//! ```
//!
//! An older `cmd-shim` wrote `"%~dp0\node.exe"  "%~dp0\…\cli.js" %*` and
//! `node  "%~dp0\…\cli.js" %*`. Run through `cmd.exe`, every argument is
//! re-parsed by it, and an argument holding a `"` cannot reach the program at
//! all, so the launcher runs Node on the script itself instead. A shim in
//! any other shape is not read: it is run as a batch file.
//!
//! Pure text, compiled on every OS so its rules are tested everywhere; only
//! the Windows launcher uses it.

use std::path::{Path, PathBuf};

/// The folder the shim is in, as each `cmd-shim` spells it.
const SHIM_FOLDERS: [&str; 2] = ["%dp0%\\", "%~dp0\\"];

/// How a shim names Node before the script, quoted; it may also name it as
/// the bare word `node`.
const NODE_QUOTED: [&str; 3] = ["\"%_prog%\"", "\"%dp0%\\node.exe\"", "\"%~dp0\\node.exe\""];

/// The script `shim`, the text of an npm batch shim, runs under Node, as a
/// path relative to the shim's folder; `None` for text that is not such a
/// shim, or that passes Node anything between it and the script.
pub fn script(shim: &str) -> Option<PathBuf> {
    if !shim.contains("node.exe") {
        return None;
    }
    shim.lines().find_map(script_on)
}

/// The script one line of a shim runs: `<node> "<folder>\<script>" %*`.
fn script_on(line: &str) -> Option<PathBuf> {
    let before_args = line.trim_end().strip_suffix("%*")?.trim_end();
    let quoted = before_args.strip_suffix('"')?;
    let open = quoted.rfind('"')?;
    let token = &quoted[open + 1..];
    let relative = SHIM_FOLDERS
        .iter()
        .find_map(|folder| token.strip_prefix(folder))?;
    let lower = relative.to_ascii_lowercase();
    if relative.is_empty()
        || relative.contains('%')
        || ![".js", ".cjs", ".mjs"]
            .iter()
            .any(|ext| lower.ends_with(ext))
    {
        return None;
    }
    let node = quoted[..open].trim_end();
    let last_word = node.rsplit([' ', '\t']).next().unwrap_or(node);
    if !NODE_QUOTED.iter().any(|word| node.ends_with(word)) && last_word != "node" {
        return None;
    }
    Some(relative.split('\\').collect())
}

/// The shim today's `cmd-shim` writes for the script at `relative` (from the
/// shim's folder, `\`-separated), as an npm install leaves it.
pub fn written(relative: &str) -> String {
    [
        "@ECHO off",
        "GOTO start",
        ":find_dp0",
        "SET dp0=%~dp0",
        "EXIT /b",
        ":start",
        "SETLOCAL",
        "CALL :find_dp0",
        "",
        r#"IF EXIST "%dp0%\node.exe" ("#,
        r#"  SET "_prog=%dp0%\node.exe""#,
        ") ELSE (",
        r#"  SET "_prog=node""#,
        "  SET PATHEXT=%PATHEXT:;.JS;=;%",
        ")",
        "",
        &format!(
            r#"endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\{relative}" %*"#
        ),
        "",
    ]
    .join("\r\n")
}

/// The script `shim_file` runs under Node, beside it, where it is an npm
/// shim whose script is there.
pub fn script_of(shim_file: &Path, text: &str) -> Option<PathBuf> {
    let script = shim_file.parent()?.join(script(text)?);
    script.is_file().then_some(script)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURRENT: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";

    const OLDER: &str = "@IF EXIST \"%~dp0\\node.exe\" (\r\n  \"%~dp0\\node.exe\"  \"%~dp0\\node_modules\\tool\\cli.js\" %*\r\n) ELSE (\r\n  @SETLOCAL\r\n  @SET PATHEXT=%PATHEXT:;.JS;=;%\r\n  node  \"%~dp0\\node_modules\\tool\\cli.js\" %*\r\n)\r\n";

    fn parts(path: &Path) -> Vec<String> {
        path.components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_shim_written_for_a_test_is_todays_cmd_shim() {
        assert_eq!(written(r"node_modules\@openai\codex\bin\codex.js"), CURRENT);
    }

    #[test]
    fn todays_cmd_shim_runs_the_package_script_under_node() {
        let found = script(CURRENT).expect("an npm shim");
        assert_eq!(
            parts(&found),
            ["node_modules", "@openai", "codex", "bin", "codex.js"]
        );
    }

    #[test]
    fn an_older_cmd_shim_is_read_too() {
        let found = script(OLDER).expect("an npm shim");
        assert_eq!(parts(&found), ["node_modules", "tool", "cli.js"]);
    }

    #[test]
    fn a_batch_file_of_any_other_shape_is_not_a_shim() {
        for text in [
            // A wrapper a person wrote.
            "@\"C:\\Program Files\\nodejs\\node.exe\" \"C:\\x\\cli.js\" %*\r\n",
            // Node given a flag before the script.
            "@ECHO off\r\nIF EXIST \"%dp0%\\node.exe\" (x)\r\n\"%_prog%\" --inspect \"%dp0%\\cli.js\" %*\r\n",
            // A shim for a program that is not Node's.
            "@ECHO off\r\n\"%dp0%\\tool.exe\" %*\r\n",
            // Not a script.
            "@ECHO off\r\nIF EXIST \"%dp0%\\node.exe\" (x)\r\n\"%_prog%\" \"%dp0%\\tool.exe\" %*\r\n",
            "",
        ] {
            assert_eq!(script(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_shim_whose_script_is_not_there_is_run_as_a_batch_file() {
        let dirs = crate::testkit::TestDirs::new();
        let dir = dirs.folder("npm prefix");
        std::fs::create_dir_all(dir.join("node_modules/@openai/codex/bin")).unwrap();
        let shim = dir.join("codex.cmd");
        assert_eq!(script_of(&shim, CURRENT), None);
        std::fs::write(dir.join("node_modules/@openai/codex/bin/codex.js"), "").unwrap();
        assert_eq!(
            script_of(&shim, CURRENT),
            Some(dir.join("node_modules/@openai/codex/bin/codex.js"))
        );
    }
}
