//! Floti's Pi extension: one TypeScript file in the floti binary, written
//! into each launch folder and given to Pi with `-e`. Nothing is written into
//! Pi's own folder or the repository.
//!
//! It imports nothing of Pi's, and is told everything by its environment
//! ([`env`]). It runs `floti hook pi` before each tool call and as the session
//! goes on, answers Pi's question about trusting the project, and registers
//! Floti's tool families as MCP servers for the session.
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

use crate::agent::AgentToolServer;
use crate::agent::hook::HookCommand;
use crate::agent_cli::TOKEN_VAR;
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

/// Names the tool families `servers` to the extension. The session's token has
/// a variable of its own, which Pi itself puts in a request's header.
pub fn families_env(servers: &[AgentToolServer]) -> Vec<(OsString, OsString)> {
    let families: serde_json::Map<String, serde_json::Value> = servers
        .iter()
        .map(|server| (server.name.clone(), server.url.clone().into()))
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
        let servers = [server("floti-agents"), server("floti-sessions")];
        let env = super::env(Some(PermissionMode::DontAsk), true, &servers);
        assert_eq!(hook_env(&hook), (HOOK_ENV.into(), "/a b/floti".into()));
        assert_eq!(told(&env, DONT_ASK_ENV).as_deref(), Some("1"));
        assert_eq!(told(&env, UNATTENDED_ENV).as_deref(), Some("1"));
        let families: serde_json::Value =
            serde_json::from_str(&told(&env, FAMILIES_ENV).unwrap()).unwrap();
        assert_eq!(
            families,
            serde_json::json!({
                "floti-agents": "http://127.0.0.1:9/floti-agents",
                "floti-sessions": "http://127.0.0.1:9/floti-sessions",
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
    fn the_source_names_every_variable_the_launch_sets_and_the_file_it_keeps() {
        for name in [
            NOTE_FILE,
            LAUNCH_DIR_ENV,
            HOOK_ENV,
            DONT_ASK_ENV,
            UNATTENDED_ENV,
            FAMILIES_ENV,
            TOKEN_VAR,
        ] {
            assert!(EXTENSION.contains(name), "{name}");
        }
    }
}
