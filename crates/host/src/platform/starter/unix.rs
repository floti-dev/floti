//! macOS and Linux hand a process whose parent ends to another one, so the
//! parent has ended once `getppid` answers someone else. Neither tells a
//! process that is not the parent's of an end without a call of its own for
//! each OS, so both are asked at intervals.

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
        // SAFETY: getppid takes nothing and cannot fail.
        let parent = unsafe { libc::getppid() };
        Box::new(move || {
            loop {
                // SAFETY: as above.
                let orphaned = unsafe { libc::getppid() } != parent;
                let agent_ended = agent
                    .is_some_and(|pid| process_tree::Native.is_alive(pid) == Knowable::Known(false));
                if orphaned || agent_ended {
                    return true;
                }
                std::thread::sleep(POLL);
            }
        })
    }
}
