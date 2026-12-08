//! Codex's conversations, read from its rollouts and nothing else.
//!
//! A conversation's rollout is
//! `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<local start>-<id>.jsonl`. It is
//! found by scanning those folders for a file ending in its id, never from
//! the `transcript_path` a hook is given, which on a resume is the same file
//! spelled with `\\?\` in front. A resume appends to the conversation's own
//! rollout, so one file holds every run of it. Reads only; nothing under
//! the config folder is written.
//!
//! Each line is `{"timestamp", "type", "payload"}`. The first is
//! `session_meta`, which names the conversation and the folder it ran in;
//! the rest are `response_item`s (what the model was given and said),
//! `event_msg`s (what the TUI showed) and `turn_context`s. A prompt is the
//! `user_message` the TUI showed: the `user` items around it also carry the
//! context Codex gives the model (its environment, `AGENTS.md`), which
//! nobody typed. An answer is an `assistant` message item, a reasoning
//! summary is thinking, and a tool call becomes a one-line marker naming the
//! tool, its output dropped. A `compacted` line, Codex's summary of the
//! conversation so far when it compacts its context, is Codex's and not
//! anybody's turn, and the items before it stay in the file, so the whole
//! conversation reads as it went. An unusable line is skipped, not fatal.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use floti_protocol::channels::sessions::{ArchiveMessage, ArchiveRole};
use serde_json::Value;

use crate::agent::transcript::{parse_instant, session_title_from};
use crate::agent::{Conversation, Transcript};
use crate::{Error, Result};

/// A rollout's conversation as last read, with the size and modification
/// time it was read at.
type Seen = HashMap<PathBuf, (u64, Option<SystemTime>, Conversation)>;

/// The conversations last read under each sessions folder. A rollout is
/// parsed again only when its size or modification time moved, so listing
/// the conversations costs a scan of the folders once they have been read.
static SEEN: LazyLock<Mutex<HashMap<PathBuf, Seen>>> = LazyLock::new(Mutex::default);

/// How deep rollouts sit under the sessions folder: year, month, day.
const DEPTH: usize = 3;

/// Whether `text` is a conversation id as Codex writes one: a UUID.
pub fn is_conversation_id(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(group, len)| group.len() == len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The conversation id a rollout's file name ends in, lower-cased, or
/// `None` for a file that is not a rollout.
pub fn rollout_id(file_name: &str) -> Option<String> {
    let stem = file_name.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    is_conversation_id(id).then(|| id.to_lowercase())
}

/// Every conversation with a rollout on disk, most recent first.
pub(super) fn conversations(sessions_dir: &Path) -> Result<Vec<Conversation>> {
    let files = rollouts(sessions_dir)?;
    let mut before = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(sessions_dir)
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
        .insert(sessions_dir.to_path_buf(), now);
    found.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
    Ok(found)
}

/// One conversation's messages, or `None` when no rollout holds it.
pub(super) fn transcript(sessions_dir: &Path, id: &str) -> Result<Option<Transcript>> {
    let id = id.to_lowercase();
    // Where the last listing found it, which spares a scan of every day's
    // folder for each conversation a pass reads; a scan when it has moved.
    let listed = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(sessions_dir)
        .and_then(|seen| {
            seen.iter()
                .find(|(_, (_, _, conversation))| conversation.id == id)
                .map(|(file, _)| file.clone())
        })
        .filter(|file| file.is_file());
    let file = match listed {
        Some(file) => file,
        None => match rollouts(sessions_dir)?.remove(&id) {
            Some(file) => file,
            None => return Ok(None),
        },
    };
    Ok(read(&id, &file).map(|(conversation, messages)| Transcript {
        conversation,
        messages,
    }))
}

/// Each conversation id with its rollout. Where one id names two rollouts
/// the larger is kept, the fuller record of the two. Folders are walked
/// only to the day's, and a link is never followed.
fn rollouts(sessions_dir: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut found: BTreeMap<String, (PathBuf, u64)> = BTreeMap::new();
    let mut folders = vec![(sessions_dir.to_path_buf(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(err) if depth == 0 && err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BTreeMap::new());
            }
            Err(source) if depth == 0 => return Err(Error::path("list", &folder, source)),
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if depth < DEPTH {
                    folders.push((entry.path(), depth + 1));
                }
                continue;
            }
            if depth != DEPTH || !kind.is_file() {
                continue;
            }
            let Some(id) = entry.file_name().to_str().and_then(rollout_id) else {
                continue;
            };
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            match found.get(&id) {
                Some((_, kept)) if *kept >= size => {}
                _ => {
                    found.insert(id, (entry.path(), size));
                }
            }
        }
    }
    Ok(found
        .into_iter()
        .map(|(id, (path, _))| (id, path))
        .collect())
}

/// A rollout's conversation and messages, or `None` when it cannot be read.
///
/// Only its complete lines are read: Codex appends as the conversation goes,
/// so the last line may be half written, even mid-character, and is read on
/// a later pass once it ends.
fn read(id: &str, file: &Path) -> Option<(Conversation, Vec<ArchiveMessage>)> {
    let bytes = std::fs::read(file).ok()?;
    let complete = bytes
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(&[][..], |end| &bytes[..=end]);
    let text = String::from_utf8_lossy(complete);
    let lines: Vec<(usize, Value)> = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .filter_map(|(at, line)| Some((at, serde_json::from_str::<Value>(line).ok()?)))
        .collect();
    let folder = lines.iter().find_map(|(_, line)| {
        (kind(line) == Some("session_meta"))
            .then(|| line.get("payload")?.get("cwd")?.as_str())
            .flatten()
            .filter(|cwd| !cwd.is_empty())
            .map(str::to_owned)
    });
    // A rollout that shows no prompt as the TUI did takes them from what
    // the model was given, past the context Codex adds itself.
    let shown_prompts = lines.iter().any(|(_, line)| shown_prompt(line).is_some());
    let mut messages = Vec::new();
    let mut prompts = Vec::new();
    for (at, line) in &lines {
        let Some(message) = message(id, *at, line, shown_prompts) else {
            continue;
        };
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

fn kind(line: &Value) -> Option<&str> {
    line.get("type")?.as_str()
}

/// What a line said, if it is a turn somebody took: a prompt, an answer,
/// a reasoning summary or a tool call. `at` is its place in the file, which
/// names the message, since the file only grows. `shown_prompts` says
/// prompts are read from the TUI's `user_message`s.
fn message(id: &str, at: usize, line: &Value, shown_prompts: bool) -> Option<ArchiveMessage> {
    let payload = line.get("payload")?;
    let (role, text, thinking) = match kind(line)? {
        "event_msg" if shown_prompts => (ArchiveRole::User, shown_prompt(line)?, false),
        "response_item" => item(payload, shown_prompts)?,
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some(ArchiveMessage {
        uuid: format!("{id}:{at}"),
        role,
        at: parse_instant(line.get("timestamp")?.as_str()?)?,
        text: text.to_owned(),
        thinking,
    })
}

/// A prompt as the TUI showed it: an `event_msg` of type `user_message`.
fn shown_prompt(line: &Value) -> Option<String> {
    if kind(line) != Some("event_msg") {
        return None;
    }
    let payload = line.get("payload")?;
    (payload.get("type")?.as_str()? == "user_message")
        .then(|| payload.get("message")?.as_str().map(str::to_owned))
        .flatten()
}

/// One `response_item`'s role, text and whether it is thinking, or `None`
/// for one that is nobody's turn.
fn item(payload: &Value, shown_prompts: bool) -> Option<(ArchiveRole, String, bool)> {
    let field = |key: &str| payload.get(key).and_then(Value::as_str);
    match field("type")? {
        "message" => match field("role")? {
            "assistant" => Some((ArchiveRole::Assistant, content_text(payload)?, false)),
            "user" if !shown_prompts => {
                let text = content_text(payload)?;
                (!is_context(&text)).then_some((ArchiveRole::User, text, false))
            }
            _ => None,
        },
        "reasoning" => {
            let summary = payload.get("summary")?.as_array()?;
            let text = summary
                .iter()
                .filter_map(|part| part.get("text")?.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            Some((ArchiveRole::Assistant, text, true))
        }
        "function_call" | "custom_tool_call" => Some((
            ArchiveRole::Assistant,
            format!("[tool: {}]", field("name").unwrap_or("tool")),
            false,
        )),
        "local_shell_call" => Some((ArchiveRole::Assistant, "[tool: shell]".to_owned(), false)),
        "web_search_call" => Some((
            ArchiveRole::Assistant,
            "[tool: web_search]".to_owned(),
            false,
        )),
        _ => None,
    }
}

/// A message item's text parts, joined by blank lines.
fn content_text(payload: &Value) -> Option<String> {
    let parts = payload.get("content")?.as_array()?;
    Some(
        parts
            .iter()
            .filter(|part| {
                matches!(
                    part.get("type").and_then(Value::as_str),
                    Some("input_text" | "output_text" | "text")
                )
            })
            .filter_map(|part| part.get("text")?.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

/// Whether a `user` item's text is context Codex gave the model rather than
/// a prompt: a block in one tag of its own (`<environment_context>`), or the
/// instructions it read (`# AGENTS.md instructions for <folder>`).
fn is_context(text: &str) -> bool {
    let text = text.trim();
    if text.starts_with("# AGENTS.md instructions") {
        return true;
    }
    let Some(rest) = text.strip_prefix('<') else {
        return false;
    };
    let tag: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    !tag.is_empty() && text.ends_with(&format!("</{tag}>"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ID: &str = "01a252c7-407f-79d2-bbd6-00df68bca478";

    fn line(kind: &str, payload: Value) -> Value {
        json!({ "timestamp": "2026-12-07T23:12:01.250Z", "type": kind, "payload": payload })
    }

    fn said(value: &Value, shown_prompts: bool) -> Option<(ArchiveRole, String, bool)> {
        message(ID, 4, value, shown_prompts).map(|m| (m.role, m.text, m.thinking))
    }

    #[test]
    fn a_rollout_is_read_up_to_its_last_complete_line_while_one_is_being_written() {
        let dirs = crate::testkit::TestDirs::new();
        let file = dirs
            .folder("sessions")
            .join(format!("rollout-2026-12-07T16-11-59-{ID}.jsonl"));
        let meta = line(
            "session_meta",
            json!({ "id": ID, "cwd": "/work/alpha", "timestamp": "2026-12-07T23:11:59.000Z" }),
        );
        let prompt = line(
            "event_msg",
            json!({ "type": "user_message", "message": "fix it" }),
        );
        let answer = line(
            "response_item",
            json!({ "type": "message", "role": "assistant",
                    "content": [{ "type": "output_text", "text": "Fixed \u{2026} mostly." }] }),
        );
        let mut written = format!("{meta}\n{prompt}\n").into_bytes();
        let whole = format!("{answer}\n").into_bytes();
        // Cut inside the ellipsis's three bytes, as a write caught partway.
        let cut = whole
            .windows(3)
            .position(|bytes| bytes == "\u{2026}".as_bytes())
            .unwrap()
            + 2;
        written.extend_from_slice(&whole[..cut]);
        std::fs::write(&file, &written).unwrap();

        let (conversation, messages) = read(ID, &file).expect("its complete lines are read");
        assert_eq!(conversation.folder.as_deref(), Some("/work/alpha"));
        let texts: Vec<_> = messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["fix it"]);

        // Once the line ends, the next read has it.
        written.extend_from_slice(&whole[cut..]);
        std::fs::write(&file, &written).unwrap();
        let (_, messages) = read(ID, &file).unwrap();
        let texts: Vec<_> = messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["fix it", "Fixed \u{2026} mostly."]);
    }

    #[test]
    fn a_rollouts_file_name_names_its_conversation() {
        assert_eq!(
            rollout_id(&format!("rollout-2026-12-07T16-11-59-{ID}.jsonl")).as_deref(),
            Some(ID)
        );
        assert_eq!(
            rollout_id(&format!(
                "rollout-2026-12-07T16-11-59-{}.jsonl",
                ID.to_uppercase()
            ))
            .as_deref(),
            Some(ID)
        );
        assert_eq!(rollout_id(&format!("{ID}.jsonl")), None);
        assert_eq!(rollout_id("rollout-2026-12-07T16-11-59-x.jsonl"), None);
        assert_eq!(rollout_id(&format!("rollout-{ID}.jsonl.bak")), None);
    }

    #[test]
    fn a_prompt_is_what_the_tui_showed_and_an_answer_the_assistants_message() {
        let prompt = line(
            "event_msg",
            json!({ "type": "user_message", "message": "fix it" }),
        );
        assert_eq!(
            said(&prompt, true),
            Some((ArchiveRole::User, "fix it".to_owned(), false))
        );
        // The same prompt as the model was given is not read twice.
        let given = line(
            "response_item",
            json!({ "type": "message", "role": "user",
                    "content": [{ "type": "input_text", "text": "fix it" }] }),
        );
        assert_eq!(said(&given, true), None);
        let answer = line(
            "response_item",
            json!({ "type": "message", "role": "assistant",
                    "content": [{ "type": "output_text", "text": "Fixed." }] }),
        );
        assert_eq!(
            said(&answer, true),
            Some((ArchiveRole::Assistant, "Fixed.".to_owned(), false))
        );
        // What the TUI showed of the answer is the same answer.
        let shown = line(
            "event_msg",
            json!({ "type": "agent_message", "message": "Fixed." }),
        );
        assert_eq!(said(&shown, true), None);
    }

    #[test]
    fn reasoning_is_thinking_and_a_tool_call_a_marker_with_its_output_dropped() {
        let reasoning = line(
            "response_item",
            json!({ "type": "reasoning", "encrypted_content": "gAAA",
                    "summary": [{ "type": "summary_text", "text": "Checking the build." }] }),
        );
        assert_eq!(
            said(&reasoning, true),
            Some((
                ArchiveRole::Assistant,
                "Checking the build.".to_owned(),
                true
            ))
        );
        let call = line(
            "response_item",
            json!({ "type": "function_call", "name": "shell_command",
                    "arguments": "{\"command\":\"cargo build\"}", "call_id": "c1" }),
        );
        assert_eq!(
            said(&call, true),
            Some((
                ArchiveRole::Assistant,
                "[tool: shell_command]".to_owned(),
                false
            ))
        );
        let patch = line(
            "response_item",
            json!({ "type": "custom_tool_call", "name": "apply_patch", "input": "*** Begin Patch" }),
        );
        assert_eq!(
            said(&patch, true).map(|(_, text, _)| text).as_deref(),
            Some("[tool: apply_patch]")
        );
        for output in [
            json!({ "type": "function_call_output", "call_id": "c1", "output": "ok" }),
            json!({ "type": "custom_tool_call_output", "call_id": "c2", "output": "ok" }),
        ] {
            assert_eq!(said(&line("response_item", output), true), None);
        }
    }

    #[test]
    fn what_is_nobodys_turn_is_skipped() {
        for value in [
            line("session_meta", json!({ "id": ID, "cwd": "C:\\work" })),
            line("turn_context", json!({ "approval_policy": "on-request" })),
            line(
                "compacted",
                json!({ "message": "Summary of the work so far." }),
            ),
            line("event_msg", json!({ "type": "token_count", "info": null })),
            line(
                "response_item",
                json!({ "type": "message", "role": "developer",
                        "content": [{ "type": "input_text", "text": "<permissions instructions>" }] }),
            ),
            json!({ "type": "event_msg", "payload": { "type": "user_message", "message": "no time" } }),
            json!([]),
        ] {
            assert_eq!(said(&value, true), None, "{value}");
        }
    }

    #[test]
    fn without_the_tuis_prompts_they_are_the_user_items_past_codexs_own_context() {
        let user = |text: &str| {
            line(
                "response_item",
                json!({ "type": "message", "role": "user",
                        "content": [{ "type": "input_text", "text": text }] }),
            )
        };
        assert_eq!(
            said(&user("fix the build"), false),
            Some((ArchiveRole::User, "fix the build".to_owned(), false))
        );
        for context in [
            "<environment_context>\n  <cwd>C:\\work</cwd>\n</environment_context>",
            "# AGENTS.md instructions for C:\\work\n\n<INSTRUCTIONS>be brief</INSTRUCTIONS>",
            "<user_instructions>be brief</user_instructions>",
        ] {
            assert_eq!(said(&user(context), false), None, "{context}");
        }
        assert!(!is_context("<b>bold</b> is how I'd mark it"));
    }
}
