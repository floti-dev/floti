//! The computer's name on Linux: its host name.

use super::{ComputerName, unix};

/// The Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl ComputerName for Native {
    fn read(&self) -> Option<String> {
        unix::host_name()
    }
}
