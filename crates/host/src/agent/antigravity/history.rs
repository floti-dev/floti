//! Antigravity's conversations, read from agy's transcripts and nothing
//! else.
//!
//! A conversation's transcript is
//! `<state root>/brain/<id>/.system_generated/logs/transcript_full.jsonl`,
//! the file agy's hook names as `transcriptPath`. It is found by its id,
//! which agy picks (a UUID). A resume grows the same file in place, so one
//! file holds every run of a conversation. agy also keeps
//! `transcript.jsonl` beside it (the same steps with each tool call's
//! arguments as encoded strings) and `conversations/<id>.db`, a SQLite store;
//! neither is read, and nothing under the state root is ever written.
//!
//! Each line is one step: `step_index`, `source` (`USER_EXPLICIT`, `MODEL`,
//! `SYSTEM`), `type`, `status` (`DONE`, `ERROR`, or `CANCELED` for a turn
//! that was interrupted, with what was said before it stopped),
//! `created_at` and `content`, and for a model's step `tool_calls`, each
//! `{name, args}` with its arguments decoded. A prompt is a `USER_INPUT`
//! step; an answer is a `PLANNER_RESPONSE`'s content, and each of its tool
//! calls becomes a one-line marker naming the tool. A tool's output
//! (`GENERIC`) and agy's own messages (`SYSTEM_MESSAGE`) are nobody's turn.
//!
//! agy's transcript records no folder, so a conversation read here has
//! none: the History pass takes the folder Floti launched it in
//! ([`crate::history::index_history`]).
//!
//! Reads are bounded: lines are streamed and never held whole, a line past
//! [`lines::MAX_LINE`] is passed over, and only lines that end are read, so
//! a tail agy is still writing is read on a later pass. A record that is not
//! a step is skipped, and a pass names how many in the host's log; a
//! transcript that cannot be read is skipped with the reason, and read again
//! once it changes.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use floti_protocol::channels::sessions::{ArchiveMessage, ArchiveRole};
use serde_json::Value;

use crate::agent::codex::lines::{self, Encoding};
use crate::agent::transcript::{parse_instant, session_title_from};
use crate::agent::{Conversation, Transcript};
use crate::{Error, Result};

/// A transcript's conversation as last read, with the size and modification
/// time it was read at; `None` for one that could not be read, so it is not
/// read again, nor its reason logged again, until it changes.
type Seen = HashMap<PathBuf, (u64, Option<SystemTime>, Option<Conversation>)>;

/// The conversations last read under each state root.
static SEEN: LazyLock<Mutex<HashMap<PathBuf, Seen>>> = LazyLock::new(Mutex::default);

/// Whether `text` is a conversation id as agy writes one: a UUID.
pub fn is_conversation_id(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(group, len)| group.len() == len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The transcript of conversation `id` under the state root.
pub fn transcript_file(state_dir: &Path, id: &str) -> PathBuf {
    state_dir
        .join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl")
}

/// agy's own store of conversation `id`, which `--conversation` may reopen
/// from. Never opened.
fn conversation_store(state_dir: &Path, id: &str) -> PathBuf {
    state_dir.join("conversations").join(format!("{id}.db"))
}

/// Every conversation with a transcript on disk, most recent first.
pub(super) fn conversations(state_dir: &Path) -> Result<Vec<Conversation>> {
    let files = transcripts(state_dir)?;
    let mut before = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(state_dir)
        .unwrap_or_default();
    let mut now = Seen::with_capacity(files.len());
    for (id, file) in files {
        let Ok(meta) = std::fs::metadata(&file) else {
            continue;
        };
        let stamp = (meta.len(), meta.modified().ok());
        let conversation = match before.remove(&file) {
            Some((len, modified, conversation)) if (len, modified) == stamp => conversation,
            _ => read(&id, &file).map(|(conversation, _)| conversation),
        };
        now.insert(file, (stamp.0, stamp.1, conversation));
    }
    let mut found: Vec<Conversation> = now
        .values()
        .filter_map(|(_, _, conversation)| conversation.clone())
        .collect();
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(state_dir.to_path_buf(), now);
    found.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
    Ok(found)
}

/// One conversation's messages, or `None` when no transcript holds it or it
/// cannot be read.
pub(super) fn transcript(state_dir: &Path, id: &str) -> Result<Option<Transcript>> {
    let id = id.to_lowercase();
    if !is_conversation_id(&id) {
        return Ok(None);
    }
    let file = transcript_file(state_dir, &id);
    if !file.is_file() {
        return Ok(None);
    }
    Ok(read(&id, &file).map(|(conversation, messages)| Transcript {
        conversation,
        messages,
    }))
}

/// Whether agy holds conversation `id`: its transcript, or its own store,
/// is there. That is all `agy --conversation <id>` needs, as agy finds it by
/// its id.
pub(super) fn holds(state_dir: &Path, id: &str) -> Result<bool> {
    let id = id.to_lowercase();
    Ok(is_conversation_id(&id)
        && (transcript_file(state_dir, &id).is_file()
            || conversation_store(state_dir, &id).is_file()))
}

/// Each conversation id under `brain/` with its transcript, where it has
/// one. A link is never followed.
fn transcripts(state_dir: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let brain = state_dir.join("brain");
    let entries = match std::fs::read_dir(&brain) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(source) => return Err(Error::path("list", &brain, source)),
    };
    Ok(entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.to_lowercase();
            if !is_conversation_id(&id) {
                return None;
            }
            let file = transcript_file(state_dir, &id);
            let kind = std::fs::symlink_metadata(&file).ok()?.file_type();
            kind.is_file().then_some((id, file))
        })
        .collect())
}

/// A transcript's conversation and messages, or `None` when it cannot be
/// read, with the reason in the host's log.
fn read(id: &str, file: &Path) -> Option<(Conversation, Vec<ArchiveMessage>)> {
    let mut messages = Vec::new();
    let mut skipped = 0usize;
    let streamed = lines::for_each_line(file, Encoding::Plain, |at, bytes| {
        let text = String::from_utf8_lossy(bytes);
        if text.trim().is_empty() {
            return;
        }
        match serde_json::from_str::<Value>(&text) {
            Ok(step) if step.is_object() => messages.extend(step_messages(id, at, &step)),
            _ => skipped += 1,
        }
    });
    if let Err(err) = streamed {
        crate::log_line!(
            "floti host: Antigravity conversation {id} was skipped: its transcript {} could not be read: {err}",
            file.display()
        );
        return None;
    }
    if skipped > 0 {
        crate::log_line!(
            "floti host: Antigravity conversation {id}: {skipped} line(s) of its transcript {} were skipped: not a step agy writes",
            file.display()
        );
    }
    let prompts: Vec<String> = messages
        .iter()
        .filter(|message| message.role == ArchiveRole::User)
        .map(|message| message.text.clone())
        .collect();
    let title = session_title_from(&prompts);
    Some((
        Conversation {
            id: id.to_owned(),
            folder: None,
            title: title.text,
            title_fallback: title.fallback,
            first_at_ms: messages.iter().map(|message| message.at).min(),
            last_at_ms: messages.iter().map(|message| message.at).max(),
            file: file.to_path_buf(),
        },
        messages,
    ))
}

/// What one step said, if it is a turn somebody took: a prompt, or an
/// answer and a marker for each tool it called. `at` is the line's place in
/// the file, which names its messages, since the file only grows.
fn step_messages(id: &str, at: usize, step: &Value) -> Vec<ArchiveMessage> {
    let field = |key: &str| step.get(key).and_then(Value::as_str);
    let Some(when) = field("created_at").and_then(parse_instant) else {
        return Vec::new();
    };
    let content = field("content").map(str::trim).unwrap_or_default();
    let message = |uuid: String, role: ArchiveRole, text: String| ArchiveMessage {
        uuid,
        role,
        at: when,
        text,
        thinking: false,
    };
    match field("type") {
        Some("USER_INPUT") if !content.is_empty() => vec![message(
            format!("{id}:{at}"),
            ArchiveRole::User,
            content.to_owned(),
        )],
        Some("PLANNER_RESPONSE") => {
            let mut said = Vec::new();
            if !content.is_empty() {
                said.push(message(
                    format!("{id}:{at}"),
                    ArchiveRole::Assistant,
                    content.to_owned(),
                ));
            }
            let calls = step.get("tool_calls").and_then(Value::as_array);
            for (n, call) in calls.into_iter().flatten().enumerate() {
                if let Some(tool) = tool_name(call) {
                    said.push(message(
                        format!("{id}:{at}.{n}"),
                        ArchiveRole::Assistant,
                        format!("[tool: {tool}]"),
                    ));
                }
            }
            said
        }
        _ => Vec::new(),
    }
}

/// What a tool call is called: its name, and for an MCP tool the server and
/// tool it reached.
fn tool_name(call: &Value) -> Option<String> {
    let name = call.get("name")?.as_str()?;
    let args = call.get("args");
    let arg = |key: &str| args.and_then(|args| args.get(key)?.as_str());
    Some(match (name, arg("ServerName"), arg("ToolName")) {
        ("call_mcp_tool", Some(server), Some(tool)) => format!("{server}/{tool}"),
        _ => name.to_owned(),
    })
}

#[cfg(test)]
mod tests;
