//! `desktop_pi`: Pi's own configuration, for the agents. It says how Pi is
//! set up on the caller's host, and changes it with the calls the Pi page of
//! Settings makes ([`PiSetupHandle`]), one thing a call. A change is shown to
//! the user in a toast, with what undoes it. Signing in is the user's, on the
//! page. A server's key is only ever said to be there.

use std::collections::BTreeMap;
use std::path::Path;

use floti_protocol::channels::pi_setup::{
    PiKey, PiProbeRequest, PiProvider, PiRun, PiServer, PiServerDraft, PiServerModel,
    PiSettingsPatch, PiSetup, PiSetupWrote, PiSwitch,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::DESKTOP_PI;
use crate::agent::pi::setup::commands::package_from;
use crate::agent::pi::setup::shown_source;
use crate::agent_tools::JsonObject;
use crate::server::features::PiSetupHandle;

/// The API a new server is spoken to by when the call names none.
const DEFAULT_API: &str = "openai-completions";

/// What `desktop_pi` was asked for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PiAsked {
    Look,
    FindModels(FindModels),
    SaveServer(SaveServer),
    RemoveServer(String),
    Set(Set),
    Install(String),
    Remove(String),
    UpdatePackages,
    RefreshModels,
}

/// A server to ask for its models: one Pi has by its id, or an address.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FindModels {
    id: Option<String>,
    base_url: Option<String>,
    api: Option<String>,
    key: Option<String>,
}

/// A server to add, or the one with `id` to change: what is left out stays
/// as it is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SaveServer {
    id: Option<String>,
    name: Option<String>,
    base_url: Option<String>,
    api: Option<String>,
    key: Option<String>,
    developer_role: Option<bool>,
    reasoning_effort: Option<bool>,
    models: Option<Vec<Model>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Model {
    id: String,
    context_window: Option<u64>,
    max_tokens: Option<u64>,
    #[serde(default)]
    reasoning: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Set {
    favorites: Option<Vec<String>>,
    tools: Option<BTreeMap<String, bool>>,
    extensions: Option<BTreeMap<String, bool>>,
}

/// What came of a call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PiAnswer {
    pub sentence: String,
    pub value: Value,
    /// What was changed, for the user's toast, and the number that undoes it.
    pub did: Option<(String, Option<u64>)>,
}

/// What `arguments` ask for, or the sentence saying why not.
pub(super) fn asked(arguments: JsonObject) -> Result<PiAsked, String> {
    let mut given = arguments.into_iter();
    let (what, value) = match (given.next(), given.next()) {
        (None, _) => return Ok(PiAsked::Look),
        (Some(one), None) => one,
        _ => return Err(format!("{DESKTOP_PI} does one thing a call.")),
    };
    let named = |value: Value| match value {
        Value::String(text) if !text.trim().is_empty() => Ok(text.trim().to_owned()),
        _ => Err(format!("`{what}` takes a text.")),
    };
    Ok(match what.as_str() {
        "findModels" => PiAsked::FindModels(shaped(&what, value)?),
        "saveServer" => PiAsked::SaveServer(shaped(&what, value)?),
        "removeServer" => PiAsked::RemoveServer(named(value)?),
        "set" => match shaped(&what, value)? {
            set if set == Set::default() => {
                return Err("`set` takes favorites, tools or extensions.".to_owned());
            }
            set => PiAsked::Set(set),
        },
        "install" => PiAsked::Install(named(value)?),
        "remove" => PiAsked::Remove(named(value)?),
        "update" => match value.as_str() {
            Some("packages") => PiAsked::UpdatePackages,
            Some("models") => PiAsked::RefreshModels,
            _ => return Err("`update` takes packages or models.".to_owned()),
        },
        other => return Err(format!("`{other}` is not something {DESKTOP_PI} takes.")),
    })
}

fn shaped<T: DeserializeOwned>(what: &str, value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|err| format!("`{what}` is not as it should be: {err}."))
}

/// Does what was `asked`, a package's folder being one from `folder`.
/// Blocking: it may ask Pi, a server or the network.
pub(super) fn carry_out(
    pi: &PiSetupHandle,
    folder: &Path,
    asked: PiAsked,
) -> Result<PiAnswer, String> {
    match asked {
        PiAsked::Look => {
            let setup = pi.read()?;
            let providers = pi.providers()?;
            Ok(PiAnswer {
                sentence: described(&setup, &providers),
                value: json!({ "setup": setup, "providers": providers }),
                did: None,
            })
        }
        PiAsked::FindModels(find) => {
            let probed = pi.probe(&probe_of(find, &pi.read()?)?)?;
            let ids: Vec<&str> = probed
                .models
                .iter()
                .map(|model| model.id.as_str())
                .collect();
            Ok(PiAnswer {
                sentence: match ids.as_slice() {
                    [] => format!("{} has no models.", probed.base_url),
                    ids => format!("{} has {}.", probed.base_url, ids.join(", ")),
                },
                value: json!(probed),
                did: None,
            })
        }
        PiAsked::SaveServer(save) => {
            let is_new = save.id.is_none();
            let draft = draft_of(save, &pi.read()?)?;
            let (id, wrote) = pi.save_server(&draft)?;
            let did = if is_new { "Added" } else { "Changed" };
            Ok(changed(
                format!("{did} the server {}", draft.name.trim()),
                &wrote,
                json!({ "id": id }),
            ))
        }
        PiAsked::RemoveServer(id) => {
            let name = server(&pi.read()?, &id)?.name.clone();
            let wrote = pi.remove_server(&id)?;
            Ok(changed(
                format!("Removed the server {name}"),
                &wrote,
                json!({}),
            ))
        }
        PiAsked::Set(set) => {
            let did = said_of(&set);
            let wrote = pi.change(&PiSettingsPatch {
                favorites: set.favorites,
                tools: set.tools.map(switches),
                extensions: set.extensions.map(switches),
            })?;
            Ok(changed(did, &wrote, json!({})))
        }
        PiAsked::Install(source) => {
            let source = package_from(&source, folder);
            let undo = pi.run(&PiRun::Install {
                source: source.clone(),
            })?;
            Ok(ran(format!("Installed {}", shown_source(&source)), undo))
        }
        PiAsked::Remove(source) => {
            let undo = pi.run(&PiRun::Remove {
                source: source.clone(),
            })?;
            Ok(ran(format!("Removed {}", shown_source(&source)), undo))
        }
        PiAsked::UpdatePackages => {
            pi.run(&PiRun::UpdatePackages)?;
            Ok(ran("Updated its packages".to_owned(), None))
        }
        PiAsked::RefreshModels => {
            pi.run(&PiRun::RefreshModels)?;
            Ok(PiAnswer {
                sentence: "Pi has read its providers' models again.".to_owned(),
                value: json!({}),
                did: None,
            })
        }
    }
}

fn ran(did: String, undo: Option<u64>) -> PiAnswer {
    PiAnswer {
        sentence: format!("{did}. Sessions of Pi started from now on have it so."),
        value: json!({ "changed": true }),
        did: Some((did, undo)),
    }
}

/// The answer to a change of one of Pi's files, which may have changed
/// nothing.
fn changed(did: String, wrote: &PiSetupWrote, mut value: Value) -> PiAnswer {
    value["changed"] = json!(wrote.undo.is_some());
    if wrote.undo.is_none() {
        return PiAnswer {
            sentence: "Pi was set up so already.".to_owned(),
            value,
            did: None,
        };
    }
    PiAnswer {
        value,
        ..ran(did, wrote.undo)
    }
}

fn switches(given: BTreeMap<String, bool>) -> Vec<PiSwitch> {
    given
        .into_iter()
        .map(|(id, on)| PiSwitch { id, on })
        .collect()
}

/// What a `set` does, for the toast.
fn said_of(set: &Set) -> String {
    let mut parts = Vec::new();
    if set.favorites.is_some() {
        parts.push("the favorite models".to_owned());
    }
    for (id, on) in [&set.tools, &set.extensions]
        .into_iter()
        .flatten()
        .flatten()
    {
        parts.push(format!("{id} {}", if *on { "on" } else { "off" }));
    }
    format!("Set {}", parts.join(", "))
}

fn server<'a>(setup: &'a PiSetup, id: &str) -> Result<&'a PiServer, String> {
    setup
        .servers
        .iter()
        .find(|server| server.id == id)
        .ok_or_else(|| {
            let ids: Vec<&str> = setup.servers.iter().map(|each| each.id.as_str()).collect();
            match ids.as_slice() {
                [] => format!("Pi has no server {id}: it has none."),
                ids => format!("Pi has no server {id}: it has {}.", ids.join(", ")),
            }
        })
}

fn probe_of(find: FindModels, setup: &PiSetup) -> Result<PiProbeRequest, String> {
    let known = find.id.as_deref().map(|id| server(setup, id)).transpose()?;
    let base_url = find
        .base_url
        .or_else(|| known.map(|server| server.base_url.clone()))
        .ok_or("`findModels` takes a server's id or its baseUrl.")?;
    Ok(PiProbeRequest {
        base_url,
        api: find
            .api
            .or_else(|| known.map(|server| server.api.clone()))
            .unwrap_or_else(|| DEFAULT_API.to_owned()),
        // Left out, a server Pi has is asked with the key it has.
        key: find.key.or_else(|| known.is_none().then(String::new)),
        id: find.id,
    })
}

fn draft_of(save: SaveServer, setup: &PiSetup) -> Result<PiServerDraft, String> {
    let models = save.models.map(|models| {
        models
            .into_iter()
            .map(|model| PiServerModel {
                id: model.id,
                context_window: model.context_window,
                max_tokens: model.max_tokens,
                reasoning: model.reasoning,
            })
            .collect()
    });
    let Some(id) = save.id else {
        let needed = |given: Option<String>, what: &str| {
            given.ok_or_else(|| format!("A new server takes `{what}`."))
        };
        return Ok(PiServerDraft {
            id: None,
            name: needed(save.name, "name")?,
            base_url: needed(save.base_url, "baseUrl")?,
            api: save.api.unwrap_or_else(|| DEFAULT_API.to_owned()),
            key: Some(save.key.unwrap_or_default()),
            developer_role: save.developer_role.unwrap_or(false),
            reasoning_effort: save.reasoning_effort.unwrap_or(false),
            models: models.unwrap_or_default(),
        });
    };
    let had = server(setup, &id)?.clone();
    Ok(PiServerDraft {
        id: Some(id),
        name: save.name.unwrap_or(had.name),
        base_url: save.base_url.unwrap_or(had.base_url),
        api: save.api.unwrap_or(had.api),
        key: save.key,
        developer_role: save.developer_role.unwrap_or(had.developer_role),
        reasoning_effort: save.reasoning_effort.unwrap_or(had.reasoning_effort),
        models: models.unwrap_or(had.models),
    })
}

/// How Pi is set up, a line for each part.
fn described(setup: &PiSetup, providers: &[PiProvider]) -> String {
    let listed = |items: Vec<String>| match items.as_slice() {
        [] => "none".to_owned(),
        items => items.join(", "),
    };
    let on = |switches: &[PiSwitch]| {
        let on = switches.iter().filter(|each| each.on);
        listed(on.map(|each| each.id.clone()).collect())
    };
    let signed = |state: Option<bool>| {
        let those = providers.iter().filter(|each| each.signed_in == state);
        listed(those.map(|each| each.id.clone()).collect())
    };
    let mut lines = Vec::new();
    for file in [&setup.models_file, &setup.settings_file] {
        if let Some(problem) = &file.problem {
            let line = problem
                .line
                .map_or(String::new(), |line| format!(" line {line}:"));
            lines.push(format!(
                "Pi ignores {}:{line} {}",
                file.path, problem.message
            ));
        }
    }
    lines.push(format!("Signed in: {}", signed(Some(true))));
    if providers.iter().any(|each| each.signed_in.is_none()) {
        lines.push(format!("Sign-in unknown: {}", signed(None)));
    }
    let servers = setup.servers.iter().map(|server| {
        let models: Vec<&str> = server.models.iter().map(|each| each.id.as_str()).collect();
        let key = match &server.key {
            PiKey::None => String::new(),
            PiKey::Variable { name } => format!(", key from ${name}"),
            PiKey::Command => ", key from a command".to_owned(),
            PiKey::Set => ", key set".to_owned(),
        };
        format!(
            "{} at {}{key} ({})",
            server.id,
            server.base_url,
            models.join(", ")
        )
    });
    lines.push(format!("Local servers: {}", listed(servers.collect())));
    lines.push(format!(
        "Favorite models: {}",
        listed(setup.favorites.clone())
    ));
    lines.push(format!("Packages: {}", listed(setup.packages.clone())));
    lines.push(format!("Built-in extensions on: {}", on(&setup.extensions)));
    lines.push(format!("Default tools on: {}", on(&setup.tools)));
    lines.join("\n")
}

#[cfg(test)]
mod tests;
