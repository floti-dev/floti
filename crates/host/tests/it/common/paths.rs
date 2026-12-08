//! Paths as a process reports them.

use std::path::{Path, PathBuf};

/// `path` with links resolved, in the form a process reports its own folder
/// in (no `\\?\` on Windows): on macOS a temporary folder under `/var` is
/// `/private/var` to the process working in it.
pub fn resolved(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) => PathBuf::from(plain),
        None => canonical,
    }
}
