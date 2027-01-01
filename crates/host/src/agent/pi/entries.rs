//! A Pi session file's entries, as History ([`super::history`]) and a live
//! conversation ([`super::live`]) both read them.
//!
//! The file is JSON lines, only ever added to: a header (`session`, with the
//! conversation's id and folder), then entries, each with an `id` and the
//! `parentId` of the one it follows. Going back in a conversation (`/tree`)
//! adds the next entry under an earlier one, so the file is a tree. The
//! conversation is the way from its first entry to the file's last one, as Pi
//! itself opens it, and what is on another way is no longer part of it
//! ([`Branch`]). The entries of a first-version file have no ids, and follow
//! one another.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::{LineAt, joined_texts};
use crate::agent::pictures::{self, Picture};
use crate::agent::transcript::parse_instant;

/// The type of the header's line.
pub(super) const HEADER: &str = "session";

/// What of an entry says where it is in the tree.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    parent_id: Option<String>,
}

/// The way through a session file that is its conversation, as the file was
/// when it was read.
#[derive(Debug, Clone, Default)]
pub(super) struct Branch {
    /// The lines of the entries on another way.
    off: Arc<HashSet<usize>>,
    /// The id of the last entry.
    leaf: Option<String>,
    /// The number of the line after the last one read.
    lines: usize,
}

/// What a line is to a [`Branch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    On,
    Off,
    /// It follows an earlier entry than the last one: another way begins here,
    /// and only the file read again says which entries are on it.
    Elsewhere,
}

impl Branch {
    /// About how much memory it takes beside its own size. What its clones
    /// share counts for the first of them.
    pub fn bytes(&self) -> usize {
        let is_first = Arc::strong_count(&self.off) <= 2;
        let off = if is_first { self.off.len() } else { 0 };
        2 * size_of::<usize>() * off + self.leaf.as_ref().map_or(0, String::len)
    }

    /// Reads `file` for its last entry and the way to it.
    pub fn read(file: &Path) -> io::Result<Self> {
        Self::read_lines(file, LineAt::default()).map(|(branch, _)| branch)
    }

    /// The same of its lines from `from` on alone, where the way comes from an
    /// entry before them. `None` where an entry has no id.
    pub fn read_from(file: &Path, from: LineAt) -> io::Result<Option<Self>> {
        Self::read_lines(file, from).map(|(branch, named)| named.then_some(branch))
    }

    /// The way through the lines from `from` on, and whether each entry there
    /// has an id.
    fn read_lines(file: &Path, from: LineAt) -> io::Result<(Self, bool)> {
        /// An entry's line, and the one it follows by its place in the list.
        struct Node {
            line: usize,
            after: Option<usize>,
        }
        let mut nodes: Vec<Node> = Vec::new();
        let mut by_id: HashMap<String, usize> = HashMap::new();
        let mut leaf = None;
        let mut named = true;
        let is_within = from.start > 0;
        let read = lines::for_each_line_from(file, Encoding::Plain, from, |at, line| {
            let Some(link) = link_of(line).filter(|link| link.kind.as_deref() != Some(HEADER))
            else {
                return ControlFlow::Continue(());
            };
            let last = nodes.len().checked_sub(1);
            let after = match (&link.id, &link.parent_id) {
                (Some(_), None) => None,
                // One whose parent could not be read goes on from what was,
                // unless it may be before the lines read.
                (Some(_), Some(parent)) => {
                    by_id.get(parent).copied().or(last.filter(|_| !is_within))
                }
                (None, _) => last,
            };
            if let Some(id) = &link.id {
                by_id.insert(id.clone(), nodes.len());
            }
            named &= link.id.is_some();
            leaf = link.id;
            nodes.push(Node {
                line: at.number,
                after,
            });
            ControlFlow::Continue(())
        })?;
        let mut off: HashSet<usize> = nodes.iter().map(|node| node.line).collect();
        let mut on = nodes.last();
        while let Some(node) = on {
            off.remove(&node.line);
            on = node.after.map(|after| &nodes[after]);
        }
        let branch = Self {
            off: Arc::new(off),
            leaf,
            lines: from.number + read.lines,
        };
        Ok((branch, named))
    }

    /// Whether line `number` was there when the file was read, and is on
    /// another way.
    pub fn leaves_out(&self, number: usize) -> bool {
        self.off.contains(&number)
    }

    /// Whether line `number` was there when the file was read.
    pub fn reached(&self, number: usize) -> bool {
        number < self.lines
    }

    /// Where `entry`, line `number` of the file, stands. One added since goes
    /// on from the last entry, or is [`Place::Elsewhere`].
    pub fn place(&mut self, number: usize, entry: &Value) -> Place {
        if self.reached(number) {
            return if self.leaves_out(number) {
                Place::Off
            } else {
                Place::On
            };
        }
        let Some(id) = text(entry, "id") else {
            return Place::On;
        };
        if text(entry, "parentId") != self.leaf.as_deref() {
            return Place::Elsewhere;
        }
        self.leaf = Some(id.to_owned());
        Place::On
    }
}

fn link_of(line: &[u8]) -> Option<Link> {
    serde_json::from_slice(line)
        .or_else(|_| serde_json::from_str(&String::from_utf8_lossy(line)))
        .ok()
}

/// The text `entry` has under `key`.
pub(super) fn text<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    entry.get(key)?.as_str()
}

/// When `entry` was recorded, in epoch milliseconds.
pub(super) fn recorded_at(entry: &Value) -> Option<u64> {
    text(entry, "timestamp")
        .and_then(parse_instant)
        .or_else(|| entry.pointer("/message/timestamp")?.as_u64())
}

/// What names `entry`, line `number` of conversation `conversation`'s file,
/// among every conversation's: a fork's entries keep the ids they had.
pub(super) fn name_of(conversation: &str, number: usize, entry: &Value) -> String {
    match text(entry, "id") {
        Some(id) => format!("{conversation}:{id}"),
        None => format!("{conversation}:{number}"),
    }
}

/// The text of a message's `content`, which is that or a list of parts.
pub(super) fn content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => joined_texts(parts),
        _ => String::new(),
    }
}

/// What the person sent in one message.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Sent {
    pub words: String,
    pub pictures: Vec<Picture>,
}

/// What the person sent in the user message whose `content` is on line `at`:
/// a skill as it was called, a file as it was named, and as pictures those Pi
/// took in and those the message begins with the paths of
/// ([`PictureInput::Named`](crate::agent::input::PictureInput)).
pub(super) fn sent(content: &Value, at: LineAt) -> Sent {
    let mut pictures = pictures::recorded_in(content, "/message/content", "/data", at);
    let text = content_text(content);
    let text = as_named(&text);
    let mut rest = as_called(&text).unwrap_or_else(|| text.to_string());
    loop {
        let (line, after) = rest.split_once('\n').unwrap_or((&rest, ""));
        let Some(picture) = pictures::named(line.trim()) else {
            break;
        };
        pictures.push(picture);
        rest = after.to_owned();
    }
    Sent {
        words: rest.trim().to_owned(),
        pictures,
    }
}

/// `text` with a skill's own words, which Pi puts in place of its command,
/// folded back into `/skill:<name>` and what was typed after it.
fn as_called(text: &str) -> Option<String> {
    const END: &str = "\n</skill>";
    let (name, rest) = text
        .strip_prefix("<skill name=\"")?
        .split_once("\" location=\"")?;
    let (_, body) = rest.split_once("\">\n")?;
    let typed = body.match_indices(END).find_map(|(at, _)| {
        let after = &body[at + END.len()..];
        if after.is_empty() {
            Some("")
        } else {
            after.strip_prefix("\n\n")
        }
    })?;
    Some(format!("/skill:{name} {typed}").trim_end().to_owned())
}

/// `text` with each file Pi put before it, for an `@file` on its command
/// line, as `@<path>` again. A picture's is left out: Pi took it in.
fn as_named(text: &str) -> Cow<'_, str> {
    let mut named = String::new();
    let mut rest = text;
    while let Some((path, body, after)) = file_before(rest) {
        if body.starts_with('\n') {
            named.push_str(&format!("@{path}\n"));
        }
        rest = after;
    }
    if rest.len() == text.len() {
        return Cow::Borrowed(text);
    }
    named.push_str(rest);
    Cow::Owned(named)
}

/// The file `text` begins with: its path, what is in it, and what is after it.
fn file_before(text: &str) -> Option<(&str, &str, &str)> {
    let (path, rest) = text.strip_prefix("<file name=\"")?.split_once("\">")?;
    let (body, after) = rest.split_once("</file>")?;
    Some((path, body, after.strip_prefix('\n').unwrap_or(after)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testkit::TestDirs;

    fn entry(id: &str, parent: Option<&str>) -> Value {
        json!({ "type": "message", "id": id, "parentId": parent })
    }

    /// The branch of a file of `lines`, with the file.
    fn branch_of(dirs: &TestDirs, lines: &[String]) -> Branch {
        let file = dirs.root().join("a session.jsonl");
        std::fs::write(&file, lines.join("\n") + "\n").unwrap();
        Branch::read(&file).unwrap()
    }

    fn on(branch: &Branch, lines: usize) -> Vec<usize> {
        (0..lines)
            .filter(|&line| !branch.leaves_out(line))
            .collect()
    }

    #[test]
    fn the_conversation_is_the_way_to_the_last_entry() {
        let dirs = TestDirs::new();
        let header = json!({ "type": "session", "id": "x" }).to_string();
        let lines: Vec<String> = [header]
            .into_iter()
            .chain(
                [
                    entry("a", None),
                    entry("b", Some("a")),
                    entry("c", Some("b")),
                    // Back to the first, and on from there.
                    entry("d", Some("a")),
                    entry("e", Some("d")),
                ]
                .map(|entry| entry.to_string()),
            )
            .collect();
        let mut branch = branch_of(&dirs, &lines);
        assert_eq!(on(&branch, 6), [0, 1, 4, 5]);

        assert_eq!(branch.place(2, &entry("b", Some("a"))), Place::Off);
        assert_eq!(branch.place(6, &entry("f", Some("e"))), Place::On);
        assert_eq!(branch.place(7, &entry("g", Some("f"))), Place::On);
        assert_eq!(branch.place(8, &entry("h", Some("b"))), Place::Elsewhere);
        assert_eq!(branch.place(8, &entry("h", None)), Place::Elsewhere);
    }

    #[test]
    fn an_entry_after_one_that_cannot_be_read_goes_on_from_what_can() {
        let dirs = TestDirs::new();
        let lines = [
            entry("a", None).to_string(),
            "{ torn".to_owned(),
            entry("c", Some("b")).to_string(),
            String::new(),
            json!({ "type": "message" }).to_string(),
        ];
        assert_eq!(on(&branch_of(&dirs, &lines), 5), [0, 1, 2, 3, 4]);
        // The first way is left out where the conversation began again.
        let lines = [entry("a", None), entry("b", None)].map(|entry| entry.to_string());
        assert_eq!(on(&branch_of(&dirs, &lines), 2), [1]);
    }

    #[test]
    fn a_message_reads_as_it_was_sent() {
        let said = |text: &str| sent(&json!(text), LineAt::default()).words;
        let skill = "<skill name=\"ship-it\" location=\"/s/SKILL.md\">\nRun it.\n</skill>";
        assert_eq!(said(skill), "/skill:ship-it");
        assert_eq!(
            said(&format!("{skill}\n\nto main\nnow")),
            "/skill:ship-it to main\nnow"
        );
        // Words that only begin like one are the person's own.
        let own = "<skill name=\"x\"> is how it starts";
        assert_eq!(said(own), own);
        assert_eq!(
            said(
                "<file name=\"/a b/notes.md\">\nlong\n</file>\n<file name=\"/a/c.png\"></file>\nRead it."
            ),
            "@/a b/notes.md\nRead it."
        );
    }

    #[test]
    fn the_pictures_a_message_begins_with_are_its_pictures_and_not_its_words() {
        let dirs = TestDirs::new();
        let paths = ["one.png", "two.webp"].map(|name| dirs.root().join(name));
        let [one, two] = paths.each_ref().map(|path| path.display().to_string());
        let read = |text: String| {
            sent(
                &json!([{ "type": "text", "text": text }]),
                LineAt::default(),
            )
        };
        let both = read(format!("{one}\n{two}\nlook at {one}"));
        assert_eq!(both.words, format!("look at {one}"));
        assert_eq!(both.pictures.len(), 2);
        assert_eq!(both.pictures[1].shown.media_type, "image/webp");
        let alone = read(format!("{one}\n{two}"));
        assert_eq!((alone.words.as_str(), alone.pictures.len()), ("", 2));
    }
}
