//! Downloads on macOS.

use std::io;
use std::path::Path;

use super::{Downloads, unix};

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Downloads for Native {
    fn free(&self, folder: &Path) -> Option<u64> {
        unix::free(folder)
    }

    fn let_run(&self, path: &Path) -> io::Result<()> {
        unix::let_run(path)
    }
}
