//! The processes this one answers to: the one that started it and, where it
//! is named, the agent behind that one. `floti hook` gives up on its input
//! once one of them has ended.
//!
//! The agent is watched beside the starter because an agent may run its
//! hooks through a shell, which goes on waiting for the hook after the agent
//! is gone.

#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(unix)]
pub use unix::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

/// Blocks until a watched process has ended, and answers true; false, at
/// once or later, when the OS will not say.
pub type Wait = Box<dyn FnOnce() -> bool + Send>;

pub trait Starter {
    /// The wait for the first end of the process that started this one, or of
    /// `agent`. Both are looked up before this returns, so a later end of one
    /// is not taken for a process that was given its id afterwards.
    fn watch(&self, agent: Option<u32>) -> Wait;
}
