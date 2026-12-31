//! macOS and Linux hand a process whose parent ends to another one, so the
//! parent has ended once `getppid` answers someone else. Neither tells a
//! process of another's end without a call of its own for each OS, so the one
//! watched is asked after at intervals.

use std::time::Duration;

use floti_protocol::Knowable;

use super::{Starter, Wait};
use crate::platform::process_tree::{self, ProcessTree as _};

/// How often the OS is asked.
const POLL: Duration = Duration::from_millis(200);

/// The macOS and Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Starter for Native {
    fn watch(&self, agent: Option<u32>) -> Wait {
        // A start is not compared, as Windows does: Linux keeps it in 10 ms
        // ticks and reads it against two clocks, so an agent and the hook it
        // starts can come out in the wrong order. A stranger given the agent's
        // id only means the read is held to its limit.
        let running = |&pid: &u32| process_tree::Native.is_alive(pid) == Knowable::Known(true);
        if let Some(pid) = agent.filter(running) {
            return until(move || process_tree::Native.is_alive(pid) == Knowable::Known(false));
        }
        // SAFETY: getppid takes nothing and cannot fail.
        let parent = unsafe { libc::getppid() };
        // SAFETY: as above.
        until(move || unsafe { libc::getppid() } != parent)
    }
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
