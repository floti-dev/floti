//! Codex's conversations, read from its rollouts and nothing else.
//!
//! A conversation's rollout is
//! `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<local start>-<id>.jsonl`, which
//! Codex later compresses in place to `.jsonl.zst` ([`lines`] reads both).
//! It is found by scanning those folders for a file ending in its id, never
//! from the `transcript_path` a hook is given, which on a resume is the same
//! file spelled with `\\?\` in front, nor from where an earlier pass found
//! it, since compression moves it. A resume appends to the conversation's
//! own rollout, so one file holds every run of it. Reads only; nothing under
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
//! conversation reads as it went. A plain rollout that grew is read on from
//! where it was left; a compressed one is read whole. An unusable line is
//! skipped, not fatal; a
//! rollout that cannot be read (a compressed one cut short or corrupt) is
//! skipped with the reason in the host's log, and read again once it changes.

use std::collections::{BTreeMap, HashSet};
use std::fs::{DirEntry, ReadDir};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use floti_protocol::channels::sessions::{ArchiveMessage, ArchiveRole};
use serde_json::Value;

use super::lines::{self, Encoding};
use crate::agent::live::{LineAt, parse_line};
use crate::agent::transcript::{parse_instant, session_title_from};
use crate::agent::{Conversation, Transcript};
use crate::conversation::without_path;
use crate::history::reading::{self, Flow, Gather, Listed, ReadOn, Reading};
use crate::{Error, Result};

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

/// The conversation id a rollout's file name ends in, lower-cased, with
/// how it is kept, or `None` for a file that is not a rollout.
fn rollout_id(file_name: &str) -> Option<(String, Encoding)> {
    let (stem, encoding) = Encoding::split(file_name.strip_prefix("rollout-")?)?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    is_conversation_id(id).then(|| (id.to_lowercase(), encoding))
}

/// Every conversation with a rollout on disk, most recent first.
pub(super) fn conversations(sessions_dir: &Path) -> Result<Vec<Conversation>> {
    let mut found: Vec<Conversation> = listed(sessions_dir)?
        .into_iter()
        .filter_map(|listed| Some(read(&listed.id, &listed.file)?.0))
        .collect();
    found.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
    Ok(found)
}

/// Every conversation's rollout, the last written first.
pub(super) fn listed(sessions_dir: &Path) -> Result<Vec<Listed>> {
    let mut found: Vec<(Option<SystemTime>, Listed)> = rollouts(sessions_dir)?
        .into_iter()
        .map(|(id, file)| {
            let written = std::fs::metadata(&file).and_then(|meta| meta.modified());
            let listed = Listed {
                id,
                file,
                folder: None,
            };
            (written.ok(), listed)
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(found.into_iter().map(|(_, listed)| listed).collect())
}

/// What the rollout of `listed` has for a pass, from where `held` stopped, or
/// `None` when it cannot be read, with the reason in the host's log.
pub(super) fn read_on(listed: &Listed, held: Option<Reading>) -> Option<ReadOn> {
    let (id, file) = (&listed.id, &listed.file);
    let encoding = encoding_of(file);
    let read = reading::read_on(file, encoding, held, || Ok(Gathered::new(id)));
    read.map_err(|source| {
        skipped(file, encoding, source, &mut |line| {
            crate::log_line!("{line}")
        })
    })
    .ok()
}

/// One conversation's messages, or `None` when no rollout holds it.
pub(super) fn transcript(sessions_dir: &Path, id: &str) -> Result<Option<Transcript>> {
    let id = id.to_lowercase();
    let Some(file) = find(sessions_dir, &id)? else {
        return Ok(None);
    };
    Ok(read(&id, &file).map(|(conversation, messages)| Transcript {
        conversation,
        messages,
    }))
}

/// Which provider conversation `id` is of, and the model it was on last; `None`
/// where no rollout says.
pub(super) fn provider_and_model(
    sessions_dir: &Path,
    id: &str,
) -> Option<(String, Option<String>)> {
    let file = find(sessions_dir, &id.to_lowercase()).ok()??;
    let (_, encoding) = rollout_id(file.file_name()?.to_str()?)?;
    let mut provider: Option<String> = None;
    let mut model = None;
    // A rollout can be long, and few of its lines say either.
    let holds = |line: &[u8], word: &[u8]| line.windows(word.len()).any(|at| at == word);
    let says = |line: &[u8]| holds(line, b"\"turn_context\"") || holds(line, b"\"session_meta\"");
    lines::for_each_line(&file, encoding, |_, line| {
        let Some(line) = says(line).then(|| parse_line(line)).flatten() else {
            return;
        };
        let said = |key: &str| Some(line.get("payload")?.get(key)?.as_str()?.to_owned());
        match kind(&line) {
            Some("session_meta") if provider.is_none() => provider = said("model_provider"),
            Some("turn_context") => model = said("model").or(model.take()),
            _ => {}
        }
    })
    .ok()?;
    Some((provider?, model))
}

/// Whether a rollout of conversation `id` is on disk, plain or compressed,
/// which is all `codex resume <id>` needs: Codex finds it by its id.
pub(super) fn holds(sessions_dir: &Path, id: &str) -> Result<bool> {
    Ok(find(sessions_dir, &id.to_lowercase())?.is_some())
}

/// The rollout holding conversation `id` (lower-cased) now.
fn find(sessions_dir: &Path, id: &str) -> Result<Option<PathBuf>> {
    Ok(rollouts(sessions_dir)?.remove(id))
}

/// Every rollout of conversation `id`, plain and compressed.
///
/// # Errors
///
/// When none is found and a folder could not be listed: it may be the one
/// that holds it.
pub(super) fn records(sessions_dir: &Path, id: &str) -> Result<Vec<PathBuf>> {
    records_listed_by(sessions_dir, id, list)
}

fn records_listed_by(
    sessions_dir: &Path,
    id: &str,
    list: impl Fn(&Path) -> io::Result<ReadDir>,
) -> Result<Vec<PathBuf>> {
    let id = id.to_lowercase();
    let mut found = Vec::new();
    let skipped = walk(sessions_dir, list, |held, _, file| {
        if held == id {
            found.push(file.path());
        }
    })?;
    match skipped {
        Some(err) if found.is_empty() => Err(err),
        _ => Ok(found),
    }
}

/// Each conversation id with its rollout. Where one id names two rollouts,
/// a plain one is kept over a compressed one: while Codex compresses a
/// rollout both are there, and the plain one is whole while the compressed
/// one may still be being written. Between two of the same kind the larger
/// is kept, the fuller record of the two. A year, month or day folder that
/// cannot be listed is skipped.
fn rollouts(sessions_dir: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut found: BTreeMap<String, (PathBuf, (bool, u64))> = BTreeMap::new();
    walk(sessions_dir, list, |id, encoding, file| {
        let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        let rank = (encoding == Encoding::Plain, size);
        match found.get(&id) {
            Some((_, kept)) if *kept >= rank => {}
            _ => {
                found.insert(id, (file.path(), rank));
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

/// Gives `each` every rollout with its conversation's id and how it is kept.
/// Folders are walked only to the day's, and a link is never followed. The
/// first failure to list a folder under `sessions_dir`, which is passed
/// over; one that went meanwhile holds nothing and is no failure.
fn walk(
    sessions_dir: &Path,
    list: impl Fn(&Path) -> io::Result<ReadDir>,
    mut each: impl FnMut(String, Encoding, &DirEntry),
) -> Result<Option<Error>> {
    let mut skipped = None;
    let mut skip = |folder: &Path, source: io::Error| {
        if source.kind() != io::ErrorKind::NotFound {
            skipped.get_or_insert_with(|| Error::path("list", folder, source));
        }
    };
    let mut folders = vec![(sessions_dir.to_path_buf(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        let entries = match list(&folder) {
            Ok(entries) => entries,
            Err(source) if depth == 0 && source.kind() != io::ErrorKind::NotFound => {
                return Err(Error::path("list", &folder, source));
            }
            Err(source) => {
                skip(&folder, source);
                continue;
            }
        };
        for entry in entries {
            let (kind, entry) = match entry.and_then(|entry| Ok((entry.file_type()?, entry))) {
                Ok(entry) => entry,
                Err(source) => {
                    skip(&folder, source);
                    continue;
                }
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
            if let Some((id, encoding)) = entry.file_name().to_str().and_then(rollout_id) {
                each(id, encoding, &entry);
            }
        }
    }
    Ok(skipped)
}

fn encoding_of(file: &Path) -> Encoding {
    file.file_name()
        .and_then(|name| name.to_str())
        .and_then(Encoding::split)
        .map_or(Encoding::Plain, |(_, encoding)| encoding)
}

/// Says in the host's log why a rollout was not read. Agents can read the
/// log, so the line names neither the conversation nor its file.
fn skipped(file: &Path, encoding: Encoding, source: io::Error, tell: &mut dyn FnMut(String)) {
    let action = match encoding {
        Encoding::Plain => "read",
        Encoding::Zstd => "read the compressed form of",
    };
    let why = without_path(&Error::path(action, file, source));
    tell(format!(
        "floti host: a Codex conversation was skipped: {why}"
    ));
}

/// What a rollout's lines are gathered into. A message is named by its line's
/// place in the file, which compression does not change, so a rollout read
/// again once compressed names the same messages.
struct Gathered {
    id: String,
    folder: Option<String>,
    /// A prompt was seen as the TUI showed it.
    shown_prompts: bool,
    /// The prompts taken from what the model was given while none was shown.
    /// They stand only in a rollout that shows none, since then they are the
    /// only record of what was typed.
    given: HashSet<String>,
}

impl Gathered {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            folder: None,
            shown_prompts: false,
            given: HashSet::new(),
        }
    }
}

impl Gather for Gathered {
    fn line(&mut self, at: LineAt, bytes: &[u8], said: &mut Vec<ArchiveMessage>) -> Flow {
        let Some(line) = parse_line(bytes) else {
            return Flow::On;
        };
        if self.folder.is_none() && kind(&line) == Some("session_meta") {
            self.folder = line
                .get("payload")
                .and_then(|payload| payload.get("cwd")?.as_str())
                .filter(|cwd| !cwd.is_empty())
                .map(str::to_owned);
        }
        if let Some(message) = message(&self.id, at.number, &line, true) {
            if message.role == ArchiveRole::User && !self.shown_prompts {
                let before = said.len();
                said.retain(|message| !self.given.contains(&message.uuid));
                // Some of them were given by an earlier read.
                if before - said.len() < self.given.len() {
                    return Flow::Again(self.given.iter().cloned().collect());
                }
                self.shown_prompts = true;
                self.given = HashSet::new();
            }
            said.push(message);
        } else if !self.shown_prompts
            && let Some(given) = message(&self.id, at.number, &line, false)
                .filter(|message| message.role == ArchiveRole::User)
        {
            self.given.insert(given.uuid.clone());
            said.push(given);
        }
        Flow::On
    }

    fn folder(&self) -> Option<String> {
        self.folder.clone()
    }
}

/// A rollout's conversation and messages, or `None` when it cannot be read,
/// with the reason in the host's log.
///
/// Its lines are streamed ([`lines::for_each_line`]), never held whole, and
/// only complete ones are read: Codex appends as the conversation goes, so
/// the last line may be half written, even mid-character, and is read on a
/// later pass once it ends.
fn read(id: &str, file: &Path) -> Option<(Conversation, Vec<ArchiveMessage>)> {
    read_telling(id, file, &mut |line| crate::log_line!("{line}"))
}

/// [`read`], giving `tell` each line for the host's log.
fn read_telling(
    id: &str,
    file: &Path,
    tell: &mut dyn FnMut(String),
) -> Option<(Conversation, Vec<ArchiveMessage>)> {
    let encoding = encoding_of(file);
    let mut gathered = Gathered::new(id);
    let messages = reading::whole(file, encoding, &mut gathered)
        .map_err(|source| skipped(file, encoding, source, tell))
        .ok()?;
    let prompts: Vec<String> = messages
        .iter()
        .filter(|message| message.role == ArchiveRole::User)
        .map(|message| message.text.clone())
        .collect();
    let title = session_title_from(&prompts);
    Some((
        Conversation {
            id: id.to_owned(),
            folder: gathered.folder,
            title: title.text,
            title_fallback: title.fallback,
            first_at_ms: messages.iter().map(|message| message.at).min(),
            last_at_ms: messages.iter().map(|message| message.at).max(),
            file: file.to_path_buf(),
        },
        messages,
    ))
}

pub(super) fn kind(line: &Value) -> Option<&str> {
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
pub(super) fn shown_prompt(line: &Value) -> Option<String> {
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
pub(super) fn item(payload: &Value, shown_prompts: bool) -> Option<(ArchiveRole, String, bool)> {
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

/// A message item's text parts, joined by blank lines. A picture among them
/// has a text of Codex's own before it, which names its file, and one after
/// it: neither is anybody's words.
fn content_text(payload: &Value) -> Option<String> {
    let parts = payload.get("content")?.as_array()?;
    let pictured = |at: Option<usize>| {
        at.and_then(|at| parts.get(at)?.get("type")?.as_str()) == Some("input_image")
    };
    let around_picture = |at: usize, part: &Value| {
        part.get("text")
            .and_then(Value::as_str)
            .is_some_and(|text| {
                (text.starts_with("<image") && text.ends_with('>') && pictured(Some(at + 1)))
                    || (text == "</image>" && pictured(at.checked_sub(1)))
            })
    };
    Some(
        parts
            .iter()
            .enumerate()
            .filter(|(at, part)| !around_picture(*at, part))
            .map(|(_, part)| part)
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

    use super::super::local::PROVIDER;
    use super::*;

    const ID: &str = "0190aaaa-0000-7000-8000-000000000001";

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

    /// A rollout of `id` in `cwd` with one prompt and one answer, as Codex
    /// writes it.
    fn rollout_text(id: &str, cwd: &str, prompt: &str) -> String {
        [
            line(
                "session_meta",
                json!({ "id": id, "cwd": cwd, "timestamp": "2026-12-07T23:11:59.000Z" }),
            ),
            line(
                "event_msg",
                json!({ "type": "user_message", "message": prompt }),
            ),
            line(
                "response_item",
                json!({ "type": "message", "role": "assistant",
                        "content": [{ "type": "output_text", "text": "Done." }] }),
            ),
        ]
        .iter()
        .map(|value| format!("{value}\n"))
        .collect()
    }

    fn compressed(text: &str) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(
            text.as_bytes(),
            ruzstd::encoding::CompressionLevel::Fastest,
        )
    }

    /// A day's folder under a fresh sessions folder.
    fn day(dirs: &crate::testkit::TestDirs) -> (PathBuf, PathBuf) {
        let sessions = dirs.folder("sessions");
        let day = sessions.join("2026").join("02").join("23");
        std::fs::create_dir_all(&day).unwrap();
        (sessions, day)
    }

    #[test]
    fn a_folder_that_cannot_be_listed_is_an_error_only_where_the_rollout_is_not_found() {
        let dirs = crate::testkit::TestDirs::new();
        let (sessions, day) = day(&dirs);
        std::fs::create_dir_all(day.with_file_name("24")).unwrap();
        let look = || {
            records_listed_by(&sessions, ID, |path| {
                if path.ends_with("24") {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    list(path)
                }
            })
        };
        assert!(look().is_err(), "it may be in the folder not listed");
        assert_eq!(records(&sessions, ID).unwrap(), Vec::<PathBuf>::new());
        let file = day.join(format!("rollout-2026-02-23T20-42-43-{ID}.jsonl"));
        std::fs::write(&file, "").unwrap();
        assert_eq!(look().unwrap(), [file]);
    }

    #[test]
    fn a_compressed_rollout_reads_as_the_same_conversation_and_messages_as_the_plain_one() {
        let dirs = crate::testkit::TestDirs::new();
        let (_, day) = day(&dirs);
        let text = rollout_text(ID, "/work/alpha", "fix it");
        let plain = day.join(format!("rollout-2026-02-23T20-42-43-{ID}.jsonl"));
        let packed = day.join(format!("rollout-2026-02-23T20-42-43-{ID}.jsonl.zst"));
        std::fs::write(&plain, &text).unwrap();
        std::fs::write(&packed, compressed(&text)).unwrap();

        let (from_plain, plain_messages) = read(ID, &plain).unwrap();
        let (from_packed, packed_messages) = read(ID, &packed).unwrap();
        assert_eq!(plain_messages, packed_messages, "same messages, same names");
        assert_eq!(
            Conversation {
                file: plain.clone(),
                ..from_packed
            },
            from_plain
        );
        assert_eq!(from_plain.folder.as_deref(), Some("/work/alpha"));
        assert_eq!(from_plain.title, "fix it");
    }

    #[test]
    fn a_rollout_says_its_provider_and_its_last_model() {
        let dirs = crate::testkit::TestDirs::new();
        let (sessions, folder) = day(&dirs);
        let write = |id: &str, provider: &str, models: &[&str], zst: bool| {
            let mut lines = vec![line(
                "session_meta",
                json!({ "id": id, "model_provider": provider }),
            )];
            let turns = models
                .iter()
                .map(|model| line("turn_context", json!({ "model": model })));
            lines.extend(turns);
            let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
            let name = format!("rollout-2026-12-01T10-00-00-{id}.jsonl");
            if zst {
                std::fs::write(folder.join(format!("{name}.zst")), compressed(&text)).unwrap();
            } else {
                std::fs::write(folder.join(name), text).unwrap();
            }
        };
        const ACCOUNT: &str = "0190aaaa-0000-7000-8000-0000000000a1";
        const LOCAL: &str = "0190aaaa-0000-7000-8000-0000000000a2";
        write(ACCOUNT, "openai", &["gpt"], false);
        write(LOCAL, PROVIDER, &["one", "two"], true);
        let said = |id: &str| provider_and_model(&sessions, id);
        assert_eq!(said(ACCOUNT), Some(("openai".into(), Some("gpt".into()))));
        assert_eq!(said(LOCAL), Some((PROVIDER.into(), Some("two".into()))));
        assert_eq!(said("0190aaaa-0000-7000-8000-0000000000a3"), None);
    }

    #[test]
    fn a_corrupt_compressed_rollout_is_skipped_and_the_others_are_still_listed() {
        let dirs = crate::testkit::TestDirs::new();
        let (sessions, day) = day(&dirs);
        const OTHER: &str = "0190aaaa-0000-7000-8000-000000000003";
        const EMPTY: &str = "0190aaaa-0000-7000-8000-000000000004";
        let whole = compressed(&rollout_text(ID, "/work/alpha", "fix it").repeat(50));
        std::fs::write(
            day.join(format!("rollout-2026-02-23T20-42-43-{ID}.jsonl.zst")),
            &whole[..whole.len() / 2],
        )
        .unwrap();
        std::fs::write(
            day.join(format!("rollout-2026-02-23T21-00-00-{OTHER}.jsonl.zst")),
            compressed(&rollout_text(OTHER, "/work/beta", "ship it")),
        )
        .unwrap();
        // Empty, as a file Codex has only just created is.
        std::fs::write(
            day.join(format!("rollout-2026-02-23T22-00-00-{EMPTY}.jsonl.zst")),
            b"",
        )
        .unwrap();

        let listed = conversations(&sessions).unwrap();
        let ids: Vec<&str> = listed.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, [OTHER, EMPTY], "the cut-short record is left out");
        assert_eq!(listed[0].title, "ship it");
        assert_eq!(transcript(&sessions, ID).unwrap(), None);
        let mut told = Vec::new();
        let cut = records(&sessions, ID).unwrap().remove(0);
        assert_eq!(read_telling(ID, &cut, &mut |line| told.push(line)), None);
        let [line] = &told[..] else {
            panic!("one line says why: {told:?}");
        };
        assert!(
            line.starts_with("floti host: a Codex conversation was skipped: could not read"),
            "{line}"
        );
        assert!(!line.contains(ID) && !line.contains("rollout-"), "{line}");
        // It is still a record Codex holds, so whether it reopens is Codex's
        // to say.
        assert!(holds(&sessions, ID).unwrap());
    }

    #[test]
    fn while_both_are_there_the_plain_rollout_is_read_and_once_compressed_the_other() {
        let dirs = crate::testkit::TestDirs::new();
        let (sessions, day) = day(&dirs);
        let text = rollout_text(ID, "/work/alpha", "fix it");
        let plain = day.join(format!("rollout-2026-02-23T20-42-43-{ID}.jsonl"));
        let packed = day.join(format!("rollout-2026-02-23T20-42-43-{ID}.jsonl.zst"));
        std::fs::write(&plain, &text).unwrap();
        assert_eq!(conversations(&sessions).unwrap()[0].file, plain);

        // Compression has begun: the compressed file is smaller and half
        // written, and the plain one is still whole.
        let whole = compressed(&text);
        std::fs::write(&packed, &whole[..whole.len() / 2]).unwrap();
        let listed = conversations(&sessions).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].file, plain);

        // Done: the plain one is gone and the conversation is the same one,
        // found where it is now.
        std::fs::write(&packed, &whole).unwrap();
        std::fs::remove_file(&plain).unwrap();
        let listed = conversations(&sessions).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].file, packed);
        assert_eq!(listed[0].title, "fix it");
        let found = transcript(&sessions, &ID.to_uppercase()).unwrap().unwrap();
        assert_eq!(found.conversation.file, packed);
        assert!(holds(&sessions, ID).unwrap());

        std::fs::remove_file(&packed).unwrap();
        assert!(!holds(&sessions, ID).unwrap());
        assert_eq!(transcript(&sessions, ID).unwrap(), None);
    }

    #[test]
    fn a_rollouts_file_name_names_its_conversation_plain_or_compressed() {
        let named = |name: &str| rollout_id(name);
        assert_eq!(
            named(&format!("rollout-2026-12-07T16-11-59-{ID}.jsonl")),
            Some((ID.to_owned(), Encoding::Plain))
        );
        assert_eq!(
            named(&format!("rollout-2026-12-07T16-11-59-{ID}.jsonl.zst")),
            Some((ID.to_owned(), Encoding::Zstd))
        );
        assert_eq!(
            named(&format!(
                "rollout-2026-12-07T16-11-59-{}.jsonl",
                ID.to_uppercase()
            )),
            Some((ID.to_owned(), Encoding::Plain))
        );
        assert_eq!(named(&format!("{ID}.jsonl")), None);
        assert_eq!(named("rollout-2026-12-07T16-11-59-x.jsonl"), None);
        assert_eq!(named(&format!("rollout-{ID}.jsonl.bak")), None);
        assert_eq!(named(&format!("rollout-{ID}.zst")), None);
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
