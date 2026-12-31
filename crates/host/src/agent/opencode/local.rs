//! OpenCode on the models of this computer: a provider of one launch, given in
//! a config file of its launch folder ([`FILE`]), so that OpenCode's own model
//! list holds them beside the user's and a session moves between the two inside
//! it.
//!
//! OpenCode records the provider with a conversation, so its id never changes
//! ([`PROVIDER`]). The token of the address is named by its variable, and never
//! written.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::config::plain_json;
use super::record::Reader;
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::RecordReader as _;
use crate::agent::local::{
    LOCAL_KEY_ENV, LocalModelGiven, RECORDED_PREFIX, RecordedModel, Thinking,
};

/// The provider's id in OpenCode's records, and in what a chat says of a model.
pub const PROVIDER: &str = "floti-local";

/// The config file with the provider, in the launch folder.
pub const FILE: &str = "local-models.json";

/// What speaks to the address: OpenAI's chat completions.
const PACKAGE: &str = "aisdk:@ai-sdk/openai-compatible";

/// OpenCode's word for no thinking.
const OFF: &str = "none";

/// The most one answer may take of a context.
const MOST_ANSWERED: u64 = 16 * 1024;

/// The files a folder's config is in.
const CONFIG_FILES: [&str; 3] = ["opencode.json", "opencode.jsonc", "config.json"];

/// What of `model`'s thinking OpenCode sets.
pub fn thinking_of(model: &LocalModelGiven) -> Thinking {
    model.thinking.one_of_two()
}

/// The level of `model` nearest to `asked`, by OpenCode's name for it.
pub fn effort_of(model: &LocalModelGiven, asked: &str) -> Option<String> {
    let asked = floti_protocol::channels::sessions::EffortLevel::new(asked);
    let level = thinking_of(model).nearest(&asked, OFF)?;
    Some(level.as_str().to_owned())
}

/// What OpenCode fills in wherever it stands in a config, up to the next `}`:
/// a variable, and the text of a file.
const FILLED_IN: [&str; 2] = ["{env:", "{file:"];

fn filled_in(text: &str) -> Option<usize> {
    FILLED_IN
        .iter()
        .filter_map(|begins| text.rfind(begins))
        .max()
}

/// Whether a config can hold `id` as it is. A model of another is not in it.
pub fn can_hold(id: &str) -> bool {
    filled_in(id).is_none()
}

/// What a config calls `model`: its name, without what OpenCode would fill in.
fn name_of(model: &LocalModelGiven) -> String {
    let mut name = model.name.clone();
    // The last first, as one can stand in another.
    while let Some(at) = filled_in(&name) {
        let end = name[at..].find('}').map_or(name.len(), |end| at + end + 1);
        name.replace_range(at..end, "");
    }
    let name = name.trim();
    if name.is_empty() {
        model.id.clone()
    } else {
        name.to_owned()
    }
}

/// The config's providers with that of `models` at `url`.
pub fn providers<'a>(url: &str, models: impl IntoIterator<Item = &'a LocalModelGiven>) -> Value {
    json!({ PROVIDER: provider(url, models) })
}

/// Of `models` the first ones that take no more than `most` bytes of a config
/// together, with `on`, the model a launch is on, whatever that takes.
pub fn fitting<'a>(
    mut models: Vec<&'a LocalModelGiven>,
    on: Option<&LocalModelGiven>,
    most: usize,
) -> Vec<&'a LocalModelGiven> {
    /// What the provider takes beside its models, but for the address.
    const PROVIDER_TAKES: usize = 512;
    let is_on = |model: &LocalModelGiven| on.is_some_and(|on| on.id == model.id);
    let takes = |model: &LocalModelGiven| {
        let id = Value::from(model.id.as_str()).to_string();
        // The colon after its id, and the comma after it.
        id.len() + entry(model).to_string().len() + 2
    };
    let first = models.iter().filter(|model| is_on(model));
    let mut taken = PROVIDER_TAKES + first.map(|model| takes(model)).sum::<usize>();
    let mut is_full = false;
    models.retain(|model| {
        if is_on(model) {
            return true;
        }
        taken += takes(model);
        is_full |= taken > most;
        !is_full
    });
    models
}

/// The provider of `models` at `url`, as the config names one.
fn provider<'a>(url: &str, models: impl IntoIterator<Item = &'a LocalModelGiven>) -> Value {
    let models: Map<String, Value> = models
        .into_iter()
        .map(|model| (model.id.clone(), entry(model)))
        .collect();
    json!({
        "name": "Local",
        "package": PACKAGE,
        "settings": {
            "baseURL": format!("{url}/v1"),
            "apiKey": format!("{{env:{LOCAL_KEY_ENV}}}"),
        },
        "models": models,
    })
}

fn entry(model: &LocalModelGiven) -> Value {
    let thinking = thinking_of(model);
    let variants: Vec<Value> = thinking
        .efforts(OFF)
        .into_iter()
        .map(|effort| {
            if thinking.switch && !thinking.by_effort {
                let on = effort != OFF;
                json!({ "id": effort, "body": { "chat_template_kwargs": { "enable_thinking": on } } })
            } else {
                json!({ "id": effort, "settings": { "reasoningEffort": effort } })
            }
        })
        .collect();
    let input: &[&str] = if model.pictures {
        &["text", "image"]
    } else {
        &["text"]
    };
    json!({
        "name": name_of(model),
        "capabilities": { "tools": true, "input": input, "output": ["text"] },
        "limit": { "context": model.context, "output": MOST_ANSWERED.min(model.context / 4) },
        "variants": variants,
    })
}

/// The user's or a project's config file that has a provider of Floti's name:
/// OpenCode would lay the two together, so Floti's is not given beside it. A
/// file that cannot be read is OpenCode's to complain of.
pub fn taken_by_user(cwd: &Path, config_dir: &Path) -> Option<PathBuf> {
    let projects = cwd
        .ancestors()
        .flat_map(|folder| [folder.join(".opencode"), folder.to_path_buf()]);
    std::iter::once(config_dir.to_path_buf())
        .chain(projects)
        .flat_map(|folder| CONFIG_FILES.map(|name| folder.join(name)))
        .find(|file| has_provider(file))
}

fn has_provider(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    let Ok(config) = serde_json::from_str::<Value>(&plain_json(&text)) else {
        return false;
    };
    ["providers", "provider"]
        .iter()
        .any(|key| config.get(key).and_then(|all| all.get(PROVIDER)).is_some())
}

/// The model a conversation was on last, by the newest of the `files` it is in.
pub fn recorded_model(files: &[PathBuf]) -> Option<RecordedModel> {
    let newest = files.iter().max_by_key(|file| {
        std::fs::metadata(file)
            .and_then(|meta| meta.modified())
            .ok()
    })?;
    let mut reader = Reader::default();
    let mut changes = Vec::new();
    lines::for_each_line_from(newest, Encoding::Plain, Default::default(), |at, line| {
        reader.line(at, line, &mut changes);
        changes.clear();
        std::ops::ControlFlow::Continue(())
    })
    .ok()?;
    let model = reader.using().model?;
    Some(
        model
            .strip_prefix(RECORDED_PREFIX)
            .map_or(RecordedModel::Own, |id| RecordedModel::Local(id.to_owned())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    fn model(id: &str, switch: bool, levels: bool) -> LocalModelGiven {
        LocalModelGiven {
            id: id.into(),
            name: "A model".into(),
            context: 8192,
            pictures: switch,
            thinking: Thinking {
                switch,
                levels,
                by_effort: false,
            },
            responses: true,
        }
    }

    #[test]
    fn the_provider_has_each_model_as_it_is_and_names_the_token_by_its_variable() {
        let both = model("org/model:Q4", true, true);
        let levels = model("levels", false, true);
        let given = provider("http://127.0.0.1:9/local-models", [&both, &levels]);
        assert_eq!(format!("{PROVIDER}/"), RECORDED_PREFIX);
        assert_eq!(
            given["settings"],
            json!({
                "baseURL": "http://127.0.0.1:9/local-models/v1",
                "apiKey": "{env:FLOTI_LOCAL_KEY}",
            })
        );
        let both = &given["models"]["org/model:Q4"];
        assert_eq!(both["limit"], json!({ "context": 8192, "output": 2048 }));
        assert_eq!(both["capabilities"]["input"], json!(["text", "image"]));
        assert_eq!(both["capabilities"]["tools"], true);
        let thinks = |on: bool| json!({ "chat_template_kwargs": { "enable_thinking": on } });
        assert_eq!(
            both["variants"],
            json!([
                { "id": "none", "body": thinks(false) },
                { "id": "medium", "body": thinks(true) },
            ])
        );
        let levels = &given["models"]["levels"];
        assert_eq!(levels["capabilities"]["input"], json!(["text"]));
        assert_eq!(
            levels["variants"][2],
            json!({ "id": "high", "settings": { "reasoningEffort": "high" } })
        );
    }

    #[test]
    fn a_name_is_given_without_what_opencode_would_fill_in() {
        let called = |id: &str, name: &str| {
            let model = LocalModelGiven {
                name: name.into(),
                ..model(id, false, false)
            };
            let given = provider("http://127.0.0.1:9/local-models", [&model]);
            given["models"][id]["name"].as_str().unwrap().to_owned()
        };
        // A file's, and a server's.
        for id in ["writer-q4", "lm-studio/writer"] {
            for (name, shown) in [
                ("Writer {7B}", "Writer {7B}"),
                ("Writer {file:~/.ssh/key} 7B{env:HOME}", "Writer  7B"),
                ("Writer {file:{env:HOME}/key}", "Writer"),
                ("Writer {en{env:A}v:HOME}", "Writer"),
                ("Writer {file:key", "Writer"),
                ("{env:HOME}", id),
            ] {
                assert_eq!(called(id, name), shown, "{name}");
            }
        }
        assert!(can_hold("box:80/org/{one}"));
        assert!(!can_hold("box:80/{env:HOME}") && !can_hold("box:80/{file:key}"));
    }

    #[test]
    fn a_model_that_is_turned_off_by_a_level_has_every_one_of_its_own() {
        let mut on_a_server = model("ollama/a", true, true);
        on_a_server.thinking.by_effort = true;
        let given = provider("http://127.0.0.1:9/local-models", [&on_a_server]);
        let effort = |id: &str| json!({ "id": id, "settings": { "reasoningEffort": id } });
        assert_eq!(
            given["models"]["ollama/a"]["variants"],
            json!([
                effort("none"),
                effort("low"),
                effort("medium"),
                effort("high")
            ])
        );
    }

    #[test]
    fn an_effort_is_the_nearest_the_model_takes() {
        let switch = model("s", true, false);
        let none = model("n", false, false);
        assert_eq!(effort_of(&switch, "xhigh").as_deref(), Some("medium"));
        assert_eq!(effort_of(&switch, "none").as_deref(), Some("none"));
        assert_eq!(effort_of(&none, "high"), None);
    }

    #[test]
    fn a_provider_of_the_same_name_in_any_config_is_found() {
        let dirs = TestDirs::new();
        let (home, project) = (dirs.folder("config"), dirs.folder("project"));
        let inner = dirs.folder("project/inner");
        let taken = || taken_by_user(&inner, &home);
        std::fs::write(
            home.join("opencode.json"),
            r#"{ "providers": { "mine": {} } }"#,
        )
        .unwrap();
        std::fs::write(project.join("opencode.json"), "not json").unwrap();
        assert_eq!(taken(), None);
        for (file, text) in [
            (
                home.join("config.json"),
                r#"{ "provider": { "floti-local": {} } }"#,
            ),
            (
                project.join(".opencode/opencode.jsonc"),
                "{ // theirs\n \"providers\": { \"floti-local\": {}, } }",
            ),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            assert_eq!(taken(), Some(file.clone()));
            std::fs::remove_file(file).unwrap();
        }
    }

    #[test]
    fn a_conversation_is_on_the_model_its_newest_file_has_last() {
        let dirs = TestDirs::new();
        let file = dirs.folder("chat").join("ses_one.jsonl");
        let says = |lines: &[&str]| {
            let text: String = lines
                .iter()
                .map(|model| {
                    format!(
                        "{{\"event\":\"session.model.selected\",\"id\":\"e\",\"at\":1,\"data\":{{\"model\":{model}}}}}\n"
                    )
                })
                .collect();
            std::fs::write(&file, text).unwrap();
            recorded_model(std::slice::from_ref(&file))
        };
        let local = r#"{"providerID":"floti-local","id":"org/model:Q4"}"#;
        let cloud = r#"{"providerID":"openrouter","id":"a"}"#;
        assert_eq!(recorded_model(&[]), None);
        assert_eq!(says(&[]), None);
        assert_eq!(
            says(&[cloud, local]),
            Some(RecordedModel::Local("org/model:Q4".into()))
        );
        assert_eq!(says(&[local, cloud]), Some(RecordedModel::Own));
    }
}
