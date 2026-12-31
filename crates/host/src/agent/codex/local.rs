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

/// What a launch says of the provider, all of it with `-c`, which wins over
/// every config file.
pub const GIVEN: [&str; 6] = [
    "name",
    "base_url",
    "env_key",
    "wire_api",
    "requires_openai_auth",
    "supports_websockets",
];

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
        // Without one Codex takes the model its config names.
        Some(model.map_or(RecordedModel::Own, RecordedModel::OwnNamed))
    }
}

/// Why a launch on a local model cannot be, a sentence: a config file in
/// `config_dir` gives [`PROVIDER`] something of its own that no `-c` takes back,
/// such as a table of headers, which Codex adds to what Floti gives. So nothing
/// a user wrote under that name signs a local session in or sends it elsewhere.
/// A file that cannot be read is Codex's to complain of.
pub fn taken_by_user(config_dir: &Path) -> Option<String> {
    let files = ["config.toml".to_owned(), format!("{PROFILE}.config.toml")];
    files.into_iter().find_map(|file| {
        let text = std::fs::read_to_string(config_dir.join(&file)).ok()?;
        let config: toml::Table = text.parse().ok()?;
        let theirs = config.get("model_providers")?.get(PROVIDER)?.as_table()?;
        let key = theirs.keys().find(|key| !GIVEN.contains(&key.as_str()))?;
        Some(format!(
            "Your Codex {file} sets {key} for a provider called {PROVIDER}, which is Floti's name for local models. Rename yours to start on one."
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::local::Thinking;

    #[test]
    fn what_a_user_gave_the_providers_name_is_told_where_it_cannot_be_overridden() {
        let dirs = crate::testkit::TestDirs::new();
        let home = dirs.folder("codex home");
        let says = |file: &str, text: &str| {
            std::fs::write(home.join(file), text).unwrap();
            taken_by_user(&home)
        };
        assert_eq!(taken_by_user(&home), None);
        let ours = "[model_providers.floti_local]\nbase_url = 'http://x'\nrequires_openai_auth = true\n[model_providers.mine]\nhttp_headers = { A = 'b' }\n";
        assert_eq!(says("config.toml", ours), None);
        assert_eq!(says("config.toml", "not toml ["), None);
        for theirs in [
            "http_headers = { Authorization = 'a secret' }",
            "experimental_bearer_token = 'a secret'",
            "auth = { command = 'a secret' }",
        ] {
            let why = says(
                "config.toml",
                &format!("[model_providers.floti_local]\n{theirs}"),
            );
            let why = why.expect(theirs);
            assert!(why.contains(theirs.split(' ').next().unwrap()), "{why}");
            assert!(!why.contains("a secret"), "{why}");
        }
        says("config.toml", "");
        let text = "model_providers.floti_local.query_params = { a = 'b' }";
        assert!(says("floti-local.config.toml", text).is_some());
    }

    #[test]
    fn the_catalog_has_each_model_as_it_is() {
        let model = |id: &str, thinking: Thinking| LocalModelGiven {
            id: id.into(),
            name: format!("Model {id}"),
            context: 20_000,
            pictures: id == "one",
            thinking,
            responses: true,
        };
        let switch = Thinking {
            switch: true,
            levels: false,
            by_effort: false,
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
