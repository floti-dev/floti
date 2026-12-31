//! Floti's OpenCode plugin: TypeScript in the floti binary, written as a
//! folder of its own into each launch folder and named in the launch's inline
//! config. Nothing is written into OpenCode's folders or the repository.
//!
//! It is told everything by the options beside its name ([`Options`]). It
//! makes the launch's session, marks it so that no other OpenCode takes up its
//! turns, and has its messages go to the model chosen in Floti. It keeps
//! [`NOTE_FILE`] in the launch folder, written whole and renamed: `version`
//! (1), `sessionId` and `problem`, which is `null` once the session is ready
//! and a reason while nothing can run; and what only OpenCode knows of the
//! session on screen, its context and its commands.
//!
//! It puts what OpenCode asks its permissions for to `floti hook opencode`
//! ([`super::hook`]), whose program it finds in [`HOOK_ENV`].

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{Error, Result};

/// The plugin's folder in a launch folder.
const FOLDER: &str = "opencode-plugin";

/// Its source, which OpenCode loads as `index.ts` of a plugin named by its
/// folder.
pub const PLUGIN: &str = include_str!("index.ts");

/// The source of its part in the screen, loaded as `tui.ts` of the same folder.
const SCREEN: &str = include_str!("tui.ts");

/// The variable that names the floti whose `hook` the plugin runs.
pub const HOOK_ENV: &str = "FLOTI_OPENCODE_HOOK";

/// What the plugin keeps in the launch folder.
pub const NOTE_FILE: &str = "opencode.json";

/// The session on screen, which the plugin's part there keeps in the launch
/// folder once the screen is up.
pub const SCREEN_FILE: &str = "screen.json";

/// A model as OpenCode names one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Model {
    #[serde(rename = "providerID")]
    pub provider: String,
    pub id: String,
}

impl Model {
    /// `text` as `<provider>/<model>`. A model's own name may have slashes in
    /// it.
    pub fn parse(text: &str) -> Option<Self> {
        let (provider, id) = text.split_once('/')?;
        (!provider.is_empty() && !id.is_empty()).then(|| Self {
            provider: provider.to_owned(),
            id: id.to_owned(),
        })
    }
}

/// What the plugin is told of a launch.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Options<'a> {
    /// The launch folder.
    pub folder: &'a Path,
    #[serde(rename = "sessionID")]
    pub session: &'a str,
    /// Whether the session was there before, so that it is not made.
    pub reopened: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<&'a Model>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<&'a str>,
    /// Floti's own tool servers, which the first message waits for.
    pub servers: Vec<&'a str>,
}

/// Writes the plugin into the launch folder `folder`, and answers its own
/// folder there.
///
/// # Errors
///
/// It cannot be written.
pub fn write(folder: &Path) -> Result<PathBuf> {
    let own = folder.join(FOLDER);
    std::fs::create_dir(&own).map_err(|source| Error::path("create", &own, source))?;
    for (name, source) in [("index.ts", PLUGIN), ("tui.ts", SCREEN)] {
        let file = own.join(name);
        std::fs::write(&file, source).map_err(|source| Error::path("write", &file, source))?;
    }
    Ok(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_names_the_files_the_host_does() {
        let line = format!("const NOTE_FILE = '{NOTE_FILE}'");
        assert!(PLUGIN.contains(&line), "{line}");
    }

    #[test]
    fn the_two_parts_agree_on_the_file_between_them_and_on_the_hooks_variable() {
        let line = format!("const SCREEN_FILE = '{SCREEN_FILE}'");
        assert!(PLUGIN.contains(&line) && SCREEN.contains(&line));
        assert!(PLUGIN.contains(&format!("process.env.{HOOK_ENV}")));
    }

    #[test]
    fn a_model_is_a_provider_and_all_that_follows_it() {
        assert!(Model::parse("a/b/c").is_some());
        for named in ["", "a", "/b", "a/"] {
            assert!(Model::parse(named).is_none(), "{named}");
        }
    }
}
