//! Windows: PowerShell, `pwsh.exe` where it is found, else `powershell.exe`,
//! started with `-NoLogo -Command`.
//!
//! A `-Command` run exits 1 for any failure and drops a native program's own
//! code, so the line is followed by a check that exits with it: 0 when the
//! last command succeeded, else the native program's code, else 1.
//!
//! The system's own command processor is `cmd.exe`, which an agent that runs
//! its hooks there starts as `cmd /s /c "<line>"` (Antigravity 1.6.0, with no
//! `/d`): `/s` takes off the quotes around the line and nothing else, so the
//! line is spelled for cmd's own reading and then for the program's. `/d`
//! only keeps a registry AutoRun command from running first; it changes
//! nothing in how cmd reads the line, so the spelling holds with it or
//! without it. Without it, an `AutoRun` value under `Software\Microsoft\Command
//! Processor`, the machine's then the user's, runs before every such line,
//! and anything it prints is read as the line's own output
//! ([`CommandShell::system_auto_run`]).

use std::path::PathBuf;

use super::{AutoRun, CommandShell, FindShell, ShellCommand, ShellFamily, SystemRun};
use crate::platform::folders::UserEnv;
use crate::platform::user_path::windows::registry::{self, Hive};

/// The key, in either hive, whose `AutoRun` value cmd runs first.
pub const AUTO_RUN_KEY: &str = r"Software\Microsoft\Command Processor";

/// The Windows shell.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

/// What follows the user's line, on a line of its own so that a comment at
/// the end of theirs cannot swallow it.
const EXIT_WITH_THE_LINES_CODE: &str =
    "if ($?) { exit 0 } elseif ($LASTEXITCODE) { exit $LASTEXITCODE } else { exit 1 }";

impl CommandShell for Native {
    fn family(&self) -> ShellFamily {
        ShellFamily::PowerShell
    }

    fn run_line(&self, _env: &UserEnv, find: FindShell<'_>, line: &str) -> ShellCommand {
        let program = ["pwsh.exe", "powershell.exe"]
            .into_iter()
            .find_map(find)
            // Windows PowerShell is part of Windows, so the system finds it.
            .unwrap_or_else(|| "powershell.exe".into());
        ShellCommand {
            program,
            args: vec![
                "-NoLogo".into(),
                "-Command".into(),
                format!("{line}\n{EXIT_WITH_THE_LINES_CODE}").into(),
            ],
        }
    }

    fn command_line(&self, words: &[String]) -> String {
        let Some((program, arguments)) = words.split_first() else {
            return String::new();
        };
        let mut line = String::new();
        // A quoted program is a string, which only `&` runs.
        if !is_plain(program) {
            line.push_str("& ");
        }
        line.push_str(&quote(program));
        for argument in arguments {
            line.push(' ');
            line.push_str(&quote(argument));
        }
        line
    }

    fn system_line(&self, words: &[String]) -> String {
        let Some((program, arguments)) = words.split_first() else {
            return String::new();
        };
        let mut line = cmd_program(program);
        for argument in arguments {
            line.push(' ');
            line.push_str(&cmd_argument(argument));
        }
        line
    }

    fn system_run(&self, env: &UserEnv, line: &str) -> SystemRun {
        SystemRun {
            program: env
                .var_any_case("ComSpec")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                // cmd.exe is part of Windows, so the system finds it.
                .unwrap_or_else(|| PathBuf::from("cmd.exe")),
            args: vec!["/s".into(), "/c".into()],
            as_written: format!("\"{line}\""),
        }
    }

    /// cmd's `AutoRun` in the machine's hive, then the user's, in the order
    /// cmd runs them; an empty value runs nothing.
    fn system_auto_run(&self) -> Option<Result<Vec<AutoRun>, String>> {
        let mut found = Vec::new();
        for (hive, name, drive) in [
            (Hive::LocalMachine, "HKEY_LOCAL_MACHINE", "HKLM"),
            (Hive::CurrentUser, "HKEY_CURRENT_USER", "HKCU"),
        ] {
            match registry::string_value(hive, AUTO_RUN_KEY, "AutoRun") {
                Ok(Some(command)) if !command.trim().is_empty() => found.push(AutoRun {
                    place: format!("{name}\\{AUTO_RUN_KEY}"),
                    removal: format!(
                        "Remove-ItemProperty -Path '{drive}:\\{AUTO_RUN_KEY}' -Name AutoRun"
                    ),
                }),
                Ok(_) => {}
                Err(why) => return Some(Err(why)),
            }
        }
        Some(Ok(found))
    }
}

/// What cmd reads as more than itself outside quotes: its operators, its
/// escape, `%` and `!` (which it expands inside quotes too) and the quote.
const CMD_SPECIAL: &[char] = &['&', '|', '<', '>', '(', ')', '^', '%', '!', '"'];

/// Words cmd and a program's own splitting both read as themselves.
fn cmd_plain(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./\\:+@".contains(c))
}

/// The program, in cmd's quotes so cmd finds it by its whole path. Inside
/// them only `%` and `!` are still read, and no escape works there, so
/// each is put outside them with cmd's escape: `"C:\a"^%"b\x.exe"`. A
/// `%` escaped so ends the name of anything cmd could expand with `^`, which
/// no variable is named. A program's first word is taken quotes and all,
/// with no backslash escapes, so nothing else changes. A path holds no
/// quote; a program that did is spelled as an argument is.
fn cmd_program(program: &str) -> String {
    if cmd_plain(program) {
        return program.to_owned();
    }
    if program.contains('"') {
        return cmd_argument(program);
    }
    let mut line = String::with_capacity(program.len() + 2);
    line.push('"');
    for c in program.chars() {
        if matches!(c, '%' | '!') {
            line.push('"');
            line.push('^');
            line.push(c);
            line.push('"');
        } else {
            line.push(c);
        }
    }
    line.push('"');
    line
}

/// An argument, quoted as a program splits its command line (backslashes
/// doubled before a quote, a quote escaped with one), then every character
/// cmd reads, the quotes included, escaped with `^`: cmd then sees no quote
/// at all, takes nothing as an operator and expands nothing, and hands the
/// program the quoted word.
fn cmd_argument(word: &str) -> String {
    if cmd_plain(word) {
        return word.to_owned();
    }
    let mut quoted = String::with_capacity(word.len() + 2);
    quoted.push('"');
    let mut backslashes = 0;
    for c in word.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                backslashes = 0;
            }
            _ => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
            }
        }
        if c != '\\' {
            quoted.push(c);
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    let mut escaped = String::with_capacity(quoted.len() * 2);
    for c in quoted.chars() {
        if CMD_SPECIAL.contains(&c) {
            escaped.push('^');
        }
        escaped.push(c);
    }
    escaped
}

/// Words PowerShell reads as themselves. `,` `@` `%` `$` and the rest of what
/// it reads as structure are quoted.
fn is_plain(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./\\:=+".contains(c))
}

/// One word in single quotes, in which only a quote is special, and PowerShell
/// reads the typographic ones as quotes too: each is doubled.
fn quote(word: &str) -> String {
    if is_plain(word) {
        return word.to_owned();
    }
    let mut quoted = String::with_capacity(word.len() + 2);
    quoted.push('\'');
    for c in word.chars() {
        quoted.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            quoted.push(c);
        }
    }
    quoted.push('\'');
    quoted
}
