//! How this OS spells paths: drive letters and `\` on Windows, one root and
//! `/` on macOS and Linux. The host writes a launch's rules in its own OS's
//! style, since the agent it launches runs on the same machine.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use crate::agent::rules::PathStyle;

/// One OS's way of spelling paths.
pub trait PathSpelling {
    /// The style paths on this OS are written in.
    fn style(&self) -> PathStyle;
}
