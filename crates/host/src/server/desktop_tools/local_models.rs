//! `desktop_local_models`: the models of this computer, for the agents. It
//! lists them with how each stands, and changes with one thing a call what the
//! user's page of them does. A change is shown to the user in a toast, with
//! what undoes it where something does.

use std::path::Path;

use floti_protocol::channels::local_models::{
    LOCAL_MODEL_PREFIX, LocalModel, LocalModelFit, LocalModelOptions, LocalModelProgramStanding,
    LocalModelServer, LocalModelServerStanding, LocalModelStanding, LocalModelsState,
    local_model_id,
};
use floti_protocol::channels::workspace::HostSettingsPatch;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::{DESKTOP_LOCAL_MODELS, path_from};
use crate::agent_tools::JsonObject;
use crate::local_models::service::LocalModels;
use crate::server::hosted::LocalModelsUndo;
use crate::workspace::settings::{SettingsService, plain_address};

const GIB: f64 = 1_073_741_824.0;

/// What `desktop_local_models` was asked for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ModelsAsked {
    Look,
    Unload(String),
    SetOptions(SetOptions),
    AddFolder(String),
    RemoveFolder(String),
    AddServer(String),
    RemoveServer(String),
    Program(Program),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Program {
    Download,
    Stop,
    Remove,
}

/// The options to change of one model: what is left out stays, and null is
/// automatic.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SetOptions {
    id: String,
    #[serde(default, deserialize_with = "given")]
    context_size: Option<Option<u32>>,
    #[serde(default, deserialize_with = "given")]
    card_limit: Option<Option<u64>>,
    #[serde(default, deserialize_with = "given")]
    memory_limit: Option<Option<u64>>,
    #[serde(default, deserialize_with = "given")]
    keep_loaded_minutes: Option<Option<u32>>,
    #[serde(default, deserialize_with = "given")]
    extra: Option<Option<Vec<String>>>,
}

/// A key that is there, null or not, apart from one left out.
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    from: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(from).map(Some)
}

impl SetOptions {
    fn over(self, had: Option<LocalModelOptions>) -> LocalModelOptions {
        let had = had.unwrap_or_default();
        LocalModelOptions {
            context_size: self.context_size.unwrap_or(had.context_size),
            card_limit: self.card_limit.unwrap_or(had.card_limit),
            memory_limit: self.memory_limit.unwrap_or(had.memory_limit),
            keep_loaded_minutes: self.keep_loaded_minutes.unwrap_or(had.keep_loaded_minutes),
            extra: self.extra.unwrap_or(had.extra),
        }
    }
}

/// What came of a call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ModelsAnswer {
    pub sentence: String,
    pub value: Value,
    /// What was changed, for the user's toast, and what undoes it.
    pub did: Option<(String, Option<LocalModelsUndo>)>,
}

/// What `arguments` ask for, or the sentence saying why not.
pub(super) fn asked(arguments: JsonObject) -> Result<ModelsAsked, String> {
    let mut given = arguments.into_iter();
    let (what, value) = match (given.next(), given.next()) {
        (None, _) => return Ok(ModelsAsked::Look),
        (Some(one), None) => one,
        _ => return Err(format!("{DESKTOP_LOCAL_MODELS} does one thing a call.")),
    };
    let named = |value: Value| match value {
        Value::String(text) if !text.trim().is_empty() => Ok(text.trim().to_owned()),
        _ => Err(format!("`{what}` takes a text.")),
    };
    Ok(match what.as_str() {
        "unload" => ModelsAsked::Unload(named(value)?),
        "setOptions" => ModelsAsked::SetOptions(
            serde_json::from_value(value)
                .map_err(|err| format!("`setOptions` is not as it should be: {err}."))?,
        ),
        "addFolder" => ModelsAsked::AddFolder(named(value)?),
        "removeFolder" => ModelsAsked::RemoveFolder(named(value)?),
        "addServer" => ModelsAsked::AddServer(address_of(&named(value)?)),
        "removeServer" => ModelsAsked::RemoveServer(address_of(&named(value)?)),
        "llamaCpp" => ModelsAsked::Program(match value.as_str() {
            Some("download") => Program::Download,
            Some("stop") => Program::Stop,
            Some("remove") => Program::Remove,
            _ => return Err("`llamaCpp` takes download, stop or remove.".to_owned()),
        }),
        other => {
            return Err(format!(
                "`{other}` is not something {DESKTOP_LOCAL_MODELS} takes."
            ));
        }
    })
}

/// A server's address as it is kept: `localhost:8000` is `http://localhost:8000`.
fn address_of(typed: &str) -> String {
    if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("http://{typed}")
    }
}

/// Does what was `asked`, a folder being one from `folder`. Blocking: it may
/// look through the folders.
pub(super) fn carry_out(
    models: &LocalModels,
    settings: &SettingsService,
    folder: &Path,
    asked: ModelsAsked,
) -> Result<ModelsAnswer, String> {
    match asked {
        ModelsAsked::Look => {
            models.look();
            let state = models.state();
            Ok(ModelsAnswer {
                sentence: described(&state),
                value: json!(state),
                did: None,
            })
        }
        ModelsAsked::Unload(named) => {
            let model = model(models, &named)?;
            if model.server.is_none() && model.standing == LocalModelStanding::Unloaded {
                return Ok(already(format!("{} is not loaded.", model.name)));
            }
            models.unload(&model.id)?;
            Ok(done(format!("Unloaded {}", model.name), None))
        }
        ModelsAsked::SetOptions(set) => {
            let model = model(models, &set.id)?;
            if model.server.is_some() {
                // It says whose these are to set.
                models.set_options(&model.id, None)?;
            }
            let had = model.options.clone();
            let options = set.over(had.clone());
            if options == had.clone().unwrap_or_default() {
                return Ok(already(format!("{} was set so already.", model.name)));
            }
            models.set_options(&model.id, Some(options))?;
            let undo = LocalModelsUndo::Options {
                id: model.id,
                options: had,
            };
            Ok(done(
                format!("Changed the options of {}", model.name),
                Some(undo),
            ))
        }
        ModelsAsked::AddFolder(path) => {
            let path = path_from(&path, folder);
            if !path.is_dir() {
                return Err(format!("There is no folder {}.", path.display()));
            }
            let path = path.to_string_lossy().into_owned();
            if !with_folders(settings, |folders| {
                let new = !folders.iter().any(|each| is_same(each, &path));
                new.then(|| folders.push(path.clone())).is_some()
            })? {
                return Ok(already("That folder is looked in already.".to_owned()));
            }
            Ok(done(
                format!("Added the model folder {path}"),
                Some(LocalModelsUndo::RemoveFolder { path }),
            ))
        }
        ModelsAsked::RemoveFolder(path) => {
            let path = path_from(&path, folder).to_string_lossy().into_owned();
            let mut removed = None;
            with_folders(settings, |folders| {
                let at = folders.iter().position(|each| is_same(each, &path));
                removed = at.map(|at| folders.remove(at));
                removed.is_some()
            })?;
            let path = removed.ok_or_else(|| {
                format!("{path} is not a folder the user added, so it cannot be removed.")
            })?;
            Ok(done(
                format!("Removed the model folder {path}"),
                Some(LocalModelsUndo::AddFolder { path }),
            ))
        }
        ModelsAsked::AddServer(address) => {
            if !with_servers(settings, |servers| {
                let new = !servers.iter().any(|each| is_same_server(each, &address));
                new.then(|| servers.push(address.clone())).is_some()
            })? {
                return Ok(already("That server was added already.".to_owned()));
            }
            models.ask_server(&address);
            let servers = models.state().servers;
            let found = servers.iter().find(|server| server.address == address);
            let mut answer = done(
                format!("Added the model server {address}"),
                Some(LocalModelsUndo::RemoveServer {
                    address: address.clone(),
                }),
            );
            if let Some(server) = found {
                answer.sentence = format!("{} {}.", answer.sentence, described_server(server));
            }
            Ok(answer)
        }
        ModelsAsked::RemoveServer(address) => {
            let mut removed = None;
            with_servers(settings, |servers| {
                let at = servers
                    .iter()
                    .position(|each| is_same_server(each, &address));
                removed = at.map(|at| servers.remove(at));
                removed.is_some()
            })?;
            let address = removed.ok_or_else(|| {
                format!("{address} is not a server the user added, so it cannot be removed.")
            })?;
            Ok(done(
                format!("Removed the model server {address}"),
                Some(LocalModelsUndo::AddServer { address }),
            ))
        }
        ModelsAsked::Program(what) => program(models, what),
    }
}

fn program(models: &LocalModels, what: Program) -> Result<ModelsAnswer, String> {
    models.given(true);
    let before = models.state().program;
    match what {
        Program::Download => {
            if before.standing == LocalModelProgramStanding::Ready {
                return Ok(already("llama.cpp is here already.".to_owned()));
            }
            if before.standing == LocalModelProgramStanding::Downloading {
                return Ok(already("llama.cpp is being downloaded already.".to_owned()));
            }
            models.download()?;
            Ok(done(
                "Began to download llama.cpp".to_owned(),
                Some(LocalModelsUndo::StopDownload),
            ))
        }
        Program::Stop => {
            if before.standing != LocalModelProgramStanding::Downloading {
                return Ok(already("llama.cpp is not being downloaded.".to_owned()));
            }
            models.stop_download()?;
            Ok(done("Stopped downloading llama.cpp".to_owned(), None))
        }
        Program::Remove => {
            if before.own {
                return Err("This llama.cpp is the user's own, so it stays.".to_owned());
            }
            if before.here == 0 {
                return Ok(already("llama.cpp is not here.".to_owned()));
            }
            models.remove_program()?;
            Ok(done("Removed llama.cpp".to_owned(), None))
        }
    }
}

fn done(did: String, undo: Option<LocalModelsUndo>) -> ModelsAnswer {
    ModelsAnswer {
        sentence: format!("{did}."),
        value: json!({ "changed": true }),
        did: Some((did, undo)),
    }
}

fn already(sentence: String) -> ModelsAnswer {
    ModelsAnswer {
        sentence,
        value: json!({ "changed": false }),
        did: None,
    }
}

/// Writes the user's folders as `change` leaves them, where it says it changed
/// them, and answers that.
fn with_folders(
    settings: &SettingsService,
    change: impl FnOnce(&mut Vec<String>) -> bool,
) -> Result<bool, String> {
    let mut changed = false;
    settings
        .update(|now| {
            let mut folders = now.local_model_folders.clone();
            changed = change(&mut folders);
            changed.then(|| HostSettingsPatch {
                local_model_folders: Some(folders),
                ..HostSettingsPatch::default()
            })
        })
        .map_err(|err| format!("The folders could not be saved: {err}."))?;
    Ok(changed)
}

/// The same of the servers the user added.
fn with_servers(
    settings: &SettingsService,
    change: impl FnOnce(&mut Vec<String>) -> bool,
) -> Result<bool, String> {
    let mut changed = false;
    settings
        .update(|now| {
            let mut servers = now.local_model_servers.clone();
            changed = change(&mut servers);
            changed.then(|| HostSettingsPatch {
                local_model_servers: Some(servers),
                ..HostSettingsPatch::default()
            })
        })
        .map_err(|err| format!("The servers could not be saved: {err}."))?;
    Ok(changed)
}

fn is_same_server(one: &str, other: &str) -> bool {
    plain_address(one) == plain_address(other)
}

/// Whether two paths name one folder, as the settings compare them.
fn is_same(one: &str, other: &str) -> bool {
    let plain = |path: &str| path.trim_end_matches(['/', '\\']).to_lowercase();
    plain(one) == plain(other)
}

/// The model `named` by its id, as a launch names it or alone, or by its name.
fn model(models: &LocalModels, named: &str) -> Result<LocalModel, String> {
    models.given(true);
    of_name(&models.state().models, named)
}

/// The one of `all` that is `named`. A name two have is neither's.
fn of_name(all: &[LocalModel], named: &str) -> Result<LocalModel, String> {
    let id = local_model_id(named).unwrap_or(named);
    if let Some(model) = all.iter().find(|model| model.id == id) {
        return Ok(model.clone());
    }
    let mut called = all
        .iter()
        .filter(|model| model.name.eq_ignore_ascii_case(id));
    match (called.next(), called.next()) {
        (Some(model), None) => Ok(model.clone()),
        (Some(one), Some(two)) => {
            let ids: Vec<String> = [one, two]
                .into_iter()
                .chain(called)
                .map(|model| format!("{LOCAL_MODEL_PREFIX}{}", model.id))
                .collect();
            Err(format!(
                "More than one local model is called {id}. Name one of them: {}.",
                ids.join(", ")
            ))
        }
        (None, _) => Err(format!(
            "There is no local model {id}: call {DESKTOP_LOCAL_MODELS} with nothing to list them."
        )),
    }
}

fn described(state: &LocalModelsState) -> String {
    let mut lines = vec![match (&state.program.standing, state.program.own) {
        (LocalModelProgramStanding::Ready, true) => "llama.cpp: the user's own".to_owned(),
        (LocalModelProgramStanding::Ready, false) => "llama.cpp: downloaded".to_owned(),
        (LocalModelProgramStanding::Missing, _) => format!(
            "llama.cpp: not here, a download of {}. No model file runs without it",
            size(state.program.bytes)
        ),
        (LocalModelProgramStanding::Downloading, _) => format!(
            "llama.cpp: downloading, {} of {}",
            size(state.program.here),
            size(state.program.bytes)
        ),
        (LocalModelProgramStanding::Failed { why }, _) => {
            format!("llama.cpp: its download failed: {why}")
        }
        (LocalModelProgramStanding::Unavailable, _) => {
            "llama.cpp: there is no download for this computer".to_owned()
        }
    }];
    if state.models.is_empty() {
        lines.push("No local models were found.".to_owned());
    }
    lines.extend(state.models.iter().map(line));
    let folders: Vec<String> = state
        .folders
        .iter()
        .map(|folder| {
            let unread = if folder.readable {
                ""
            } else {
                " (could not be read)"
            };
            format!("{}{unread}", folder.path)
        })
        .collect();
    if !folders.is_empty() {
        lines.push(format!("Looked in: {}", folders.join(", ")));
    }
    lines.extend(state.servers.iter().map(|server| {
        let own = if server.own {
            ", added by the user"
        } else {
            ""
        };
        format!(
            "Server {}{own}: {}",
            server.address,
            described_server(server)
        )
    }));
    if let Some(preset) = &state.preset
        && let Some(path) = &preset.path
    {
        let problem = preset.problem.as_deref();
        let problem = problem.map_or_else(String::new, |why| format!(", not used. {why}"));
        lines.push(format!("llama.cpp preset file: {path}{problem}"));
    }
    if state.partial {
        lines.push("There may be more: the look stopped at its limit of files.".to_owned());
    }
    lines.join("\n")
}

fn described_server(server: &LocalModelServer) -> String {
    let name = &server.name;
    match server.standing {
        LocalModelServerStanding::Answers => format!("{name} has {} models", server.models),
        LocalModelServerStanding::Looking => format!("{name} has not answered yet"),
        LocalModelServerStanding::Silent => format!("{name} does not answer"),
        LocalModelServerStanding::WantsKey => {
            format!("{name} wants a key, so Floti can't use it")
        }
    }
}

fn line(model: &LocalModel) -> String {
    if let Some(server) = &model.server {
        let (id, name) = (&model.id, &model.name);
        return format!("{LOCAL_MODEL_PREFIX}{id}: {name}, run by {server}");
    }
    let fit = match model.fit {
        LocalModelFit::Card => "fits the graphics card",
        LocalModelFit::Partly => "runs partly from the computer's memory, slower",
        LocalModelFit::TooBig => "too big for this computer",
        LocalModelFit::Unknown => "not known whether it fits",
    };
    let mut said = format!(
        "{LOCAL_MODEL_PREFIX}{}: {}, {}, {fit}",
        model.id,
        model.name,
        size(model.bytes)
    );
    match (model.standing, model.progress) {
        (LocalModelStanding::Unloaded, _) => {}
        (LocalModelStanding::Loading, Some(progress)) => {
            said.push_str(&format!(", loading ({progress}%)"));
        }
        (LocalModelStanding::Loading, None) => said.push_str(", loading"),
        (LocalModelStanding::Loaded, _) => said.push_str(", loaded"),
    }
    if model.options.is_some() {
        said.push_str(", with options of its own");
    }
    if model.preset.is_some() {
        said.push_str(", with options from the preset file");
    }
    if let Some(problem) = &model.problem {
        said.push_str(&format!(". {problem}"));
    }
    said
}

fn size(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / GIB)
}

#[cfg(test)]
mod tests {
    use serde_json::from_value;

    use super::*;

    fn read(value: Value) -> Result<ModelsAsked, String> {
        let Value::Object(arguments) = value else {
            panic!("arguments are an object")
        };
        asked(arguments)
    }

    #[test]
    fn a_call_asks_for_nothing_or_one_thing() {
        assert_eq!(read(json!({})), Ok(ModelsAsked::Look));
        assert_eq!(
            read(json!({ "unload": " one " })),
            Ok(ModelsAsked::Unload("one".into()))
        );
        assert_eq!(
            read(json!({ "llamaCpp": "download" })),
            Ok(ModelsAsked::Program(Program::Download))
        );
        assert_eq!(
            read(json!({ "addServer": "localhost:8000" })),
            Ok(ModelsAsked::AddServer("http://localhost:8000".into()))
        );
        for bad in [
            json!({ "unload": "one", "addFolder": "two" }),
            json!({ "unload": 3 }),
            json!({ "addServer": "" }),
            json!({ "llamaCpp": "run" }),
            json!({ "delete": "one" }),
            json!({ "setOptions": { "contextSize": 8192 } }),
            json!({ "setOptions": { "id": "one", "threads": 4 } }),
        ] {
            assert!(read(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_name_two_models_have_is_answered_with_their_ids() {
        let model = |id: &str, name: &str| -> LocalModel {
            from_value(json!({
                "id": id, "name": name, "quantization": null, "bytes": 1, "fit": "card",
                "standing": "unloaded", "contextMax": null, "options": null,
            }))
            .unwrap()
        };
        let all = [
            model("a", "Finch"),
            model("b", "finch"),
            model("finch", "Wren"),
        ];
        let id = |named: &str| of_name(&all, named).map(|model| model.id);
        assert_eq!(id("wren"), Ok("finch".into()));
        assert_eq!(id("local/b"), Ok("b".into()));
        assert_eq!(id("finch"), Ok("finch".into()));
        let why = id("FINCH").unwrap_err();
        assert!(
            why.ends_with("Name one of them: local/a, local/b."),
            "{why}"
        );
        assert!(id("robin").unwrap_err().contains("no local model robin"));
    }

    #[test]
    fn a_server_and_its_models_are_told_by_its_name() {
        let mut state: LocalModelsState = from_value(json!({
            "program": {
                "standing": { "kind": "missing" }, "own": false, "located": false, "lost": false,
                "bytes": 1, "here": 0, "folder": "/llama", "version": null,
            },
            "computer": {
                "cards": [], "cardKnown": true, "card": null, "memory": null, "memoryLimit": null,
            },
            "models": [{
                "id": "ollama/writer:latest", "name": "writer", "quantization": null, "bytes": 1,
                "fit": "unknown", "standing": "unloaded", "contextMax": null, "options": null,
                "server": "Ollama",
            }],
            "folders": [], "partial": false, "looking": false,
        }))
        .unwrap();
        state.servers = from_value(json!([
            { "name": "Ollama", "address": "http://127.0.0.1:1", "own": false, "models": 2, "standing": "answers" },
            { "name": "a:2", "address": "http://a:2", "own": true, "models": 0, "standing": "silent" },
        ]))
        .unwrap();
        let said = described(&state);
        for line in [
            "local/ollama/writer:latest: writer, run by Ollama",
            "Server http://127.0.0.1:1: Ollama has 2 models",
            "Server http://a:2, added by the user: a:2 does not answer",
        ] {
            assert!(said.lines().any(|each| each == line), "{said}");
        }
    }

    #[test]
    fn an_option_left_out_stays_and_null_makes_it_automatic() {
        let Ok(ModelsAsked::SetOptions(set)) = read(json!({ "setOptions": {
            "id": "one", "contextSize": null, "keepLoadedMinutes": 5
        } })) else {
            panic!("it sets options")
        };
        let had = LocalModelOptions {
            context_size: Some(8192),
            memory_limit: Some(1 << 33),
            ..LocalModelOptions::default()
        };
        assert_eq!(
            set.over(Some(had)),
            LocalModelOptions {
                memory_limit: Some(1 << 33),
                keep_loaded_minutes: Some(5),
                ..LocalModelOptions::default()
            }
        );
    }
}
