//! The folders models are looked for in: each program's own, as that program
//! finds it from the environment handed in, then the user's.

use std::path::PathBuf;

use crate::platform::folders::UserEnv;
use crate::platform::model_folders::{LlamaCache, Native as NativeCache};

use super::{Source, read_small};

/// One folder to look in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFolder {
    pub source: Source,
    pub path: PathBuf,
}

/// Every folder to look in: the usual ones, then `own`, each listed once. A
/// file found through two of them counts for the first.
pub fn folders(env: &UserEnv, own: &[PathBuf]) -> Vec<ModelFolder> {
    let mut found: Vec<ModelFolder> = Vec::new();
    let mut add = |source, path: PathBuf| {
        if path.is_absolute() && !found.iter().any(|folder| folder.path == path) {
            found.push(ModelFolder { source, path });
        }
    };
    if let Some(hub) = hugging_face(env) {
        add(Source::HuggingFace, hub);
    }
    for folder in lm_studio(env) {
        add(Source::LmStudio, folder);
    }
    if let Some(cache) = path_var(env, "LLAMA_CACHE").or_else(|| NativeCache.default_folder(env)) {
        add(Source::LlamaCpp, cache);
    }
    for folder in own {
        add(Source::Folder, folder.clone());
    }
    found
}

/// A variable that names a folder or a file, with a leading `~` read as the home
/// folder.
pub(super) fn path_var(env: &UserEnv, name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(env.var_any_case(name)?);
    match path.strip_prefix("~") {
        Ok(rest) => Some(env.home.as_ref()?.join(rest)),
        Err(_) => Some(path),
    }
}

/// The Hugging Face hub cache, by the variables its library reads, in its
/// order.
fn hugging_face(env: &UserEnv) -> Option<PathBuf> {
    path_var(env, "HF_HUB_CACHE")
        .or_else(|| path_var(env, "HUGGINGFACE_HUB_CACHE"))
        .or_else(|| Some(path_var(env, "HF_HOME")?.join("hub")))
        .or_else(|| Some(path_var(env, "XDG_CACHE_HOME")?.join("huggingface/hub")))
        .or_else(|| Some(env.home.as_ref()?.join(".cache/huggingface/hub")))
}

/// LM Studio's models folders: the one its settings name, the one of the
/// home its pointer file names, then the new and the old usual places.
fn lm_studio(env: &UserEnv) -> Vec<PathBuf> {
    let Some(home) = env.home.as_ref() else {
        return Vec::new();
    };
    let new = home.join(".lmstudio");
    let old = home.join(".cache/lm-studio");
    let pointed = read_small(&home.join(".lmstudio-home-pointer"))
        .map(|text| PathBuf::from(text.trim()))
        .filter(|path| path.is_absolute());
    // The home LM Studio itself would use.
    let used = pointed.clone().unwrap_or_else(|| {
        if old.is_dir() {
            old.clone()
        } else {
            new.clone()
        }
    });
    let moved = read_small(&used.join("settings.json"))
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|settings| Some(PathBuf::from(settings.get("downloadsFolder")?.as_str()?)));
    moved
        .into_iter()
        .chain(
            [pointed, Some(new), Some(old)]
                .into_iter()
                .flatten()
                .map(|home| home.join("models")),
        )
        .collect()
}
