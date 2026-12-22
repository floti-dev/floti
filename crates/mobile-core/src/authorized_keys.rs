//! What is run on a computer to let the phone's key in: a script that adds
//! the key's line to the file the SSH server there reads, keeps what the file
//! holds, and reads the line back.
//!
//! It runs in the login's shell, whichever that is, so the line is one every
//! shell reads alike: on Linux and macOS `sh`, which is given the script as its
//! input, and on Windows PowerShell with the script encoded.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use russh::keys::PublicKey;

/// What the script says once the file holds the key.
pub const DONE: &str = "floti: the key is there";

/// Windows' Administrators group, by the id it has in every language. The
/// keys of its members are in a file of their own.
pub const ADMINISTRATORS: &str = "S-1-5-32-544";

/// The phone's line in `authorized_keys`. It holds nothing either shell reads
/// as more than text in single quotes.
pub struct KeyLine {
    line: String,
    /// The key in the line, without its kind and its comment.
    key: String,
}

impl KeyLine {
    /// `key` called `comment`. An error says why it makes no line.
    pub fn new(mut key: PublicKey, comment: &str) -> Result<Self, String> {
        let plain = |c: char| c.is_ascii_alphanumeric() || " ._@-".contains(c);
        if !comment.chars().all(plain) {
            return Err(format!("{comment:?} cannot name a key"));
        }
        key.set_comment(comment);
        let line = key.to_openssh().map_err(|err| err.to_string())?;
        let key = line
            .split(' ')
            .nth(1)
            .ok_or("the key has no text")?
            .to_owned();
        Ok(Self { line, key })
    }

    pub fn as_str(&self) -> &str {
        &self.line
    }
}

/// A command for the login's shell, and what it is given to read.
#[derive(Debug, PartialEq, Eq)]
pub struct Script {
    pub line: String,
    pub input: String,
}

/// What adds `key` on the computer that answered
/// [`SYSTEM_LINE`](crate::floti::SYSTEM_LINE) with `system`: `None` when its
/// shell could not run that line. PowerShell cannot, or answers with the names
/// of `cmd`'s variables.
pub fn script(system: Option<&str>, key: &KeyLine) -> Script {
    let kernel = system.and_then(|system| system.split_whitespace().next());
    match kernel {
        Some(kernel) if !crate::floti::is_windows(kernel) && !kernel.starts_with('%') => posix(key),
        _ => windows(key, ADMINISTRATORS),
    }
}

/// For Linux and macOS. The modes are the ones sshd insists on. A line that is
/// commented out does not count as the key being there.
fn posix(KeyLine { line, key }: &KeyLine) -> Script {
    let input = format!(
        r#"umask 077
d=$HOME/.ssh
f=$d/authorized_keys
there() {{ grep -q '^[^#]*{key}' "$f"; }}
mkdir -p "$d" && touch "$f" && chmod 700 "$d" && chmod 600 "$f" || exit 1
if ! there; then
  n=
  [ -z "$(tail -c 1 "$f")" ] || n='\n'
  printf "$n%s\n" '{line}' >> "$f" || exit 1
  there || {{ echo 'the key was not in the file once it was written' >&2; exit 1; }}
fi
if command -v restorecon >/dev/null 2>&1; then restorecon -F "$d" "$f" >/dev/null 2>&1; fi
echo '{DONE}'
"#
    );
    Script {
        line: "sh".to_owned(),
        input,
    }
}

/// For Windows, where a member of the group `admins` has the key in the file
/// for administrators. The script sets the file's whole access list, as the
/// SSH server there insists: only Administrators and SYSTEM may open it, and
/// a user's own file that user too, whatever the file was made with. A
/// user's file whose list is not theirs to set keeps the one it has.
///
/// Its programs are named by their full paths, for a login's PATH may have
/// others by those names. The file is read back before its access is set: an
/// account that is not elevated cannot open it after.
pub fn windows(KeyLine { line, key }: &KeyLine, admins: &str) -> Script {
    let script = format!(
        r#"$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'
try{{[Console]::OutputEncoding=[Text.Encoding]::UTF8}}catch{{}}
try{{
$there='(?m)^[^#\r\n]*'+[regex]::Escape('{key}')
$s="$env:SystemRoot\System32"
$admin=[bool]((& "$s\whoami.exe" /groups) -match '{admins}\b')
$who=if($admin){{''}}else{{'(A;;FA;;;'+[Security.Principal.WindowsIdentity]::GetCurrent().User.Value+')'}}
$f=if($admin){{"$env:ProgramData\ssh\administrators_authorized_keys"}}else{{"$env:USERPROFILE\.ssh\authorized_keys"}}
$null=[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($f))
$t=if([IO.File]::Exists($f)){{[IO.File]::ReadAllText($f)}}else{{''}}
if($t -cnotmatch $there){{
$n=if($t -and !$t.EndsWith("`n")){{"`r`n"}}else{{''}}
[IO.File]::AppendAllText($f,$n+'{line}'+"`r`n",[Text.Encoding]::ASCII)
if([IO.File]::ReadAllText($f) -cnotmatch $there){{throw 'the key was not in the file once it was written'}}
}}
try{{
$acl=New-Object Security.AccessControl.FileSecurity
$acl.SetSecurityDescriptorSddlForm('D:P(A;;FA;;;BA)(A;;FA;;;SY)'+$who,'Access')
[IO.File]::SetAccessControl($f,$acl)
}}catch{{if($admin){{throw}}}}
[Console]::Out.WriteLine('{DONE}')
}}catch{{[Console]::Error.WriteLine($_.Exception.GetBaseException().Message);exit 1}}
"#
    );
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    Script {
        line: format!(
            "powershell.exe -NoProfile -NonInteractive -InputFormat None -OutputFormat Text -EncodedCommand {}",
            STANDARD.encode(utf16)
        ),
        input: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> PublicKey {
        "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBGsX0fLhLEJH+Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT+NC4v4af5uO5+tKfA+eFivOM1drMV7Oy7ZAaDe/UfU="
            .parse()
            .unwrap()
    }

    #[test]
    fn each_computer_is_given_the_script_its_shell_runs() {
        let key = KeyLine::new(key(), "a phone").unwrap();
        let line = |system| script(system, &key).line;
        assert_eq!(line(Some("Linux x86_64\n")), "sh");
        assert_eq!(line(Some("Darwin arm64\n")), "sh");
        for windows in [
            Some("Windows_NT AMD64\r\n"),
            Some("MINGW64_NT-10.0 x86_64"),
            // PowerShell 7 and Windows' own.
            Some("%OS% %PROCESSOR_ARCHITECTURE%"),
            None,
        ] {
            assert!(line(windows).starts_with("powershell.exe "), "{windows:?}");
        }
        // `cmd` takes no longer line.
        assert!(line(None).len() < 8_000, "{}", line(None).len());
    }

    #[test]
    fn a_name_that_a_shell_would_read_makes_no_line() {
        for comment in ["it's", "a\nb", "a`b", "$(x)"] {
            assert!(KeyLine::new(key(), comment).is_err(), "{comment:?}");
        }
    }
}
