//! What the user set for single models, kept in a file of the data folder by
//! each model's id. One whose model is gone for a while is kept.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::Path;

use floti_protocol::channels::local_models::LocalModelOptions;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::agent::launch_folder::write_whole;
use crate::workspace::settings::LOCAL_MODEL_MEMORY_RANGE;

pub type ById = BTreeMap<String, LocalModelOptions>;

/// Tokens: less is no use to an agent, and more no model has.
const CONTEXT: RangeInclusive<u32> = 1024..=16 * 1024 * 1024;
/// A week.
const KEEP_LOADED_MAX: u32 = 7 * 24 * 60;
const EXTRA_MAX: usize = 100;
const EXTRA_WORD_MAX: usize = 1000;
const GB: u64 = 1 << 30;

/// What is wrong with `options`, as a sentence.
pub fn problem(options: &LocalModelOptions) -> Option<String> {
    let bytes = |limit: Option<u64>| limit.is_some_and(|b| !LOCAL_MODEL_MEMORY_RANGE.contains(&b));
    if options.context_size.is_some_and(|n| !CONTEXT.contains(&n)) {
        return Some(format!(
            "The context has to be {} to {} tokens.",
            CONTEXT.start(),
            CONTEXT.end()
        ));
    }
    if bytes(options.card_limit) || bytes(options.memory_limit) {
        return Some(format!(
            "A memory limit has to be {} GB or more.",
            LOCAL_MODEL_MEMORY_RANGE.start() / GB
        ));
    }
    if options
        .keep_loaded_minutes
        .is_some_and(|n| n > KEEP_LOADED_MAX)
    {
        return Some(format!(
            "A model can stay loaded for at most {KEEP_LOADED_MAX} minutes."
        ));
    }
    let extra = options.extra.as_deref().unwrap_or_default();
    if extra.len() > EXTRA_MAX || extra.iter().any(|word| word.len() > EXTRA_WORD_MAX) {
        return Some("There are too many further options, or one is too long.".to_owned());
    }
    // They go into a file with a line for each.
    if extra.iter().any(|word| word.chars().any(char::is_control)) {
        return Some("A further option has a line break or another control character.".to_owned());
    }
    super::server::preset::extra(extra).err()
}

/// What each model's context held when it was last loaded, by its id.
pub type Contexts = BTreeMap<String, Held>;

/// How many tokens a context held, which counts while the model has the options
/// it was loaded with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub tokens: u64,
    /// The [`super::server::preset::mark`] of those options.
    pub options: u64,
}

/// The options kept in `file`: an entry that does not fit takes no other with
/// it.
pub fn read(file: &Path) -> ById {
    let mut options: ById = read_entries(file);
    options.retain(|_, options| problem(options).is_none());
    options
}

/// The entries of `file` by each model's id. A file that cannot be read says
/// nothing.
pub fn read_entries<T: DeserializeOwned>(file: &Path) -> BTreeMap<String, T> {
    let entries: BTreeMap<String, serde_json::Value> = std::fs::read(file)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    entries
        .into_iter()
        .filter_map(|(id, value)| Some((id, serde_json::from_value(value).ok()?)))
        .collect()
}

/// Keeps `entries` in `file`, whole or not at all.
pub fn write<T: Serialize>(file: &Path, entries: &BTreeMap<String, T>) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    write_whole(file, &serde_json::to_vec_pretty(entries)?)
}
