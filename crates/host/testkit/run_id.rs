//! A fake program's name for its run.

use std::time::{SystemTime, UNIX_EPOCH};

/// This run's alone: its pid, which a later run can have too, and the clock,
/// which it cannot share with one that had to end first.
pub fn run_id() -> String {
    let clock = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    format!("{}-{clock}", std::process::id())
}
