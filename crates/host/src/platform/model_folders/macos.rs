//! llama.cpp's cache on macOS: `~/Library/Caches/llama.cpp`.

use std::path::PathBuf;

use super::{LLAMA_FOLDER, LlamaCache};
use crate::platform::folders::UserEnv;

/// The macOS place.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl LlamaCache for Native {
    fn default_folder(&self, env: &UserEnv) -> Option<PathBuf> {
        let home = env.home.as_ref()?;
        Some(home.join("Library").join("Caches").join(LLAMA_FOLDER))
    }
}
