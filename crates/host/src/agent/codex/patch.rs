//! Codex's own patch format, as `apply_patch` is given it, read into the
//! edits it would make.
//!
//! ```text
//! *** Begin Patch
//! *** Add File: notes.txt
//! +a line
//! *** Update File: src/a.rs
//! *** Move to: src/b.rs
//! @@ fn main() {
//!  kept
//! -old
//! +new
//! *** Delete File: old.txt
//! *** End Patch
//! ```
//!
//! It names no line numbers, and of a deleted file nothing but its path.

use floti_protocol::channels::sessions::{DiffHunk, EditChange, FileEdit};

use crate::agent::edits;

/// The edits `patch` makes, in its order, or `None` for one that does not
/// read whole.
pub fn edits(patch: &str) -> Option<Vec<FileEdit>> {
    let mut lines = patch.trim().lines();
    if lines.next()? != "*** Begin Patch" {
        return None;
    }
    let lines: Vec<&str> = lines.collect();
    let (end, lines) = lines.split_last()?;
    if *end != "*** End Patch" {
        return None;
    }
    let mut edits = Vec::new();
    let mut rest = lines;
    while let Some((header, after)) = rest.split_first() {
        let length = after
            .iter()
            .position(|line| is_file_header(line))
            .unwrap_or(after.len());
        let (body, next) = after.split_at(length);
        edits.push(edit(header, body)?);
        rest = next;
    }
    (!edits.is_empty()).then_some(edits)
}

const ADD: &str = "*** Add File: ";
const UPDATE: &str = "*** Update File: ";
const DELETE: &str = "*** Delete File: ";
const MOVE: &str = "*** Move to: ";
const END_OF_FILE: &str = "*** End of File";

fn is_file_header(line: &str) -> bool {
    [ADD, UPDATE, DELETE]
        .iter()
        .any(|header| line.starts_with(header))
}

/// The edit under `header`, whose lines are `body`.
fn edit(header: &str, body: &[&str]) -> Option<FileEdit> {
    if let Some(path) = header.strip_prefix(ADD) {
        let added: Option<Vec<&str>> = body.iter().map(|line| line.strip_prefix('+')).collect();
        // Every line ended, so that a last empty one counts.
        let content: String = added?.iter().flat_map(|line| [*line, "\n"]).collect();
        return Some(edits::of_content(path.trim(), EditChange::Added, &content));
    }
    if let Some(path) = header.strip_prefix(DELETE) {
        return body
            .is_empty()
            .then(|| edits::of_content(path.trim(), EditChange::Deleted, ""));
    }
    let path = header.strip_prefix(UPDATE)?.trim();
    let moved_to = body.first().and_then(|line| line.strip_prefix(MOVE));
    let mut hunks: Vec<DiffHunk> = Vec::new();
    for line in &body[usize::from(moved_to.is_some())..] {
        if *line == END_OF_FILE {
            continue;
        }
        let begins = line.starts_with("@@");
        // The first hunk may stand without its `@@`.
        if begins || hunks.is_empty() {
            hunks.push(DiffHunk {
                old_start: None,
                new_start: None,
                lines: Vec::new(),
            });
        }
        if !begins {
            hunks.last_mut()?.lines.push((*line).to_owned());
        }
    }
    hunks.retain(|hunk| !hunk.lines.is_empty());
    if hunks.is_empty() && moved_to.is_none() {
        return None;
    }
    let mut edit = edits::of_hunks(path, hunks)?;
    if let Some(moved_to) = moved_to {
        edit.change = EditChange::Moved;
        edit.moved_to = Some(moved_to.trim().to_owned());
    }
    Some(edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_of_a_patch_is_an_edit_with_its_lines() {
        let patch = "*** Begin Patch\r\n*** Add File: a b.txt\n+one\n+\n*** Update File: src/a.rs\n*** Move to: src/b.rs\n@@ fn main() {\n kept\n\n-old\n+new\n@@\n+last\n*** End of File\n*** Update File: c.rs\n-x\n+y\n*** Delete File: old.txt\n*** End Patch\n";
        let edits = edits(patch).expect("a patch");
        let told: Vec<_> = edits
            .iter()
            .map(|edit| {
                let lines: Vec<Vec<&str>> = edit
                    .hunks
                    .iter()
                    .map(|hunk| hunk.lines.iter().map(String::as_str).collect())
                    .collect();
                (edit.path.as_str(), edit.change, lines)
            })
            .collect();
        assert_eq!(
            told,
            [
                ("a b.txt", EditChange::Added, vec![vec!["+one", "+"]]),
                (
                    "src/a.rs",
                    EditChange::Moved,
                    vec![vec![" kept", " ", "-old", "+new"], vec!["+last"]]
                ),
                ("c.rs", EditChange::Changed, vec![vec!["-x", "+y"]]),
                ("old.txt", EditChange::Deleted, vec![]),
            ]
        );
        assert_eq!(edits[1].moved_to.as_deref(), Some("src/b.rs"));
        assert_eq!((edits[1].added, edits[1].removed), (2, 1));
    }

    #[test]
    fn a_patch_that_does_not_read_whole_gives_no_edits() {
        for patch in [
            "",
            "*** Begin Patch",
            "*** Begin Patch\n*** End Patch",
            "*** Begin Patch\n*** Add File: a\n+x",
            "*** Begin Patch\n*** Add File: a\nx\n*** End Patch",
            "*** Begin Patch\n*** Delete File: a\n-x\n*** End Patch",
            "*** Begin Patch\n*** Update File: a\n*** End Patch",
            "*** Begin Patch\n*** Update File: a\n@@\n?\n*** End Patch",
            "*** Begin Patch\n*** Rename File: a\n*** End Patch",
            "--- a\n+++ b\n@@ -1 +1 @@\n-x\n+y",
        ] {
            assert_eq!(edits(patch), None, "{patch:?}");
        }
    }
}
