//! What Floti's plugin keeps in a session's launch folder of what only
//! OpenCode itself says ([`super::plugin::NOTE_FILE`]).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::plugin::NOTE_FILE;

/// The shape of the note this reads.
const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Note {
    version: u32,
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
