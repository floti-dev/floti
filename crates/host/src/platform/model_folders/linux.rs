//! llama.cpp's cache on Linux: `$XDG_CACHE_HOME/llama.cpp`, else
//! `~/.cache/llama.cpp`.

use std::path::PathBuf;

use super::{LLAMA_FOLDER, LlamaCache};
use crate::platform::folders::UserEnv;

/// The Linux place.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl LlamaCache for Native {
    fn default_folder(&self, env: &UserEnv) -> Option<PathBuf> {
        env.absolute_var("XDG_CACHE_HOME")
            .or_else(|| Some(env.home.as_ref()?.join(".cache")))
            .map(|cache| cache.join(LLAMA_FOLDER))
    }
}
