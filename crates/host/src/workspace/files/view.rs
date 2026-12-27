//! One file, as the file view shows it: its text, how its lines end, and how
//! it stands against the last commit.
//!
//! Read-only by construction: the file view is for reading a file next to
//! the session changing it, and a second writer racing an agent's edits
//! would be the one way this surface could do harm.

use std::path::Path;

use floti_protocol::channels::workspace::{FileChangeState, FileView, LineEnding, Millis};

use super::changes::read_file_changes;
use super::paths::relative_slashed;
use crate::agent_config::{mtime_ms, read_opened};
use crate::workspace::reading::{Place, Readable};

/// Past this a file is not read at all: the view says how large it is
/// instead of freezing on a 40 MB log.
pub const FILE_VIEW_MAX_BYTES: u64 = 5 * 1024 * 1024;

/// How the file's lines end; `None` for a file with one line or none.
fn line_endings(text: &str) -> Option<LineEnding> {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    match (crlf, lf) {
        (0, 0) => None,
        (0, _) => Some(LineEnding::Lf),
        (_, 0) => Some(LineEnding::Crlf),
        _ => Some(LineEnding::Mixed),
    }
}

/// How `place`'s file stands against the last commit. One in no known folder
/// is not asked about: git would walk a repository nobody opened.
fn changes_of(place: &Place) -> FileChangeState {
    if place.is_known {
        read_file_changes(&place.path)
    } else {
        FileChangeState::Outside
    }
}

/// The file at `place`, read for the view. One in no known folder is told by
/// its full path.
/// Refused where the file that opens is one [`Readable`] keeps.
pub fn read_file_view(reading: &Readable, place: &Place) -> Result<FileView, String> {
    let absolute: &Path = &place.path;
    let empty = FileView {
        root: place.root.display().to_string(),
        path: absolute.display().to_string(),
        rel_path: if place.is_known {
            relative_slashed(&place.root, absolute)
        } else {
            absolute.display().to_string()
        },
        exists: false,
        size: 0,
        mtime_ms: Millis(0.0),
        binary: false,
        too_large: false,
        content: String::new(),
        eol: None,
        changes: FileChangeState::Unknown {
            reason: "not read".to_owned(),
        },
        error: None,
        read_only: None,
    };

    let Ok(meta) = std::fs::metadata(absolute) else {
        // Gone: deleted by the session, or renamed under the tab. Said, not
        // refused, because the tab outlives the file and has to show
        // something.
        return Ok(FileView {
            changes: changes_of(place),
            ..empty
        });
    };
    if meta.is_dir() {
        return Ok(FileView {
            exists: true,
            error: Some("That is a folder, not a file.".to_owned()),
            ..empty
        });
    }
    // Opening a pipe can wait for ever.
    if !meta.is_file() {
        return Ok(FileView {
            exists: true,
            error: Some("That is not a file.".to_owned()),
            ..empty
        });
    }

    let changes = changes_of(place);
    if meta.len() > FILE_VIEW_MAX_BYTES {
        return Ok(FileView {
            exists: true,
            size: meta.len(),
            mtime_ms: mtime_ms(&meta),
            too_large: true,
            changes,
            ..empty
        });
    }

    let read = read_opened(absolute, reading.open(absolute)?);
    // Line feeds only: a text area turns CRLF into LF in its value, so text
    // handed over with carriage returns would put every offset the editor
    // works out one character further out per line above it. What the file
    // uses is reported in `eol`.
    let (content, eol) = if read.binary {
        (String::new(), None)
    } else {
        (
            read.content.replace("\r\n", "\n"),
            line_endings(&read.content),
        )
    };
    Ok(FileView {
        exists: read.exists,
        size: read.size,
        mtime_ms: read.mtime_ms,
        binary: read.binary,
        content,
        eol,
        changes,
        ..empty
    })
}
