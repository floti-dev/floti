//! Which floti is run on the host's computer: the one on the login's PATH, or
//! the one where the install scripts put it, for a login whose PATH does not
//! have that folder (a non-interactive ssh login on macOS and many a Linux
//! reads no startup file that adds `~/.local/bin`).
//!
//! What the desktop does for a host it adds (`packages/core/src/hostInstall.ts`
//! and `flotiPathProblem` in `hosts.ts`), with the same lines.

/// The line that names the computer's OS and CPU: `uname` in a POSIX shell,
/// and the `echo` in Windows' `cmd`, which has none.
pub const SYSTEM_LINE: &str = "uname -sm || echo %OS% %PROCESSOR_ARCHITECTURE%";

/// Prints the full path of the floti the install script put there, then that
/// floti's version line.
const POSIX_PROBE: &str = r#"echo "$HOME/.local/bin/floti" && "$HOME/.local/bin/floti" version"#;
const WINDOWS_PROBE: &str = r#"echo %LOCALAPPDATA%\Programs\Floti\bin\floti.exe&& "%LOCALAPPDATA%\Programs\Floti\bin\floti.exe" version"#;

/// The floti a connection runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Floti {
    /// The full path an earlier connection found.
    Kept(String),
    /// Whichever the login's PATH has.
    OnPath,
    /// The full path this connection found.
    Found(String),
}

/// What to try where a [`Floti`] was not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    OnPath,
    /// Look where the install scripts put it.
    Look,
}

impl Floti {
    /// The floti to run first, given the path an earlier connection handed
    /// back. An error says why that is no path to run.
    pub fn first(kept: Option<String>) -> Result<Self, String> {
        match kept {
            None => Ok(Self::OnPath),
            Some(path) if runnable(&path) => Ok(Self::Kept(path)),
            Some(path) => Err(format!("{path:?} is not a full path floti can be run by")),
        }
    }

    /// The line that runs it with `rest`, its path in double quotes when it
    /// holds a blank or a backslash.
    pub fn line(&self, rest: &str) -> String {
        match self.path() {
            None => format!("floti {rest}"),
            Some(path) if path.contains([' ', '\t', '\\']) => format!("\"{path}\" {rest}"),
            Some(path) => format!("{path} {rest}"),
        }
    }

    /// Its full path, for the next connection; `None` on the login's PATH.
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Kept(path) | Self::Found(path) => Some(path),
            Self::OnPath => None,
        }
    }

    /// What to try when it is not there; `None` when nothing is left to.
    pub fn when_missing(&self) -> Option<Next> {
        match self {
            Self::Kept(_) => Some(Next::OnPath),
            Self::OnPath => Some(Next::Look),
            Self::Found(_) => None,
        }
    }

    /// The floti a [`probe_line`] found: `None` unless its path comes first
    /// and its version line right after, so a login that prints anything of
    /// its own is not taken for floti's answer.
    pub fn from_probe(output: &str) -> Option<Self> {
        let mut lines = output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty());
        let (path, version) = (lines.next()?, lines.next()?);
        (is_version_line(version) && runnable(path)).then(|| Self::Found(path.to_owned()))
    }
}

/// The line that looks for floti where the install scripts put it, on the
/// computer that answered [`SYSTEM_LINE`] with `system`. `None` for an OS
/// there is no floti for.
pub fn probe_line(system: &str) -> Option<&'static str> {
    let kernel = system.split_whitespace().next()?;
    match kernel {
        "Linux" | "Darwin" => Some(POSIX_PROBE),
        _ if is_windows(kernel) => Some(WINDOWS_PROBE),
        _ => None,
    }
}

/// Whether `kernel`, the first word of an answer to [`SYSTEM_LINE`], is
/// Windows', with `cmd` or MSYS's shell for its logins.
pub(crate) fn is_windows(kernel: &str) -> bool {
    ["Windows_NT", "MINGW", "MSYS", "CYGWIN"]
        .iter()
        .any(|name| kernel.starts_with(name))
}

/// `floti <version> protocol <major>.<minor> <os> <cpu>`.
fn is_version_line(line: &str) -> bool {
    let words: Vec<&str> = line.split(' ').collect();
    matches!(words[..], ["floti", _, "protocol", protocol, _, _]
    if protocol.split_once('.').is_some_and(|(major, minor)| {
        major.parse::<u32>().is_ok() && minor.parse::<u32>().is_ok()
    }))
}

/// Whether `path` is absolute there and holds nothing a shell would read as
/// more than a word in double quotes.
fn runnable(path: &str) -> bool {
    let absolute = path.starts_with('/')
        || matches!(path.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic());
    absolute && !path.contains(|c: char| c.is_control() || matches!(c, '"' | '$' | '`' | '%'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: &str = r"C:\Users\me\AppData\Local\Programs\Floti\bin\floti.exe";

    #[test]
    fn a_kept_path_is_tried_first_then_the_plain_line_then_the_install_folder() {
        let kept = Floti::first(Some(WINDOWS.to_owned())).unwrap();
        assert_eq!(kept.when_missing(), Some(Next::OnPath));
        assert_eq!(Floti::first(None), Ok(Floti::OnPath));
        assert_eq!(Floti::OnPath.when_missing(), Some(Next::Look));
        assert_eq!(Floti::Found(WINDOWS.to_owned()).when_missing(), None);
        for path in ["floti", "bin/floti", "", "/a/$(x)/floti", "/a\"b", "/a\nb"] {
            assert!(Floti::first(Some(path.to_owned())).is_err(), "{path:?}");
        }
    }

    #[test]
    fn a_path_is_quoted_where_a_shell_would_split_or_unescape_it() {
        let line = |path: &str| Floti::Found(path.to_owned()).line("connect");
        assert_eq!(Floti::OnPath.line("connect"), "floti connect");
        assert_eq!(line("/home/me/floti"), "/home/me/floti connect");
        assert_eq!(line("/home/a b/floti"), "\"/home/a b/floti\" connect");
        assert_eq!(line(WINDOWS), format!("\"{WINDOWS}\" connect"));
    }

    #[test]
    fn each_os_is_probed_in_its_own_shell() {
        assert_eq!(probe_line("Linux x86_64\n"), Some(POSIX_PROBE));
        assert_eq!(probe_line("Darwin arm64\n"), Some(POSIX_PROBE));
        assert_eq!(probe_line("Windows_NT AMD64\r\n"), Some(WINDOWS_PROBE));
        assert_eq!(probe_line("MINGW64_NT-10.0 x86_64"), Some(WINDOWS_PROBE));
        assert_eq!(probe_line("FreeBSD amd64"), None);
        assert_eq!(probe_line("%OS% %PROCESSOR_ARCHITECTURE%"), None);
        assert_eq!(probe_line(""), None);
    }

    #[test]
    fn a_probe_is_believed_only_when_a_path_and_a_version_line_come_first() {
        let found = |path: &str| Some(Floti::Found(path.to_owned()));
        assert_eq!(
            Floti::from_probe("/Users/me/.local/bin/floti\nfloti 3.0.0 protocol 3.0 macos arm64\n"),
            found("/Users/me/.local/bin/floti")
        );
        // cmd's echo ends its line with a space and a CR.
        assert_eq!(
            Floti::from_probe(&format!(
                "{WINDOWS} \r\nfloti 3.0.0 protocol 3.0 windows x64\r\n"
            )),
            found(WINDOWS)
        );
        for output in [
            "/Users/me/.local/bin/floti\n",
            "Welcome!\n/Users/me/.local/bin/floti\nfloti 3.0.0 protocol 3.0 macos arm64\n",
            "/Users/me/.local/bin/floti\nfloti 3.0.0\n",
            "floti\nfloti 3.0.0 protocol 3.0 macos arm64\n",
        ] {
            assert_eq!(Floti::from_probe(output), None, "{output:?}");
        }
    }
}
