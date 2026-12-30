//! llama.cpp's cache on Windows: `%LOCALAPPDATA%\llama.cpp`.

use std::path::PathBuf;

use super::{LLAMA_FOLDER, LlamaCache};
use crate::platform::folders::UserEnv;

/// The Windows place.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl LlamaCache for Native {
    fn default_folder(&self, env: &UserEnv) -> Option<PathBuf> {
        env.absolute_var("LOCALAPPDATA")
            .or_else(|| Some(env.home.as_ref()?.join("AppData").join("Local")))
            .map(|local| local.join(LLAMA_FOLDER))
    }
}
