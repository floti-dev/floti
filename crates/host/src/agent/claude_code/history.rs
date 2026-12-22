//! Claude Code's conversations, read from its transcripts and nothing else.
//!
//! A conversation's transcript is `<config>/projects/<folder>/<id>.jsonl`.
//! It is found by scanning every project folder for `<id>.jsonl`, never by
//! deriving the folder name from where it ran: the CLI's naming of that
//! folder is its own business. Reads only; nothing under the config folder
//! is written.
//!
//! `text` and `thinking` blocks are kept whole, a `tool_use` becomes a
//! one-line marker naming the tool, and `tool_result`s are dropped. An
//! unusable line is skipped, not fatal, and rows are de-duplicated by their
//! own `uuid`, because a forked conversation copies its parent's rows.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{DirEntry, ReadDir};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use floti_protocol::channels::sessions::{ArchiveMessage, ArchiveRole};
use serde_json::Value;

use crate::agent::transcript::{parse_instant, session_title_from};
use crate::agent::{Conversation, Transcript};
use crate::{Error, Result};

/// A transcript's conversation as last read, with the size and
/// modification time it was read at.
type Seen = HashMap<PathBuf, (u64, Option<SystemTime>, Conversation)>;

/// The conversations last read under each config folder. A transcript is
/// parsed again only when its size or modification time moved, so listing
/// the conversations costs a directory scan once they have been read.
static SEEN: LazyLock<Mutex<HashMap<PathBuf, Seen>>> = LazyLock::new(Mutex::default);

/// Every conversation with a transcript on disk, most recent first.
pub(super) fn conversations(config_dir: &Path) -> Result<Vec<Conversation>> {
    let files = transcripts(config_dir)?;
    let mut before = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(config_dir)
        .unwrap_or_default();
    let mut now = Seen::with_capacity(files.len());
    for (id, file) in files {
        let Ok(meta) = std::fs::metadata(&file) else {
            continue;
        };
        let stamp = (meta.len(), meta.modified().ok());
        let conversation = match before.remove(&file) {
            Some((len, modified, conversation)) if (len, modified) == stamp => conversation,
            _ => match read(&id, &file) {
                Some((conversation, _)) => conversation,
                None => continue,
            },
        };
        now.insert(file, (stamp.0, stamp.1, conversation));
    }
    let mut found: Vec<Conversation> = now
        .values()
        .map(|(_, _, conversation)| conversation.clone())
        .collect();
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(config_dir.to_path_buf(), now);
    found.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
    Ok(found)
}

/// One conversation's messages, or `None` when no transcript holds it.
pub(super) fn transcript(config_dir: &Path, id: &str) -> Result<Option<Transcript>> {
    let id = id.to_lowercase();
    let Some(file) = find(config_dir, &id)? else {
        return Ok(None);
    };
    Ok(read(&id, &file).map(|(conversation, messages)| Transcript {
        conversation,
        messages,
    }))
}

/// Whether a transcript of conversation `id` is on disk, which is what
/// `claude --resume <id>` needs: the CLI finds it by its id.
pub(super) fn holds(config_dir: &Path, id: &str) -> Result<bool> {
    Ok(find(config_dir, &id.to_lowercase())?.is_some())
}

/// The transcript holding conversation `id` (lower-cased) now. Where the
/// last listing found it, which spares a scan of every project folder for
/// each conversation a pass reads; a scan when it has moved.
fn find(config_dir: &Path, id: &str) -> Result<Option<PathBuf>> {
    let listed = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(config_dir)
        .and_then(|seen| {
            seen.iter()
                .find(|(_, (_, _, conversation))| conversation.id == id)
                .map(|(file, _)| file.clone())
        })
        .filter(|file| file.is_file());
    match listed {
        Some(file) => Ok(Some(file)),
        None => Ok(transcripts(config_dir)?.remove(id)),
    }
}

/// The folder of project folders.
pub(super) fn projects_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("projects")
}

/// Every transcript of conversation `id`: one in each project folder that
/// holds it.
///
/// # Errors
///
/// When none is found and a project folder could not be listed: it may be
/// the one that holds it.
pub(super) fn records(config_dir: &Path, id: &str) -> Result<Vec<PathBuf>> {
    records_listed_by(config_dir, id, list)
}

fn records_listed_by(
    config_dir: &Path,
    id: &str,
    list: impl Fn(&Path) -> io::Result<ReadDir>,
) -> Result<Vec<PathBuf>> {
    let id = id.to_lowercase();
    let mut found = Vec::new();
    let skipped = walk(config_dir, list, |held, file| {
        if held == id {
            found.push(file.path());
        }
    })?;
    match skipped {
        Some(err) if found.is_empty() => Err(err),
        _ => Ok(found),
    }
}

/// Each conversation id with its transcript. Where one id is in two project
/// folders the larger file is kept, the fuller record of the two. A project
/// folder that cannot be listed is skipped.
pub(super) fn transcripts(config_dir: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut found: BTreeMap<String, (PathBuf, u64)> = BTreeMap::new();
    walk(config_dir, list, |id, file| {
        let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        match found.get(&id) {
            Some((_, kept)) if *kept >= size => {}
            _ => {
                found.insert(id, (file.path(), size));
            }
        }
    })?;
    Ok(found
        .into_iter()
        .map(|(id, (path, _))| (id, path))
        .collect())
}

fn list(folder: &Path) -> io::Result<ReadDir> {
    std::fs::read_dir(folder)
}

/// Gives `each` every transcript with its conversation's id. The first
/// failure to list a project folder, which is passed over; one that went
/// meanwhile holds nothing and is no failure.
fn walk(
    config_dir: &Path,
    list: impl Fn(&Path) -> io::Result<ReadDir>,
    mut each: impl FnMut(String, &DirEntry),
) -> Result<Option<Error>> {
    let projects = projects_dir(config_dir);
    let entries = match list(&projects) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(Error::path("list", &projects, source)),
    };
    let mut skipped = None;
    let mut skip = |folder: &Path, source: io::Error| {
        if source.kind() != io::ErrorKind::NotFound {
            skipped.get_or_insert_with(|| Error::path("list", folder, source));
        }
    };
    for project in entries {
        let project = match project.and_then(|entry| Ok((entry.file_type()?, entry.path()))) {
            Ok((kind, path)) if kind.is_dir() => path,
            Ok(_) => continue,
            Err(err) => {
                skip(&projects, err);
                continue;
            }
        };
        let files = match list(&project) {
            Ok(files) => files,
            Err(err) => {
                skip(&project, err);
                continue;
            }
        };
        for file in files {
            let file = match file {
                Ok(file) => file,
                Err(err) => {
                    skip(&project, err);
                    continue;
                }
            };
            let id = file
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(".jsonl"))
                .filter(|stem| is_uuid(stem))
                .map(str::to_lowercase);
            if let Some(id) = id {
                each(id, &file);
            }
        }
    }
    Ok(skipped)
}

fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(group, len)| group.len() == len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A transcript's conversation and messages, or `None` when it cannot be
/// read.
fn read(id: &str, file: &Path) -> Option<(Conversation, Vec<ArchiveMessage>)> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut seen = HashSet::new();
    let mut messages = Vec::new();
    let mut prompts = Vec::new();
    let mut folder = None;
    for line in text.lines().filter(|line| !line.is_empty()) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if folder.is_none() {
            folder = value
                .get("cwd")
                .and_then(Value::as_str)
                .filter(|cwd| !cwd.is_empty())
                .map(str::to_owned);
        }
        let Some(message) = message(&value) else {
            continue;
        };
        if !seen.insert(message.uuid.clone()) {
            continue;
        }
        if message.role == ArchiveRole::User {
            prompts.push(message.text.clone());
        }
        messages.push(message);
    }
    let title = session_title_from(&prompts);
    Some((
        Conversation {
            id: id.to_owned(),
            folder,
            title: title.text,
            title_fallback: title.fallback,
            first_at_ms: messages.iter().map(|message| message.at).min(),
            last_at_ms: messages.iter().map(|message| message.at).max(),
            file: file.to_path_buf(),
        },
        messages,
    ))
}

/// One transcript row that is somebody's turn.
pub(super) struct TurnRow<'a> {
    pub uuid: &'a str,
    pub role: ArchiveRole,
    /// When it was written, in epoch milliseconds.
    pub at: u64,
    pub content: &'a Value,
}

/// A transcript row as somebody's turn, or `None` for every other row:
/// system rows, attachments, the caveats the CLI injects (`isMeta`), and a
/// row with no id or time of its own.
pub(super) fn turn_row(value: &Value) -> Option<TurnRow<'_>> {
    let role = match value.get("type")?.as_str()? {
        "user" => ArchiveRole::User,
        "assistant" => ArchiveRole::Assistant,
        _ => return None,
    };
    if value.get("isMeta").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    row_with(value, role, value.get("message")?.get("content")?)
}

/// A transcript row as `role` giving `content`, or `None` for one with no id
/// or time of its own.
pub(super) fn row_with<'a>(
    value: &'a Value,
    role: ArchiveRole,
    content: &'a Value,
) -> Option<TurnRow<'a>> {
    let uuid = value
        .get("uuid")?
        .as_str()
        .filter(|uuid| !uuid.is_empty())?;
    let at = parse_instant(value.get("timestamp")?.as_str()?)?;
    Some(TurnRow {
        uuid,
        role,
        at,
        content,
    })
}

/// One transcript row as a message somebody said, or `None` for a row that is
/// no turn ([`turn_row`]) and a message with nothing to read.
fn message(value: &Value) -> Option<ArchiveMessage> {
    let row = turn_row(value)?;
    let text = message_text(row.content);
    (!text.is_empty()).then(|| ArchiveMessage {
        uuid: row.uuid.to_owned(),
        role: row.role,
        at: row.at,
        text,
        thinking: row.role == ArchiveRole::Assistant && only_thinking(row.content),
    })
}

/// Whether every block of a message's content that has something to read is
/// thinking: the row Claude Code writes for a thinking block of its own.
fn only_thinking(content: &Value) -> bool {
    let Some(blocks) = content.as_array() else {
        return false;
    };
    let mut kinds = blocks
        .iter()
        .filter(|block| block_text(block).is_some())
        .map(|block| block.get("type").and_then(Value::as_str));
    kinds.next() == Some(Some("thinking")) && kinds.all(|kind| kind == Some("thinking"))
}

/// The readable text of one message's content, blocks joined by blank lines.
pub(super) fn message_text(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.trim().to_owned();
    }
    let Some(blocks) = content.as_array() else {
        return String::new();
    };
    blocks
        .iter()
        .filter_map(block_text)
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_owned()
}

fn block_text(block: &Value) -> Option<String> {
    if let Some(text) = block.as_str() {
        return (!text.is_empty()).then(|| text.to_owned());
    }
    let field = |key: &str| {
        block
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    match block.get("type")?.as_str()? {
        "text" => field("text"),
        "thinking" => field("thinking"),
        "tool_use" => Some(match field("name") {
            Some(name) => format!("[tool: {name}]"),
            None => "[tool]".to_owned(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(kind: &str, content: Value) -> Value {
        json!({
            "type": kind,
            "uuid": "00000000-0000-4000-8000-000000000001",
            "sessionId": "sess",
            "timestamp": "2025-10-09T08:53:20.000Z",
            "message": { "content": content },
        })
    }

    #[test]
    fn a_folder_that_cannot_be_listed_is_an_error_only_where_the_transcript_is_not_found() {
        const ID: &str = "0b9e2f6a-1c1d-4a57-9d2e-5c0f3a7b8d10";
        let dirs = crate::testkit::TestDirs::new();
        let config_dir = dirs.home.join(".claude");
        let folder = |name: &str| projects_dir(&config_dir).join(name);
        for name in ["open", "shut"] {
            std::fs::create_dir_all(folder(name)).unwrap();
        }
        let look = || {
            records_listed_by(&config_dir, ID, |path| {
                if path.ends_with("shut") {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    list(path)
                }
            })
        };
        assert!(look().is_err(), "it may be in the folder not listed");
        assert_eq!(records(&config_dir, ID).unwrap(), Vec::<PathBuf>::new());
        let file = folder("open").join(format!("{ID}.jsonl"));
        std::fs::write(&file, "").unwrap();
        assert_eq!(look().unwrap(), [file]);
    }

    #[test]
    fn user_and_assistant_messages_are_kept_and_nothing_else() {
        assert_eq!(
            message(&row("user", json!("hello"))).map(|m| m.role),
            Some(ArchiveRole::User)
        );
        assert_eq!(
            message(&row("assistant", json!([{ "type": "text", "text": "hi" }]))).map(|m| m.role),
            Some(ArchiveRole::Assistant)
        );
        for kind in [
            "system",
            "attachment",
            "file-history-snapshot",
            "queue-operation",
            "mode",
        ] {
            assert_eq!(message(&row(kind, json!("hello"))), None, "{kind}");
        }
    }

    #[test]
    fn a_row_that_is_not_usable_is_skipped() {
        assert_eq!(message(&json!([])), None);
        assert_eq!(message(&json!({ "type": "user" })), None);
        // No timestamp to read is a row with no place on a time axis.
        assert_eq!(
            message(&json!({
                "type": "user", "uuid": "u", "timestamp": "never",
                "message": { "content": "x" },
            })),
            None
        );
    }

    #[test]
    fn the_caveats_the_cli_injects_around_a_slash_command_are_skipped() {
        let mut caveat = row("user", json!("Caveat: the messages below were generated"));
        caveat["isMeta"] = json!(true);
        assert_eq!(message(&caveat), None);
    }

    #[test]
    fn a_row_that_is_only_thinking_is_marked_as_thinking() {
        let thinking = json!([{
            "type": "thinking",
            "thinking": "Weighing whether the handle leaks.",
            "signature": "EqoBCkgIBxABGAIiQ",
        }]);
        let marked = message(&row("assistant", thinking)).expect("kept");
        assert_eq!(marked.text, "Weighing whether the handle leaks.");
        assert!(marked.thinking);
        // Text, a tool call or a message stored whole is not thinking.
        for content in [
            json!([{ "type": "text", "text": "The tests pass." }]),
            json!([{ "type": "tool_use", "name": "Bash", "input": {} }]),
            json!([
                { "type": "thinking", "thinking": "first" },
                { "type": "text", "text": "then the reply" },
            ]),
            json!("plain"),
        ] {
            assert!(
                !message(&row("assistant", content.clone()))
                    .unwrap()
                    .thinking,
                "{content}"
            );
        }
        assert!(
            !message(&row(
                "user",
                json!([{ "type": "thinking", "thinking": "x" }])
            ))
            .unwrap()
            .thinking
        );
    }

    #[test]
    fn text_and_thinking_are_kept_tools_are_marked_and_their_results_dropped() {
        let content = json!([
            { "type": "text", "text": "first" },
            { "type": "thinking", "thinking": "second" },
            { "type": "tool_use", "name": "Read", "input": { "file": "x".repeat(10_000) } },
            { "type": "tool_result", "content": "y".repeat(10_000) },
            { "type": "image", "source": {} },
        ]);
        assert_eq!(message_text(&content), "first\n\nsecond\n\n[tool: Read]");
    }

    #[test]
    fn a_plain_string_content_is_taken_as_it_is() {
        assert_eq!(message_text(&json!("  just words  ")), "just words");
    }

    #[test]
    fn a_message_nobody_said_anything_in_is_empty_and_not_kept() {
        let results = json!([{ "type": "tool_result", "content": "x" }]);
        assert_eq!(message_text(&results), "");
        assert_eq!(message_text(&Value::Null), "");
        assert_eq!(message(&row("user", results)), None);
    }
}
