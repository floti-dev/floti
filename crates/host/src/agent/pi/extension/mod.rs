//! Floti's Pi extension: one TypeScript file in the floti binary, written
//! into each launch folder and given to Pi with `-e`. Nothing is written into
//! Pi's own folder or the repository.
//!
//! It is told everything by its environment ([`env`]). It runs `floti hook pi`
//! before each tool call and as the session goes on, answers Pi's question
//! about trusting the project, registers Floti's tool families as MCP servers
//! for the session and, on Windows, keeps Pi's mouse modes reaching the
//! terminal.
//!
//! It gives Pi the local models too, as a provider of this launch alone
//! ([`local_env`]), so that `/model` changes among them and Pi's own.
//!
//! It also keeps [`NOTE_FILE`] in the launch folder, written whole and
//! renamed: `version` (1), `sessionId`, `contextTokens` and `contextWindow`
//! (each `null` where Pi does not know), and `commands`, each with its
//! `name`, its `source` (`extension`, `prompt` or `skill`) and its
//! `description` where it has one. Pi's own built-in commands are not among
//! them, as Pi does not list them.
//!
//! [`llama`] is another, for a Pi started only to set up llama.cpp.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use floti_protocol::channels::common::PermissionMode;

use super::models;
use crate::agent::AgentToolServer;
use crate::agent::hook::HookCommand;
use crate::agent::local::{LOCAL_KEY_ENV, LocalModelGiven, Thinking};
use crate::agent_cli::TOKEN_VAR;
use crate::agent_tools::DirectAccess;
use crate::{Error, Result};

pub mod llama;

/// The extension's file name in a launch folder.
pub const EXTENSION_FILE: &str = "floti.ts";

/// What the extension keeps in the launch folder of the session's context and
/// commands.
pub const NOTE_FILE: &str = "pi.json";

/// The extension's source.
pub const EXTENSION: &str = include_str!("floti.ts");

/// Names the floti executable the extension runs the hook with.
pub const HOOK_ENV: &str = "FLOTI_PI_HOOK";

/// `1` in Don't ask, where what the hook leaves undecided is refused.
pub const DONT_ASK_ENV: &str = "FLOTI_PI_DONT_ASK";

/// `1` where nobody is at the session's terminal.
pub const UNATTENDED_ENV: &str = "FLOTI_PI_UNATTENDED";

/// The tool families as a JSON object, each one's name with its address.
pub const FAMILIES_ENV: &str = "FLOTI_PI_FAMILIES";

/// The provider of the local models as a JSON object, in Pi's own shape but for
/// the token, which is in [`LOCAL_KEY_ENV`].
pub const LOCAL_ENV: &str = "FLOTI_PI_LOCAL";

/// The most tokens of one answer of a local model.
const MOST_ANSWERED: u64 = 16 * 1024;

/// What of `model`'s thinking Pi can set: on and off where its template takes
/// that, and otherwise its levels. Pi speaks one of the two to a model.
pub fn thinking_of(model: &LocalModelGiven) -> Thinking {
    Thinking {
        levels: model.thinking.levels && !model.thinking.switch,
        ..model.thinking
    }
}

/// Tells the extension of the local models `models`, reached at `access`.
pub fn local_env(access: &DirectAccess, models: &[LocalModelGiven]) -> [(OsString, OsString); 2] {
    let models: Vec<serde_json::Value> = models.iter().map(local_model).collect();
    let provider = serde_json::json!({
        "name": "Local",
        "baseUrl": format!("{}/v1", access.url),
        "api": "openai-completions",
        "models": models,
    });
    [
        (LOCAL_ENV.into(), provider.to_string().into()),
        (LOCAL_KEY_ENV.into(), access.token.clone().into()),
    ]
}

fn local_model(model: &LocalModelGiven) -> serde_json::Value {
    let thinking = thinking_of(model);
    let takes = thinking.efforts("off");
    // A level Pi has that is not named here is shown; `null` hides it.
    let levels: serde_json::Map<String, serde_json::Value> = models::LEVELS
        .into_iter()
        .map(|level| {
            let taken = takes.contains(&level).then_some(level);
            (level.to_owned(), taken.into())
        })
        .collect();
    let mut compat = serde_json::json!({
        "supportsStore": false,
        "supportsUsageInStreaming": true,
        "supportsStrictMode": false,
        "maxTokensField": "max_tokens",
        "supportsReasoningEffort": thinking.levels,
    });
    if thinking.switch {
        compat["thinkingFormat"] = "qwen-chat-template".into();
    }
    let input: &[&str] = if model.pictures {
        &["text", "image"]
    } else {
        &["text"]
    };
    serde_json::json!({
        "id": model.id,
        "name": model.name,
        "reasoning": !takes.is_empty(),
        "thinkingLevelMap": levels,
        "input": input,
        "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 },
        "contextWindow": model.context,
        "maxTokens": MOST_ANSWERED.min(model.context / 2),
        "compat": compat,
    })
}

/// Writes the extension into the launch folder `folder`, and answers its path.
///
/// # Errors
///
/// The file cannot be written.
pub fn write(folder: &Path) -> Result<PathBuf> {
    let path = folder.join(EXTENSION_FILE);
    std::fs::write(&path, EXTENSION).map_err(|source| Error::path("write", &path, source))?;
    Ok(path)
}

/// Names `hook`'s program to the extension.
pub fn hook_env(hook: &HookCommand) -> (OsString, OsString) {
    (HOOK_ENV.into(), hook.program.clone().into_os_string())
}

/// The tools a session's model is shown from its start, each by its family,
/// where the launch allows it; it finds every other with Pi's own search. A
/// session is asked for these before it has a reason to look for a tool.
const SHOWN_AT_ONCE: [(&str, &str); 2] = [
    ("floti-sessions", "session_title"),
    ("floti-agents", "agents_report"),
];

/// Names the tool families `servers` to the extension: where each is, what it
/// is for and its tools shown from the start. The session's token has a
/// variable of its own, which Pi itself puts in a request's header.
pub fn families_env(servers: &[AgentToolServer]) -> Vec<(OsString, OsString)> {
    let families: serde_json::Map<String, serde_json::Value> = servers
        .iter()
        .map(|server| {
            let direct: Vec<&str> = SHOWN_AT_ONCE
                .into_iter()
                .filter(|(family, tool)| {
                    *family == server.name && server.allowed_tools.iter().any(|name| name == tool)
                })
                .map(|(_, tool)| tool)
                .collect();
            let told = serde_json::json!({
                "url": server.url,
                "description": server.description,
                "direct": direct,
            });
            (server.name.clone(), told)
        })
        .collect();
    let mut env = vec![(
        FAMILIES_ENV.into(),
        serde_json::Value::Object(families).to_string().into(),
    )];
    // Every family of a session takes the same token.
    if let Some(server) = servers.first() {
        env.push((TOKEN_VAR.into(), server.token.clone().into()));
    }
    env
}

/// What the extension is told of a launch in `mode` given the families
/// `servers`. The hook ([`hook_env`]) and the launch folder are not here: the
/// host gives those to a launch that runs the hook.
pub fn env(
    mode: Option<PermissionMode>,
    unattended: bool,
    servers: &[AgentToolServer],
) -> Vec<(OsString, OsString)> {
    let flag = |on: bool| OsString::from(if on { "1" } else { "0" });
    let mut env = vec![
        (
            DONT_ASK_ENV.into(),
            flag(mode == Some(PermissionMode::DontAsk)),
        ),
        (UNATTENDED_ENV.into(), flag(unattended)),
    ];
    env.extend(families_env(servers));
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::pi::hook::PiFormat;
    use crate::session::LAUNCH_DIR_ENV;
    use crate::testkit::TestDirs;

    fn server(name: &str) -> AgentToolServer {
        AgentToolServer {
            name: name.to_owned(),
            description: format!("What {name} is for."),
            url: format!("http://127.0.0.1:9/{name}"),
            token: "a-token".to_owned(),
            ..AgentToolServer::default()
        }
    }

    fn told(env: &[(OsString, OsString)], name: &str) -> Option<String> {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.to_str().unwrap().to_owned())
    }

    #[test]
    fn it_is_written_into_the_launch_folder_as_it_is_in_the_binary() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a launch");
        let path = write(&folder).unwrap();
        assert_eq!(path, folder.join(EXTENSION_FILE));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), EXTENSION);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        assert!(write(&folder.join("missing")).is_err());
    }

    #[test]
    fn it_is_told_the_launch_and_the_token_only_in_its_own_variable() {
        let hook = HookCommand::new("/a b/floti", &PiFormat);
        let mut servers = [server("floti-agents"), server("floti-sessions")];
        servers[1].allowed_tools = vec!["session_title".into(), "sessions_send".into()];
        let env = super::env(Some(PermissionMode::DontAsk), true, &servers);
        assert_eq!(hook_env(&hook), (HOOK_ENV.into(), "/a b/floti".into()));
        assert_eq!(told(&env, DONT_ASK_ENV).as_deref(), Some("1"));
        assert_eq!(told(&env, UNATTENDED_ENV).as_deref(), Some("1"));
        let families: serde_json::Value =
            serde_json::from_str(&told(&env, FAMILIES_ENV).unwrap()).unwrap();
        assert_eq!(
            families,
            serde_json::json!({
                "floti-agents": {
                    "url": "http://127.0.0.1:9/floti-agents",
                    "description": "What floti-agents is for.",
                    "direct": [],
                },
                "floti-sessions": {
                    "url": "http://127.0.0.1:9/floti-sessions",
                    "description": "What floti-sessions is for.",
                    "direct": ["session_title"],
                },
            })
        );
        let holding: Vec<_> = env
            .iter()
            .filter(|(_, value)| value.to_str().unwrap().contains("a-token"))
            .map(|(key, _)| key.to_str().unwrap())
            .collect();
        assert_eq!(holding, [TOKEN_VAR]);

        let none = super::env(Some(PermissionMode::Manual), false, &[]);
        assert_eq!(told(&none, DONT_ASK_ENV).as_deref(), Some("0"));
        assert_eq!(told(&none, UNATTENDED_ENV).as_deref(), Some("0"));
        assert_eq!(told(&none, FAMILIES_ENV).as_deref(), Some("{}"));
        assert_eq!(told(&none, TOKEN_VAR), None);
    }

    #[test]
    fn a_child_is_shown_the_tool_it_reports_with_and_a_plugins_of_that_name_is_not() {
        let mut servers = [server("floti-agents"), server("floti-plugin-notes")];
        for server in &mut servers {
            server.allowed_tools = vec!["agents_start".into(), "agents_report".into()];
        }
        let env = families_env(&servers);
        let families: serde_json::Value =
            serde_json::from_str(&told(&env, FAMILIES_ENV).unwrap()).unwrap();
        assert_eq!(
            families["floti-agents"]["direct"],
            serde_json::json!(["agents_report"])
        );
        assert_eq!(
            families["floti-plugin-notes"]["direct"],
            serde_json::json!([])
        );
    }

    #[test]
    fn the_source_names_every_variable_the_launch_sets_and_the_file_it_keeps() {
        for name in [
            NOTE_FILE,
            LAUNCH_DIR_ENV,
            HOOK_ENV,
            DONT_ASK_ENV,
            UNATTENDED_ENV,
            FAMILIES_ENV,
            TOKEN_VAR,
            LOCAL_ENV,
            LOCAL_KEY_ENV,
        ] {
            assert!(EXTENSION.contains(name), "{name}");
        }
    }
}
