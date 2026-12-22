//! One shape for a file edit, whatever its agent records it as
//! ([`FileEdit`]): a unified diff ([`of_unified`]), hunks ([`of_hunks`]), a
//! file's whole content ([`of_content`]), or old and new texts with no line
//! numbers ([`of_texts`]).
//!
//! Each of these gives the whole change and counts it. [`cut`] then brings a
//! call's edits to the bytes a message carries, and leaves the counts.

use floti_protocol::channels::sessions::{DiffHunk, EditChange, FileEdit};

/// How many unchanged lines are kept on each side of a change that has only
/// its texts: as many as a unified diff has.
const CONTEXT_LINES: usize = 3;

/// The edit of `path` that the unified diff `diff` tells, moved to
/// `moved_to` where it was. What stands before its first `@@` line is passed
/// over. `None` where it is no diff.
pub fn of_unified(path: &str, moved_to: Option<&str>, diff: &str) -> Option<FileEdit> {
    let mut hunks: Vec<DiffHunk> = Vec::new();
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@") {
            let (old_start, new_start) = starts(header)?;
            hunks.push(DiffHunk {
                old_start: Some(old_start),
                new_start: Some(new_start),
                lines: Vec::new(),
            });
        } else if let Some(hunk) = hunks.last_mut() {
            hunk.lines.push(line.to_owned());
        }
    }
    if hunks.is_empty() && !diff.trim().is_empty() {
        return None;
    }
    let mut edit = of_hunks(path, hunks)?;
    if let Some(moved_to) = moved_to {
        edit.change = EditChange::Moved;
        edit.moved_to = Some(moved_to.to_owned());
    }
    Some(edit)
}

/// The change of `path` that `hunks` tell. `None` where a line of them is
/// neither kept, added nor removed.
pub fn of_hunks(path: &str, mut hunks: Vec<DiffHunk>) -> Option<FileEdit> {
    for hunk in &mut hunks {
        // "\ No newline at end of file" is about the line before it.
        hunk.lines.retain(|line| !line.starts_with('\\'));
        for line in &mut hunk.lines {
            if line.ends_with('\r') {
                line.pop();
            }
            // An empty line kept, whose space was trimmed.
            if line.is_empty() {
                line.push(' ');
            }
            if !line.starts_with([' ', '+', '-']) {
                return None;
            }
        }
    }
    Some(edit(path, EditChange::Changed, hunks))
}

/// The edit that made `path` hold `content`, or for a deleted file the one
/// that took it away. For a file that was there, what it held before is not
/// known, so only the new lines are told.
pub fn of_content(path: &str, change: EditChange, content: &str) -> FileEdit {
    let deleted = change == EditChange::Deleted;
    let sign = if deleted { '-' } else { '+' };
    let lines: Vec<String> = signed(sign, content.lines()).collect();
    let hunks = if lines.is_empty() {
        Vec::new()
    } else {
        vec![DiffHunk {
            old_start: (change != EditChange::Changed).then_some(u32::from(deleted)),
            new_start: Some(u32::from(!deleted)),
            lines,
        }]
    };
    edit(path, change, hunks)
}

/// The change of `path` that puts a new text in the place of an old one, for
/// each pair of `replaced`, where nothing says at which line.
pub fn of_texts(path: &str, replaced: &[(&str, &str)]) -> FileEdit {
    let hunks = replaced
        .iter()
        .filter_map(|(old, new)| replacement(old, new))
        .collect();
    edit(path, EditChange::Changed, hunks)
}

/// `edits` with at most `most` bytes of lines between them, each cut at a
/// line's end and marked where it was. A file whose lines do not fit leaves
/// what is left to the files after it.
pub fn cut(mut edits: Vec<FileEdit>, most: usize) -> Vec<FileEdit> {
    let mut left = most;
    for edit in &mut edits {
        for hunk in &mut edit.hunks {
            if edit.truncated {
                hunk.lines.clear();
                continue;
            }
            let fit = hunk
                .lines
                .iter()
                .take_while(|line| {
                    // The line and its end.
                    let rest = left.checked_sub(line.len() + 1);
                    left = rest.unwrap_or(left);
                    rest.is_some()
                })
                .count();
            edit.truncated = fit < hunk.lines.len();
            hunk.lines.truncate(fit);
        }
        edit.hunks.retain(|hunk| !hunk.lines.is_empty());
    }
    edits
}

/// The first line's number before and after, from what follows the `@@` that
/// begins a hunk's header: ` -12,4 +12,6 @@ fn main()`.
fn starts(header: &str) -> Option<(u32, u32)> {
    let mut words = header.split_whitespace();
    let mut start = |sign| {
        let range = words.next()?.strip_prefix(sign)?;
        range.split(',').next()?.parse().ok()
    };
    Some((start('-')?, start('+')?))
}

/// The hunk that puts `new` in the place of `old`: the lines they begin and
/// end with alike are kept, and all between is removed and added. `None`
/// where they are the same lines.
fn replacement(old: &str, new: &str) -> Option<DiffHunk> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    if old == new {
        return None;
    }
    let before = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let after = old[before..]
        .iter()
        .rev()
        .zip(new[before..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (old_end, new_end) = (old.len() - after, new.len() - after);
    let kept_after = &old[old_end..old.len().min(old_end + CONTEXT_LINES)];
    let lines = signed(
        ' ',
        old[before.saturating_sub(CONTEXT_LINES)..before]
            .iter()
            .copied(),
    )
    .chain(signed('-', old[before..old_end].iter().copied()))
    .chain(signed('+', new[before..new_end].iter().copied()))
    .chain(signed(' ', kept_after.iter().copied()))
    .collect();
    Some(DiffHunk {
        old_start: None,
        new_start: None,
        lines,
    })
}

fn signed<'a>(
    sign: char,
    lines: impl Iterator<Item = &'a str> + 'a,
) -> impl Iterator<Item = String> + 'a {
    lines.map(move |line| format!("{sign}{line}"))
}

fn edit(path: &str, change: EditChange, hunks: Vec<DiffHunk>) -> FileEdit {
    let count = |sign| {
        let lines = hunks.iter().flat_map(|hunk| &hunk.lines);
        u32::try_from(lines.filter(|line| line.starts_with(sign)).count()).unwrap_or(u32::MAX)
    };
    FileEdit {
        path: path.to_owned(),
        change,
        moved_to: None,
        added: count('+'),
        removed: count('-'),
        hunks,
        truncated: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunk(starts: Option<(u32, u32)>, lines: &[&str]) -> DiffHunk {
        DiffHunk {
            old_start: starts.map(|(old, _)| old),
            new_start: starts.map(|(_, new)| new),
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
        }
    }

    #[test]
    fn a_unified_diff_gives_its_hunks_with_their_line_numbers() {
        // A removed line that begins with "-- " is no file header.
        let diff = "@@ -3,3 +3,2 @@ fn main()\r\n one\r\n--- two\r\n\r\n@@ -9 +8,2 @@\n-old\n+new\n+more\n\\ No newline at end of file\n";
        let edit = of_unified("a b/x.rs", None, diff).unwrap();
        assert_eq!(edit.path, "a b/x.rs");
        assert_eq!(edit.change, EditChange::Changed);
        assert_eq!((edit.added, edit.removed), (2, 2));
        assert_eq!(
            edit.hunks,
            [
                hunk(Some((3, 3)), &[" one", "--- two", " "]),
                hunk(Some((9, 8)), &["-old", "+new", "+more"]),
            ]
        );
        assert!(!edit.truncated);
    }

    #[test]
    fn a_unified_diff_may_have_file_headers_and_a_move_may_have_no_lines() {
        let diff = "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n";
        assert_eq!(
            of_unified("x", None, diff).unwrap().hunks,
            [hunk(Some((1, 1)), &["-a", "+b"])]
        );
        let moved = of_unified("x", Some("y"), "").unwrap();
        assert_eq!(moved.change, EditChange::Moved);
        assert_eq!(moved.moved_to.as_deref(), Some("y"));
        assert_eq!((moved.added, moved.removed), (0, 0));
        assert_eq!(moved.hunks, []);
    }

    #[test]
    fn a_text_that_is_no_diff_gives_no_edit() {
        for text in [
            "just words",
            "@@ somewhere @@\n+a",
            "@@ -1,2 +x @@\n+a",
            "@@ -1 +1 @@\nno sign",
        ] {
            assert_eq!(of_unified("x", None, text), None, "{text:?}");
        }
        assert_eq!(of_hunks("x", vec![hunk(None, &["no sign"])]), None);
    }

    #[test]
    fn a_whole_content_is_all_added_or_all_removed() {
        let added = of_content("x", EditChange::Added, "one\n\ntwo\n");
        assert_eq!((added.added, added.removed), (3, 0));
        assert_eq!(added.hunks, [hunk(Some((0, 1)), &["+one", "+", "+two"])]);
        let deleted = of_content("x", EditChange::Deleted, "one\n");
        assert_eq!((deleted.added, deleted.removed), (0, 1));
        assert_eq!(deleted.hunks, [hunk(Some((1, 0)), &["-one"])]);
        assert_eq!(of_content("x", EditChange::Added, "").hunks, []);
        let written_over = of_content("x", EditChange::Changed, "one");
        assert_eq!(
            written_over.hunks,
            [DiffHunk {
                old_start: None,
                ..hunk(Some((0, 1)), &["+one"])
            }]
        );
    }

    #[test]
    fn two_texts_give_what_differs_with_three_lines_around_it() {
        let edit = of_texts(
            "x",
            &[
                (
                    "1\n2\n3\n4\nold\n5\n6\n7\n8",
                    "1\n2\n3\n4\nnew\nmore\n5\n6\n7\n8",
                ),
                ("same", "same\n"),
                ("a\na", "a"),
                ("", "all"),
            ],
        );
        assert_eq!(edit.change, EditChange::Changed);
        assert_eq!((edit.added, edit.removed), (3, 2));
        assert_eq!(
            edit.hunks,
            [
                hunk(
                    None,
                    &[" 2", " 3", " 4", "-old", "+new", "+more", " 5", " 6", " 7"]
                ),
                hunk(None, &[" a", "-a"]),
                hunk(None, &["+all"]),
            ]
        );
    }

    #[test]
    fn edits_past_the_limit_are_cut_at_a_lines_end_and_keep_their_counts() {
        let first = of_hunks(
            "a",
            vec![
                hunk(Some((1, 1)), &["+aaa", "+bbb"]),
                hunk(Some((9, 9)), &["+c", "+d"]),
                hunk(Some((20, 20)), &["+e"]),
            ],
        )
        .unwrap();
        let second = of_content("b", EditChange::Deleted, "xx");
        let whole = vec![first, second];
        let bytes = 5 + 5 + 3 + 3 + 3 + 4;
        assert_eq!(cut(whole.clone(), bytes), whole);

        // One byte too few for the first file's last line; the second
        // file's does not fit what that leaves either.
        let short = cut(whole.clone(), bytes - 5);
        assert_eq!(
            short[0].hunks,
            [
                hunk(Some((1, 1)), &["+aaa", "+bbb"]),
                hunk(Some((9, 9)), &["+c", "+d"]),
            ]
        );
        assert_eq!((short[0].added, short[0].truncated), (5, true));
        assert_eq!(short[1].hunks, []);
        assert_eq!((short[1].removed, short[1].truncated), (1, true));

        // A line too long for the limit is left out whole, and leaves its
        // place to the next file.
        let long = of_content("long", EditChange::Added, &"é".repeat(50));
        let cut = cut(vec![long, whole[1].clone()], 20);
        assert_eq!((cut[0].hunks.len(), cut[0].truncated), (0, true));
        assert_eq!(cut[1], whole[1]);
    }
}
