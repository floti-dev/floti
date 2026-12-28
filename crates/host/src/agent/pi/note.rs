//! What Floti's extension keeps in a session's launch folder of what only Pi
//! itself says ([`super::extension::NOTE_FILE`]).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::extension::NOTE_FILE;

/// The shape of the note this reads.
const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Note {
    version: u32,
    /// `None` where Pi does not know: until its next answer after a
    /// compaction.
    pub context_tokens: Option<u64>,
    pub context_window: Option<u64>,
    #[serde(default)]
    pub commands: Vec<Command>,
}

/// One of the commands Pi lists: an extension's, a prompt template's or a
/// skill's, as it is typed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct Command {
    pub name: String,
    pub description: Option<String>,
}

pub(super) fn file_in(folder: &Path) -> PathBuf {
    folder.join(NOTE_FILE)
}

/// The note in the launch folder `folder`, or `None` before Pi has started.
pub(super) fn read(folder: &Path) -> Option<Note> {
    let text = std::fs::read(file_in(folder)).ok()?;
    serde_json::from_slice(&text)
        .ok()
        .filter(|note: &Note| note.version == VERSION)
}
