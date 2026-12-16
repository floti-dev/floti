//! macOS and Linux: the login shell's environment, read through `$SHELL`
//! ([`posix::command`]).

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::process::Command;

use super::{LoginShell, posix};

/// The implementation macOS and Linux share.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl LoginShell for Native {
    fn command(
        &self,
        inherited: &[(OsString, OsString)],
        floti: &Path,
        marker: &str,
    ) -> Option<Result<Command, String>> {
        Some(posix::command(inherited, floti, marker))
    }

    fn bytes(&self, name: &OsStr) -> Vec<u8> {
        name.as_bytes().to_vec()
    }

    fn os_string(&self, bytes: Vec<u8>) -> OsString {
        OsString::from_vec(bytes)
    }

    fn reads_login_shell(&self) -> bool {
        true
    }
}
