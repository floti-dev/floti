//! The one process this one answers to: the agent, where it is named and
//! running as this one starts, and otherwise the process that started this
//! one. `floti hook` gives up on its input once it has ended.
//!
//! A named agent is watched in its starter's place: an agent may run its
//! hooks through a shell, which goes on waiting for the hook after the agent
//! is gone, and a wrapper that leaves early says nothing while the agent
//! lives.

#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(unix)]
pub use unix::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

/// Blocks until the watched process has ended, and answers true; false, at
/// once or later, when the OS will not say.
pub type Wait = Box<dyn FnOnce() -> bool + Send>;

pub trait Starter {
    /// The wait for the end of `agent`, where it names a process that is
    /// running, and otherwise for the end of the process that started this
    /// one. On Windows a process younger than this one was given the id after
    /// its holder ended and is not the agent. The process is looked up before
    /// this returns, so its later end is not taken for a process that was
    /// given its id afterwards.
    fn watch(&self, agent: Option<u32>) -> Wait;
}
