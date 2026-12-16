//! Windows: a new process's environment is built from what the OS keeps for
//! the user, the same for a terminal and for the host, so a session's needs
//! nothing added.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Command;

use super::LoginShell;

/// Windows' implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl LoginShell for Native {
    fn command(
        &self,
        _inherited: &[(OsString, OsString)],
        _floti: &Path,
        _marker: &str,
    ) -> Option<Result<Command, String>> {
        None
    }

    fn bytes(&self, name: &OsStr) -> Vec<u8> {
        name.to_string_lossy().into_owned().into_bytes()
    }

    fn os_string(&self, bytes: Vec<u8>) -> OsString {
        String::from_utf8_lossy(&bytes).into_owned().into()
    }

    fn reads_login_shell(&self) -> bool {
        false
    }
}
