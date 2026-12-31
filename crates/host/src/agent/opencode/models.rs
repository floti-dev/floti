//! OpenCode's models, the user's favorites among them, and whether anyone is
//! signed in to a provider.
//!
//! `opencode models` prints every model a session can name, `provider/model`,
//! one a line, and nothing of the efforts each takes. The one list with those
//! carries the user's keys in plain text, so Floti does not ask for it: it
//! offers the usual efforts, and the plugin, which sees the model inside
//! OpenCode, leaves a model its own where it lacks the one chosen.
//!
//! A run of OpenCode for one of these is given [`asking_env`], so that none of
//! the user's plugins, tool servers and automations start. It may ask a
//! provider the user is signed in to for its models, as OpenCode itself does.
//! Without `--standalone` it would leave OpenCode's shared service running with
//! that config, and the user's own OpenCode would work in it.

use std::ffi::OsString;
use std::path::Path;
use std::time::SystemTime;

use floti_protocol::Knowable;
use floti_protocol::channels::sessions::EffortLevel;
use serde::Deserialize;

use super::super::catalogs::Listing;
use super::{CONFIG_ENV, SignIn, TESTED_VERSIONS, Version};

/// The efforts OpenCode's providers name, lowest first.
const EFFORTS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

/// The arguments that have OpenCode say which providers it is connected to.
/// The answer names no key.
pub const SIGNED_IN_ARGS: [&str; 5] = ["auth", "list", "--format", "json", "--standalone"];

/// The arguments of OpenCode's own sign-in, which asks the user for the key.
pub const SIGN_IN_ARGS: [&str; 2] = ["auth", "login"];

/// The files of its config folder that name providers.
const CONFIG_FILES: [&str; 3] = ["opencode.json", "opencode.jsonc", "config.json"];

pub fn efforts() -> Vec<EffortLevel> {
    EFFORTS.into_iter().map(EffortLevel::new).collect()
}

/// What a run that is only asked something has in its environment.
pub fn asking_env() -> Vec<(OsString, OsString)> {
    [
        (
            CONFIG_ENV,
            r#"{"automations":false,"plugins":["-*","opencode.*","-opencode.config.mcp"]}"#,
        ),
        ("OPENCODE_CONFIG_PROJECT_DISABLE", "1"),
        ("OPENCODE_DISABLE_MODELS_FETCH", "1"),
        ("OPENCODE_DISABLE_AUTOUPDATE", "1"),
    ]
    .map(|(name, value)| (name.into(), value.into()))
    .to_vec()
}

/// Its models, in its order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub models: Vec<String>,
}

impl Listing for Catalog {
    const ARGS: &'static [&'static str] = &["models", "--standalone"];

    /// Nothing for output with a line that names no model.
    fn parse(output: &str) -> Option<Self> {
        let models = output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| {
                let named = !line.contains(char::is_whitespace);
                (named && super::plugin::Model::parse(line).is_some()).then(|| line.to_owned())
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { models })
    }

    /// Version 1 has the command too, and is never run.
    fn listed_by(version: Option<&str>) -> bool {
        version
            .and_then(Version::find_in)
            .is_some_and(|version| version >= TESTED_VERSIONS.min)
    }
}

/// What a list was read beside: nothing tells Floti of a sign-in, so the
/// times and sizes of the files one may change are what say that a list may be
/// another. The database holds the sign-ins and is never opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    config: [Option<SystemTime>; 3],
    database: [Option<(SystemTime, u64)>; 2],
}

impl Stamp {
    pub fn now(config_dir: &Path, database: &Path) -> Self {
        let seen = |path: &Path| {
            let file = std::fs::metadata(path).ok()?;
            Some((file.modified().ok()?, file.len()))
        };
        let mut log = database.as_os_str().to_owned();
        log.push("-wal");
        Self {
            config: CONFIG_FILES.map(|name| seen(&config_dir.join(name)).map(|(at, _)| at)),
            database: [seen(database), seen(Path::new(&log))],
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Picked {
    #[serde(alias = "favorites")]
    favorite: Vec<Favorite>,
}

#[derive(Deserialize)]
struct Favorite {
    #[serde(rename = "providerID")]
    provider: String,
    #[serde(rename = "modelID", alias = "id")]
    model: String,
}

/// The user's favorites among `models`, in their order, by `model.json` in
/// OpenCode's state folder: none where it cannot be read.
pub fn favorites(state_dir: &Path, models: &[String]) -> Vec<String> {
    let picked: Picked = std::fs::read(state_dir.join("model.json"))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    picked
        .favorite
        .into_iter()
        .map(|one| format!("{}/{}", one.provider, one.model))
        .filter(|name| models.contains(name))
        .collect()
}

#[derive(Deserialize)]
struct Provider {
    #[serde(default)]
    connections: Vec<Connection>,
}

#[derive(Deserialize)]
struct Connection {
    status: Option<ConnectionStatus>,
}

#[derive(Deserialize)]
struct ConnectionStatus {
    status: String,
}

/// Whether anyone is signed in, by what OpenCode printed for
/// [`SIGNED_IN_ARGS`]. Its free models and a server of the user's own need no
/// sign-in, so with none Floti cannot tell whether it works.
pub fn signed_in(printed: Option<&str>) -> SignIn {
    let providers: Option<Vec<Provider>> = printed.and_then(|text| serde_json::from_str(text).ok());
    let ran_out = |one: &Connection| {
        let status = one.status.as_ref();
        status.is_some_and(|status| status.status == "needs_auth")
    };
    let (signed_in, signal) = match providers {
        None => (Knowable::Unknown, "opencode auth list gave no list"),
        Some(providers) => {
            let mut connections = providers.iter().flat_map(|one| &one.connections).peekable();
            if connections.peek().is_none() {
                (
                    Knowable::Unknown,
                    "No provider is signed in. OpenCode's free models need none.",
                )
            } else if connections.all(ran_out) {
                (
                    Knowable::Known(false),
                    "Every sign-in ran out. Run opencode auth login in a terminal.",
                )
            } else {
                (
                    Knowable::Known(true),
                    "opencode auth list names a signed-in provider",
                )
            }
        }
    };
    SignIn {
        signed_in,
        signal: signal.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn a_list_is_one_model_a_line_and_anything_else_is_none() {
        let read = |text| Catalog::parse(text).map(|list| list.models);
        assert_eq!(
            read("openai/gpt-demo\r\nopenrouter/anthropic/claude-demo\r\n\n").unwrap(),
            ["openai/gpt-demo", "openrouter/anthropic/claude-demo"]
        );
        assert_eq!(read("").unwrap(), [""; 0]);
        assert_eq!(read("openai/gpt-demo\nError: no database"), None);
    }

    #[test]
    fn only_a_version_floti_runs_is_asked() {
        for (said, asked) in [
            (Some("2.7.0"), true),
            (Some("1.14.20"), false),
            (Some("hello"), false),
            (None, false),
        ] {
            assert_eq!(Catalog::listed_by(said), asked, "{said:?}");
        }
    }

    #[test]
    fn what_a_list_was_read_beside_changes_with_the_config_and_the_database() {
        let dirs = TestDirs::new();
        let database = dirs.home.join("opencode.db");
        let now = || Stamp::now(&dirs.home, &database);
        let mut before = now();
        assert_eq!(before, now());
        for written in ["opencode.jsonc", "opencode.db", "opencode.db-wal"] {
            std::fs::write(dirs.home.join(written), "{}").unwrap();
            assert_ne!(before, now(), "{written}");
            before = now();
        }
        // A write within one tick of the file's clock still grows the log.
        std::fs::write(dirs.home.join("opencode.db-wal"), "{ }").unwrap();
        assert_ne!(before, now());
    }

    #[test]
    fn favorites_are_the_users_that_are_listed() {
        let dirs = TestDirs::new();
        let models = ["a/one".to_owned(), "b/x/two".to_owned()];
        assert!(favorites(&dirs.home, &models).is_empty());
        let picked = r#"{"recent":[],"favorite":[{"providerID":"b","modelID":"x/two"},
            {"providerID":"gone","modelID":"m"},{"providerID":"a","modelID":"one"}]}"#;
        std::fs::write(dirs.home.join("model.json"), picked).unwrap();
        assert_eq!(favorites(&dirs.home, &models), ["b/x/two", "a/one"]);
    }

    #[test]
    fn a_connection_that_has_not_run_out_is_a_sign_in() {
        let env = r#"{"type":"env","name":"A_KEY"}"#;
        let ran_out = r#"{"type":"credential","status":{"status":"needs_auth","message":"m"}}"#;
        let of = |connections: &str| format!(r#"[{{"id":"a","connections":[{connections}]}}]"#);
        for (printed, expected) in [
            (Some(of(env)), Knowable::Known(true)),
            (Some(of(&format!("{ran_out},{env}"))), Knowable::Known(true)),
            (Some(of(ran_out)), Knowable::Known(false)),
            (Some("[]".to_owned()), Knowable::Unknown),
            (Some("Error".to_owned()), Knowable::Unknown),
            (None, Knowable::Unknown),
        ] {
            assert_eq!(
                signed_in(printed.as_deref()).signed_in,
                expected,
                "{printed:?}"
            );
        }
    }
}
