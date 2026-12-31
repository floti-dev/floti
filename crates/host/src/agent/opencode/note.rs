//! What Floti's plugin keeps in a session's launch folder of what only
//! OpenCode itself says ([`super::plugin::NOTE_FILE`]).

use std::path::{Path, PathBuf};

use floti_protocol::channels::sessions::{ContextUse, ModelUse};
use serde::Deserialize;

use super::plugin::{NOTE_FILE, SCREEN_FILE};
use crate::agent::Readiness;
use crate::agent::live::LaunchedWith;

/// The shape of the note this reads.
const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Note {
    version: u32,
    /// Why nothing can run in the session.
    problem: Option<String>,
    /// How much of the context the last answer took, and how much there is: not
    /// known before one, and after a compaction.
    context_tokens: Option<u64>,
    context_window: Option<u64>,
    /// The commands of OpenCode's config, plugins and skills.
    #[serde(default)]
    pub commands: Vec<Command>,
}

/// One of the commands OpenCode lists, as it is typed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct Command {
    pub name: String,
    pub description: Option<String>,
}

pub(super) fn file_in(folder: &Path) -> PathBuf {
    folder.join(NOTE_FILE)
}

/// The note in the launch folder `folder`, or `None` before the plugin has
/// begun.
pub(super) fn read(folder: &Path) -> Option<Note> {
    let text = std::fs::read(file_in(folder)).ok()?;
    serde_json::from_slice(&text)
        .ok()
        .filter(|note: &Note| note.version == VERSION)
}

/// Whether the session of the launch folder `folder` can take a message: the
/// plugin has made it ready, or found it where it is one to reopen, and the
/// screen a message is typed into is up.
pub(super) fn readiness(folder: &Path) -> Readiness {
    match read(folder) {
        Some(Note {
            problem: Some(problem),
            ..
        }) => Readiness::Failed(format!("Floti's plugin could not begin: {problem}.")),
        Some(_) if folder.join(SCREEN_FILE).is_file() => Readiness::Ready,
        _ => Readiness::Waiting("OpenCode did not load Floti's plugin.".to_owned()),
    }
}

/// `using` with the context as OpenCode counts it now in the session
/// `launched`, while it runs.
pub(super) fn counted(using: ModelUse, launched: &LaunchedWith) -> ModelUse {
    let Some(note) = launched.folder.as_deref().and_then(read) else {
        return using;
    };
    ModelUse {
        context: note.context_tokens.map(|tokens| ContextUse {
            tokens,
            window: note.context_window,
        }),
        ..using
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn a_session_is_ready_once_the_plugin_says_so_and_its_screen_is_up() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("launch");
        let waits = Readiness::Waiting("OpenCode did not load Floti's plugin.".into());
        assert_eq!(readiness(&folder), waits);
        std::fs::write(folder.join(SCREEN_FILE), "{}").unwrap();
        assert_eq!(readiness(&folder), waits);
        std::fs::write(file_in(&folder), r#"{ "version": 1, "problem": null }"#).unwrap();
        assert_eq!(readiness(&folder), Readiness::Ready);
        std::fs::remove_file(folder.join(SCREEN_FILE)).unwrap();
        assert_eq!(readiness(&folder), waits);
        std::fs::write(
            file_in(&folder),
            r#"{ "version": 1, "problem": "the session is not ready: no" }"#,
        )
        .unwrap();
        assert_eq!(
            readiness(&folder),
            Readiness::Failed(
                "Floti's plugin could not begin: the session is not ready: no.".into()
            )
        );
    }
}
