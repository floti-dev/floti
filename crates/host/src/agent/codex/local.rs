//! Codex on the models of this computer: a provider of one launch, given with
//! `-c`, and a catalog file in its launch folder, so that Codex's own model
//! list holds these alone.
//!
//! **The provider's id never changes** ([`PROVIDER`]): Codex records it with a
//! conversation and reopens that with no other. So a conversation is of the
//! account or of this computer for good.
//!
//! **The profile** ([`PROFILE`]) is where Codex keeps what the user picks in
//! such a session, in a file of its own beside their `config.toml`, which stays
//! as it is.

use std::path::Path;

use serde_json::{Value, json};

use super::history;
use crate::Result;
use crate::agent::LaunchFolder;
use crate::agent::local::{LocalModelGiven, RecordedModel};

/// The provider's id in Codex's records.
pub const PROVIDER: &str = "floti_local";

pub const PROFILE: &str = "floti-local";

/// The catalog's name in the launch folder.
const CATALOG_FILE: &str = "local-models.json";

/// Codex's word for no thinking.
pub const OFF: &str = "none";

/// How much of a command's output Codex gives the model, in bytes.
const OUTPUT_GIVEN: u32 = 10_000;

/// What a model is told it is, in place of what Codex tells the ones it knows.
/// It is short, as a local model reads every word of it at a cost.
const BASE_INSTRUCTIONS: &str = "\
You are Codex, a coding agent working in a terminal on the user's computer. \
Work until the task is done, then say briefly what you did.
- Look before you change: read the files the task is about.
- Run commands with your shell tool, and change files with it too.
- Keep to what was asked and to the project's own style.
- When a command fails, read why before you try again.
- Say what you know, and say so when you could not check something.
";

/// Writes the catalog of `models` into `folder`, and answers its path.
pub fn write_catalog(
    folder: &LaunchFolder,
    models: &[LocalModelGiven],
) -> Result<std::path::PathBuf> {
    folder.write(CATALOG_FILE, catalog(models).to_string())
}

fn catalog(models: &[LocalModelGiven]) -> Value {
    let entries: Vec<Value> = models.iter().enumerate().map(entry).collect();
    json!({ "models": entries })
}

/// Codex refuses the file when it lacks a field without a default, which are
/// all but the last four.
fn entry((at, model): (usize, &LocalModelGiven)) -> Value {
    let efforts = model.thinking.efforts(OFF);
    let levels: Vec<Value> = efforts
        .iter()
        .map(|effort| json!({ "effort": effort, "description": described(effort) }))
        .collect();
    let modalities: &[&str] = if model.pictures {
        &["text", "image"]
    } else {
        &["text"]
    };
    json!({
        "slug": model.id,
        "display_name": model.name,
        "base_instructions": BASE_INSTRUCTIONS,
        "supported_reasoning_levels": levels,
        "shell_type": "shell_command",
        "visibility": "list",
        "supported_in_api": true,
        "priority": at,
        "support_verbosity": false,
        "truncation_policy": { "mode": "bytes", "limit": OUTPUT_GIVEN },
        "experimental_supported_tools": [],
        "context_window": model.context,
        "default_reasoning_level": efforts.contains(&"medium").then_some("medium"),
        "input_modalities": modalities,
        "supports_search_tool": false,
    })
}

fn described(effort: &str) -> &'static str {
    match effort {
        OFF => "Answers at once",
        "low" => "Thinks a little",
        "high" => "Thinks the most",
        _ => "Thinks first",
    }
}

/// The model conversation `id` was on last, by its rollout.
pub fn recorded_model(sessions_dir: &Path, id: &str) -> Option<RecordedModel> {
    let (provider, model) = history::provider_and_model(sessions_dir, id)?;
    if provider == PROVIDER {
        model.map(RecordedModel::Local)
    } else {
        Some(RecordedModel::Own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::local::Thinking;

    #[test]
    fn the_catalog_has_each_model_as_it_is() {
        let model = |id: &str, thinking: Thinking| LocalModelGiven {
            id: id.into(),
            name: format!("Model {id}"),
            context: 20_000,
            pictures: id == "one",
            thinking,
        };
        let switch = Thinking {
            switch: true,
            levels: false,
        };
        let told = catalog(&[model("one", switch), model("two", Thinking::default())]);
        let one = &told["models"][0];
        assert_eq!(one["slug"], "one");
        assert_eq!(one["display_name"], "Model one");
        assert_eq!(one["context_window"], 20_000);
        assert_eq!(one["input_modalities"], json!(["text", "image"]));
        assert_eq!(one["supported_reasoning_levels"][0]["effort"], "none");
        assert_eq!(one["supported_reasoning_levels"][1]["effort"], "medium");
        assert_eq!(one["default_reasoning_level"], "medium");
        let two = &told["models"][1];
        assert_eq!(two["supported_reasoning_levels"], json!([]));
        assert_eq!(two["default_reasoning_level"], Value::Null);
        assert_eq!(two["input_modalities"], json!(["text"]));
    }
}
