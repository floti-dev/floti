//! The login shell's command on macOS and Linux: `$SHELL -l -i -c`, running
//! floti's `login-env` subcommand in place of the shell. It is plain text
//! arithmetic over the environment, so it is compiled and tested on every
//! OS.
//!
//! The line the shell runs quotes floti's path in single quotes, which sh,
//! bash, zsh and fish all read as written; a path holding a `'` or a `\`
//! cannot be quoted that way for all of them, and is refused.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::SUBCOMMAND;

/// The command that runs `$SHELL` from `inherited` as an interactive login
/// shell, with `inherited` as its environment, nothing on its standard input
/// or error, its output piped, and in the home folder where there is one,
/// running `floti login-env <marker>` in its place.
pub fn command(
    inherited: &[(OsString, OsString)],
    floti: &Path,
    marker: &str,
) -> Result<Command, String> {
    let shell = var(inherited, "SHELL")
        .filter(|shell| !shell.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "$SHELL is not set".to_owned())?;
    if !is_full_path(&shell) {
        return Err(format!("$SHELL is not a full path: {}", shell.display()));
    }
    let floti = floti
        .to_str()
        .filter(|floti| !floti.contains(['\'', '\\']))
        .ok_or_else(|| {
            format!(
                "floti's path cannot be quoted for the login shell: {}",
                floti.display()
            )
        })?;
    let mut command = Command::new(shell);
    command
        .args(["-l", "-i", "-c"])
        .arg(format!("exec '{floti}' {SUBCOMMAND} {marker}"))
        .env_clear()
        .envs(inherited.iter().cloned())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(home) = var(inherited, "HOME")
        .map(PathBuf::from)
        .filter(|home| is_full_path(home) && home.is_dir())
    {
        command.current_dir(home);
    }
    Ok(command)
}

/// Whether `path` starts at the root, as macOS and Linux read it.
fn is_full_path(path: &Path) -> bool {
    path.to_string_lossy().starts_with('/')
}

fn var(env: &[(OsString, OsString)], name: &str) -> Option<OsString> {
    env.iter()
        .rev()
        .find(|(existing, _)| existing == name)
        .map(|(_, value)| value.clone())
}
