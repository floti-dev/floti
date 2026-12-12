//! How long a command line an OS starts a program with, and whether one
//! fits.
//!
//! An agent given a session's instructions, rules and tools as arguments
//! (Codex) can be composed past what the OS will start. The launch is
//! measured as the OS is handed it, after every argument is on it (the hook's
//! too), so a launch that would not start is refused with a sentence before
//! anything runs, rather than failing in the session's terminal.
//!
//! - Windows hands a program one command line, the program and its arguments
//!   quoted as the C runtime splits them (the session keeper's pty quotes them
//!   so), of at most 32,767 UTF-16 units with its terminating NUL. A
//!   launcher script started there (npm's Codex runs Node on `codex.js`,
//!   which starts its native `codex.exe` with the same arguments) meets the
//!   limit again with its own program's path in front, so [`WINDOWS_ROOM`]
//!   is kept for that path. Measured on Codex 0.177.3 with `pnpm codex-check
//!   --only=command-line`: an instruction arrived whole up to a 32,707-unit
//!   command line; a little past it `codex.js` failed to start `codex.exe`,
//!   and further the first start failed. A batch file runs through
//!   `cmd.exe`, which reads at most 8,191 characters of the line it runs.
//! - macOS and Linux hand a program its arguments and its environment, each
//!   string with its NUL and a pointer to it, together at most what
//!   `sysconf(_SC_ARG_MAX)` answers; Linux also takes no one string longer
//!   than 32 pages (`MAX_ARG_STRLEN`, 131,072 bytes with 4 KiB pages). Those
//!   are the kernel's, read where the host runs; they were not measured.
//!
//! Pure arithmetic, compiled on every OS so each OS's rules are tested on
//! every OS; each launcher hands over its own ([`super::ProgramLauncher::command_line_rules`]).

use std::ffi::{OsStr, OsString};

use super::batch;

/// The most UTF-16 units a Windows command line may hold, with its NUL.
pub const WINDOWS_LINE: usize = 32_767;

/// The units of a Windows command line kept for a launcher script's own
/// start of its program with the same arguments: a path of up to `MAX_PATH`.
pub const WINDOWS_ROOM: usize = 260;

/// The most characters `cmd.exe` reads of the line it runs.
pub const CMD_LINE: usize = 8_191;

/// How one OS limits the command line a program starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandLineRules {
    /// One command line of at most `line` UTF-16 units with its NUL, less
    /// `room`; through `cmd.exe`, a line of at most `cmd_line`.
    Windows {
        line: usize,
        room: usize,
        cmd_line: usize,
    },
    /// Arguments and environment together at most `total` bytes, each string
    /// with its NUL and a pointer of `pointer` bytes; and, where the OS has
    /// one, no one string past `per_string` bytes with its NUL.
    Unix {
        total: usize,
        per_string: Option<usize>,
        pointer: usize,
    },
}

/// A command line past what the OS starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overrun {
    /// How long it would be, in `unit`.
    pub length: usize,
    /// The most it may be, in `unit`.
    pub limit: usize,
    /// `"characters"` (UTF-16 units) on Windows, `"bytes"` elsewhere.
    pub unit: &'static str,
    /// What the limit is of, completing "past the {limit} {unit} …": such
    /// as "a Windows command line may hold".
    pub of: &'static str,
}

impl CommandLineRules {
    /// Windows' rules.
    pub const WINDOWS: Self = Self::Windows {
        line: WINDOWS_LINE,
        room: WINDOWS_ROOM,
        cmd_line: CMD_LINE,
    };

    /// What is too long when `program` is started with `args` and an
    /// environment of `env` (every variable it gets, inherited ones too):
    /// `None` when it fits.
    pub fn overrun<'a>(
        &self,
        program: &OsStr,
        args: &[OsString],
        env: impl IntoIterator<Item = (&'a OsStr, &'a OsStr)>,
    ) -> Option<Overrun> {
        match *self {
            Self::Windows {
                line,
                room,
                cmd_line,
            } => {
                let env: Vec<_> = env.into_iter().collect();
                // A batch file's line, which `cmd.exe` expands and reads.
                if let Some((_, batch_line)) = env
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(batch::LINE_VAR))
                {
                    let length = batch_line.to_string_lossy().encode_utf16().count();
                    if length > cmd_line {
                        return Some(Overrun {
                            length,
                            limit: cmd_line,
                            unit: "characters",
                            of: "cmd.exe reads of the line it runs a batch file with",
                        });
                    }
                }
                let length = windows_length(program, args);
                let limit = line - 1 - room;
                (length > limit).then_some(Overrun {
                    length,
                    limit,
                    unit: "characters",
                    of: "a Windows command line may hold, with room for a launcher script to start its program",
                })
            }
            Self::Unix {
                total,
                per_string,
                pointer,
            } => {
                let strings = std::iter::once(program.len())
                    .chain(args.iter().map(|arg| arg.len()))
                    .map(|len| len + 1)
                    .collect::<Vec<_>>();
                if let Some(per_string) = per_string
                    && let Some(longest) = strings.iter().copied().max()
                    && longest > per_string
                {
                    return Some(Overrun {
                        length: longest,
                        limit: per_string,
                        unit: "bytes",
                        of: "this system takes in one argument",
                    });
                }
                let env_bytes: usize = env
                    .into_iter()
                    .map(|(name, value)| name.len() + 1 + value.len() + 1 + pointer)
                    .sum();
                let length = strings.iter().map(|len| len + pointer).sum::<usize>() + env_bytes;
                (length > total).then_some(Overrun {
                    length,
                    limit: total,
                    unit: "bytes",
                    of: "this system takes in a program's arguments and environment together",
                })
            }
        }
    }
}

/// The UTF-16 units of the Windows command line that starts `program` with
/// `args`, without its NUL: each part quoted as the C runtime splits it,
/// as the session keeper's pty quotes them, and joined by spaces.
pub fn windows_length(program: &OsStr, args: &[OsString]) -> usize {
    let parts = std::iter::once(program).chain(args.iter().map(OsString::as_os_str));
    let mut length = 0;
    for (at, part) in parts.enumerate() {
        length += usize::from(at > 0) + quoted_length(&part.to_string_lossy());
    }
    length
}

/// The UTF-16 units of `arg` quoted as the C runtime reads it back: as it is
/// when it is not empty and holds no space, tab, newline, vertical tab or
/// quote; otherwise in quotes, each quote with a backslash before it and
/// the backslashes before a quote or the closing quote doubled.
fn quoted_length(arg: &str) -> usize {
    let units = arg.encode_utf16().count();
    if !arg.is_empty()
        && !arg
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'))
    {
        return units;
    }
    let mut extra = 2;
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                extra += backslashes + 1;
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
    }
    units + extra + backslashes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env() -> std::iter::Empty<(&'static OsStr, &'static OsStr)> {
        std::iter::empty()
    }

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    /// The quoting the keeper's pty does, written out: what the length
    /// counts is the line it builds.
    fn quoted(arg: &str) -> String {
        if !arg.is_empty()
            && !arg
                .chars()
                .any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'))
        {
            return arg.to_owned();
        }
        let mut out = String::from('"');
        let chars: Vec<char> = arg.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let mut backslashes = 0;
            while i < chars.len() && chars[i] == '\\' {
                backslashes += 1;
                i += 1;
            }
            if i == chars.len() {
                out.push_str(&"\\".repeat(backslashes * 2));
                break;
            } else if chars[i] == '"' {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
            } else {
                out.push_str(&"\\".repeat(backslashes));
            }
            out.push(chars[i]);
            i += 1;
        }
        out.push('"');
        out
    }

    #[test]
    fn a_windows_line_counts_utf16_units_of_each_part_quoted_as_the_keeper_quotes_it() {
        let args = [
            "plain",
            "",
            "two words",
            r#"say "hi""#,
            r"C:\Program Files\x\",
            r#"back\\"quote"#,
            "ünïcödé 🚀",
            "developer_instructions=\"a \\\"quoted\\\" line\"",
        ];
        let program = r"C:\Program Files\nodejs\node.exe";
        let expected: usize = std::iter::once(program)
            .chain(args)
            .map(|part| quoted(part).encode_utf16().count())
            .sum::<usize>()
            + args.len();
        assert_eq!(windows_length(OsStr::new(program), &os(&args)), expected);
        // The rocket is two UTF-16 units.
        assert_eq!(quoted_length("🚀"), 2);
    }

    #[test]
    fn windows_takes_a_line_up_to_its_limit_less_the_room_and_refuses_one_past_it() {
        let rules = CommandLineRules::WINDOWS;
        let limit = WINDOWS_LINE - 1 - WINDOWS_ROOM;
        let program = OsStr::new("codex.exe");
        let at = |n: usize| os(&[&"x".repeat(n - "codex.exe".len() - 1)]);
        assert_eq!(rules.overrun(program, &at(limit), no_env()), None);
        let past = rules
            .overrun(program, &at(limit + 1), no_env())
            .expect("past it");
        assert_eq!((past.length, past.limit), (limit + 1, limit));
        assert_eq!(past.unit, "characters");
    }

    #[test]
    fn a_batch_files_line_is_held_to_what_cmd_reads() {
        let rules = CommandLineRules::WINDOWS;
        let line = OsString::from("x".repeat(CMD_LINE + 1));
        let var = OsString::from(batch::LINE_VAR);
        let past = rules
            .overrun(
                OsStr::new("cmd.exe"),
                &batch::cmd_args(),
                [(var.as_os_str(), line.as_os_str())],
            )
            .expect("past what cmd.exe reads");
        assert_eq!((past.length, past.limit), (CMD_LINE + 1, CMD_LINE));
        let fits = OsString::from("x".repeat(CMD_LINE));
        assert_eq!(
            rules.overrun(
                OsStr::new("cmd.exe"),
                &batch::cmd_args(),
                [(var.as_os_str(), fits.as_os_str())]
            ),
            None
        );
    }

    #[test]
    fn unix_holds_one_string_to_its_own_limit_and_everything_to_the_total() {
        let rules = CommandLineRules::Unix {
            total: 1_000,
            per_string: Some(100),
            pointer: 8,
        };
        let program = OsStr::new("codex");
        // 6 + 8 for the program, 100 + 8 for the argument: 122.
        let at_string_limit = os(&[&"x".repeat(99)]);
        assert_eq!(rules.overrun(program, &at_string_limit, no_env()), None);
        let past_string = rules
            .overrun(program, &os(&[&"x".repeat(100)]), no_env())
            .expect("one string too long");
        assert_eq!((past_string.length, past_string.limit), (101, 100));

        // The environment counts towards the total: 122 + 10 * (1 + 1 + 75 + 1 + 8) = 982.
        let (name, value) = (OsString::from("V"), OsString::from("v".repeat(75)));
        let env = || std::iter::repeat_n((name.as_os_str(), value.as_os_str()), 10);
        assert_eq!(rules.overrun(program, &at_string_limit, env()), None);
        let more = os(&[&"x".repeat(99), "y".repeat(20).as_str()]);
        let past_total = rules
            .overrun(program, &more, env())
            .expect("past the total");
        assert_eq!((past_total.length, past_total.limit), (982 + 29, 1_000));

        let mac = CommandLineRules::Unix {
            total: 1_000_000,
            per_string: None,
            pointer: 8,
        };
        assert_eq!(
            mac.overrun(program, &os(&[&"x".repeat(500_000)]), no_env()),
            None
        );
    }
}
