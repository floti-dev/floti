//! What an agent sets up for its user: `profiles` and `workspace_create`.
//!
//! Each does what the user's own Save, Delete and New workspace do, and the
//! user's window shows it with its Undo. A profile gives no wider a permission
//! mode than its writer has (`hosted/children/own_profiles.rs`). A workspace is
//! made wherever the session may write files itself.

use std::sync::Arc;

use floti_protocol::channels::sessions::Profile;
use serde_json::Value;

use super::changing::answer;
use super::{NO_LIVE_SESSION, SessionsWorld, problem};
use crate::agent_tools::{CallToolResult, JsonObject};
use crate::server::hosted::ProfileWish;
use crate::server::records::permission_mode_name;

/// `profiles`: every one, or one saved or deleted.
pub(super) async fn profiles(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let asked = match asked(arguments) {
        Ok(asked) => asked,
        Err(why) => return problem(&why),
    };
    if !matches!(asked, Asked::List) && me.is_none() {
        return problem(NO_LIVE_SESSION);
    }
    let me = me.unwrap_or_default();
    let done = tokio::task::spawn_blocking(move || match asked {
        Asked::List => world.profiles().map(|profiles| listed(&profiles)),
        Asked::Save(wish) => world.save_profile(me, &wish).map(|(profile, made)| {
            let did = if made { "Made" } else { "Changed" };
            format!("{did} the profile.\n{}", line(&profile))
        }),
        Asked::Delete(name) => world
            .delete_profile(me, &name)
            .map(|name| format!("Deleted the profile {name}. The user sees a toast with Undo.")),
    });
    answer(done.await)
}

/// `workspace_create`: a new workspace at `folder`, from `template`.
pub(super) async fn workspace(
    world: Arc<dyn SessionsWorld>,
    me: Option<u64>,
    arguments: &JsonObject,
) -> CallToolResult {
    let Some(me) = me else {
        return problem(NO_LIVE_SESSION);
    };
    let given = |name: &str| {
        arguments
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let Some(folder) = given("folder") else {
        return problem("Give the new workspace's folder in folder.");
    };
    let template = given("template");
    let made = tokio::task::spawn_blocking(move || {
        let made = world.make_workspace(me, &folder, template)?;
        let Some(path) = made.path else {
            return Err(made.problems.join(" "));
        };
        Ok(if made.problems.is_empty() {
            format!("Made the workspace {path}.")
        } else {
            format!(
                "Made the workspace {path}, without some of its template: {}",
                made.problems.join(" ")
            )
        })
    });
    answer(made.await)
}

#[derive(Debug)]
enum Asked {
    List,
    Save(Box<ProfileWish>),
    Delete(String),
}

fn asked(arguments: &JsonObject) -> Result<Asked, String> {
    let given = |name| arguments.get(name).filter(|value| !value.is_null());
    match (given("save"), given("delete")) {
        (None, None) => Ok(Asked::List),
        (Some(_), Some(_)) => Err("Give either save or delete, not both.".to_owned()),
        (Some(save), None) => {
            let wish: ProfileWish =
                serde_json::from_value(save.clone()).map_err(|err| format!("save: {err}."))?;
            if wish.name.trim().is_empty() {
                return Err("Give the profile's name in save.".to_owned());
            }
            Ok(Asked::Save(Box::new(wish)))
        }
        (None, Some(Value::String(name))) if !name.trim().is_empty() => {
            Ok(Asked::Delete(name.trim().to_owned()))
        }
        (None, Some(_)) => Err("delete is the name of a profile.".to_owned()),
    }
}

fn listed(profiles: &[Profile]) -> String {
    if profiles.is_empty() {
        return "There are no profiles.".to_owned();
    }
    profiles.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// A profile as one line: its name and folder, then what it sets.
fn line(profile: &Profile) -> String {
    let mut sets = Vec::new();
    if let Some(mode) = profile.permission_mode {
        sets.push(format!("mode {}", permission_mode_name(mode)));
    }
    if let Some(backend) = &profile.backend {
        sets.push(format!("backend {}", backend.as_str()));
    }
    for (backend, model) in &profile.models {
        sets.push(format!("model {model} on {backend}"));
    }
    for (backend, effort) in &profile.efforts {
        sets.push(format!("effort {} on {backend}", effort.as_str()));
    }
    if let Some(agent) = &profile.agent {
        sets.push(format!("starts as {agent}"));
    }
    for (what, list) in [
        ("overlays", &profile.overlays),
        ("access", &profile.access),
        ("MCP servers", &profile.mcp),
    ] {
        if !list.is_empty() {
            sets.push(format!("{what} {}", list.join(", ")));
        }
    }
    if let Some(pi) = &profile.pi {
        for (what, list) in [
            ("Pi extensions", &pi.extensions),
            ("Pi tools", &pi.tools),
            ("Pi models", &pi.models),
        ] {
            if !list.is_empty() {
                sets.push(format!("{what} {}", list.join(", ")));
            }
        }
    }
    if profile.session_agents == Some(false) {
        sets.push("agents false".to_owned());
    }
    if profile.remote_control == Some(true) {
        sets.push("Remote Control".to_owned());
    }
    if let Some(prompt) = &profile.opening_prompt {
        sets.push(format!("prompt {prompt:?}"));
    }
    let sets = if sets.is_empty() {
        String::new()
    } else {
        format!(": {}", sets.join("; "))
    };
    format!("{} ({}){sets}", profile.name, profile.root)
}
