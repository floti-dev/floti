//! Where llama.cpp keeps the files it downloads on its own, which is the one
//! folder of models that differs by OS: Hugging Face and LM Studio keep
//! theirs under the home folder on all three.
//!
//! Plain path arithmetic over a [`UserEnv`], so all three are compiled and
//! tested on every OS; the build picks one as [`Native`].

pub mod linux;
pub mod macos;
pub mod windows;

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::path::PathBuf;

use super::folders::UserEnv;

/// The OS's place for llama.cpp's own cache.
pub trait LlamaCache {
    /// The folder, where `LLAMA_CACHE` names no other. `None` without a home
    /// folder to place it in.
    fn default_folder(&self, env: &UserEnv) -> Option<PathBuf>;
}

/// The folder llama.cpp's cache is in, inside the OS's cache folder.
pub const LLAMA_FOLDER: &str = "llama.cpp";
