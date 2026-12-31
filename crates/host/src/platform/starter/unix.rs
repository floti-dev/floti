//! macOS and Linux hand a process whose parent ends to another one, so the
//! parent has ended once `getppid` answers someone else. Neither tells a
//! process of another's end without a call of its own for each OS, so the one
//! watched is asked after at intervals.

use std::time::Duration;

use floti_protocol::Knowable;

use super::{Starter, Wait};
use crate::platform::process_table::{self, ProcessTable as _};
use crate::platform::process_tree::{self, ProcessTree as _};

/// How often the OS is asked.
const POLL: Duration = Duration::from_millis(200);

/// The macOS and Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Starter for Native {
    fn watch(&self, agent: Option<u32>) -> Wait {
        if let Some(pid) = agent.filter(|&pid| runs_no_younger_than_this(pid)) {
            return until(move || process_tree::Native.is_alive(pid) == Knowable::Known(false));
        }
        // SAFETY: getppid takes nothing and cannot fail.
        let parent = unsafe { libc::getppid() };
        // SAFETY: as above.
        until(move || unsafe { libc::getppid() } != parent)
    }
}

/// Whether process `pid` is running and did not start after this one, as far
/// as the OS says when each started.
fn runs_no_younger_than_this(pid: u32) -> bool {
    let started = |pid| process_table::Native.started_at_ms(pid);
    process_tree::Native.is_alive(pid) == Knowable::Known(true)
        && !matches!(
            (started(pid), started(std::process::id())),
            (Some(named), Some(own)) if named > own
        )
}

/// A wait that asks `ended` until it says so.
fn until(ended: impl Fn() -> bool + Send + 'static) -> Wait {
    Box::new(move || {
        while !ended() {
            std::thread::sleep(POLL);
        }
        true
    })
}
