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
//! step, wrapped by agy ([`prompt`]); an answer is a `PLANNER_RESPONSE`'s
//! content, and each of its tool calls becomes a one-line marker naming the
//! tool. A tool's output (`GENERIC`) and agy's own messages
//! (`SYSTEM_MESSAGE`) are nobody's turn.
//!
//! A conversation's folder is the one agy started in, the first of its
//! `WorkspaceURIs` in `cache/conversation_metadata.json` (the rest are its
//! `--add-dir` folders, Floti's launch folder among them, and are never
//! read). agy writes that entry when it creates the conversation and
//! rewrites the whole file as it goes, so the file is read whole under
//! [`MAX_METADATA`], and one caught mid-rewrite leaves the last good read
//! in place, read again on the next pass. Where it names no folder, the
//! History pass takes the folder Floti launched the conversation in, and
//! with neither the folder is not known
//! ([`crate::history::index_history`]).
//!
//! Reads are bounded: lines are streamed and never held whole, a line past
//! [`lines::MAX_LINE`](crate::agent::codex::lines::MAX_LINE) is passed over, and only lines that end are read, so
//! a tail agy is still writing is read on a later pass, from where the last
//! one stopped. A record that is not
//! a step is skipped, and a pass names how many in the host's log; a
//! transcript that cannot be read is skipped with the reason, and read again
//! once it changes.

use std::collections::{BTreeMap, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use floti_protocol::channels::sessions::{ArchiveMessage, ArchiveRole};
use serde_json::Value;

use crate::agent::codex::lines::Encoding;
use crate::agent::live::{LineAt, parse_line};
use crate::agent::pictures::{self, Picture};
use crate::agent::transcript::{parse_instant, session_title_from};
use crate::agent::{Conversation, Transcript};
use crate::conversation::without_path;
use crate::history::reading::{self, Flow, Gather, Listed, ReadOn, Reading};
use crate::{Error, Result};

/// The largest `conversation_metadata.json` read. agy keeps a summary of
/// each conversation there; one past this is passed over, with the reason
/// in the host's log, and the last good read stands.
pub const MAX_METADATA: u64 = 64 * 1024 * 1024;

/// A size and modification time, which say whether a file changed.
type Stamp = (u64, Option<SystemTime>);

/// The folders the metadata named at its last good read, and the stamp of
/// the last read that failed, so its reason is logged once.
#[derive(Default)]
struct Metadata {
    good: Option<Stamp>,
    folders: HashMap<String, String>,
    failed: Option<Stamp>,
}

/// The metadata last read under each state root.
static METADATA: LazyLock<Mutex<HashMap<PathBuf, Metadata>>> = LazyLock::new(Mutex::default);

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

/// agy's summary of every conversation, which names the folder each ran in.
pub fn metadata_file(state_dir: &Path) -> PathBuf {
    state_dir.join("cache").join("conversation_metadata.json")
}

/// The folder each conversation ran in, by id lower-cased, as agy's metadata
/// named it at its last good read. Read again only when the file changed; a
/// read that fails (a file agy is rewriting, or one past [`MAX_METADATA`])
/// keeps the last good one and is tried again on the next pass. History and
/// the registry ([`super::registry`]) both read it here.
pub(crate) fn folders(state_dir: &Path) -> HashMap<String, String> {
    let file = metadata_file(state_dir);
    let stamp = std::fs::metadata(&file)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|meta| (meta.len(), meta.modified().ok()));
    let mut all = METADATA.lock().unwrap_or_else(PoisonError::into_inner);
    let known = all.entry(state_dir.to_path_buf()).or_default();
    let Some(stamp) = stamp else {
        // Not there (yet): nothing named.
        *known = Metadata::default();
        return HashMap::new();
    };
    if known.good != Some(stamp) {
        match read_folders(&file, stamp.0) {
            Ok(folders) => {
                *known = Metadata {
                    good: Some(stamp),
                    folders,
                    failed: None,
                };
            }
            Err(reason) => {
                if known.failed != Some(stamp) {
                    crate::log_line!(
                        "floti host: Antigravity's {} was not read this pass, and is read again on the next: {reason}",
                        file.display()
                    );
                    known.failed = Some(stamp);
                }
            }
        }
    }
    known.folders.clone()
}

/// The folder each conversation in the metadata file ran in, or why the
/// file could not be read.
fn read_folders(file: &Path, len: u64) -> std::result::Result<HashMap<String, String>, String> {
    if len > MAX_METADATA {
        return Err(format!("it is {len} bytes, past {MAX_METADATA}"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .and_then(|opened| opened.take(MAX_METADATA + 1).read_to_end(&mut bytes))
        .map_err(|err| err.to_string())?;
    if bytes.len() as u64 > MAX_METADATA {
        return Err(format!("it grew past {MAX_METADATA} bytes"));
    }
    let metadata: Value =
        serde_json::from_slice(&bytes).map_err(|err| format!("it is not whole JSON: {err}"))?;
    let conversations = metadata
        .get("conversations")
        .and_then(Value::as_object)
        .ok_or("it has no conversations")?;
    Ok(conversations
        .iter()
        .filter_map(|(id, entry)| {
            let id = id.to_lowercase();
            let started_in = entry
                .get("summary")?
                .get("WorkspaceURIs")?
                .as_array()?
                .first()?
                .as_str()?;
            Some((id, native_folder(started_in)?))
        })
        .filter(|(id, _)| is_conversation_id(id))
        .collect())
}

/// A `file:` URI as this OS spells the folder it names, or `None` for one
/// that names no local folder.
pub fn native_folder(uri: &str) -> Option<String> {
    let path = url::Url::parse(uri).ok()?.to_file_path().ok()?;
    Some(path.display().to_string())
}

/// agy's own store of conversation `id`, which `--conversation` may reopen
/// from. Never opened.
fn conversation_store(state_dir: &Path, id: &str) -> PathBuf {
    state_dir.join("conversations").join(format!("{id}.db"))
}

/// Every conversation with a transcript on disk, most recent first.
pub(super) fn conversations(state_dir: &Path) -> Result<Vec<Conversation>> {
    let mut found: Vec<Conversation> = listed(state_dir)?
        .into_iter()
        .filter_map(|listed| {
            let (mut conversation, _) = read(&listed.id, &listed.file)?;
            conversation.folder = listed.folder;
            Some(conversation)
        })
        .collect();
    found.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
    Ok(found)
}

/// Every conversation's transcript, the last written first, with the folder
/// agy's metadata names.
pub(super) fn listed(state_dir: &Path) -> Result<Vec<Listed>> {
    let files = transcripts(state_dir)?;
    let mut folders = folders(state_dir);
    let mut found: Vec<(Option<SystemTime>, Listed)> = files
        .into_iter()
        .map(|(id, file)| {
            let written = std::fs::metadata(&file).and_then(|meta| meta.modified());
            let folder = folders.remove(&id);
            (written.ok(), Listed { id, file, folder })
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(found.into_iter().map(|(_, listed)| listed).collect())
}

/// What the transcript of `listed` has for a pass, from where `held` stopped,
/// or `None` when it cannot be read, with the reason in the host's log.
pub(super) fn read_on(listed: &Listed, held: Option<Reading>) -> Option<ReadOn> {
    let tell = &mut |line| crate::log_line!("{line}");
    let read = reading::read_on(&listed.file, Encoding::Plain, held, || {
        Ok(Gathered::new(&listed.id))
    });
    let mut read = read
        .map_err(|source| skipped(&listed.file, source, tell))
        .ok()?;
    read.folder.clone_from(&listed.folder);
    Some(read)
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
    Ok(read(&id, &file).map(|(mut conversation, messages)| {
        conversation.folder = folders(state_dir).remove(&id);
        Transcript {
            conversation,
            messages,
        }
    }))
}

/// The transcript of conversation `id`, or `None` when it has none.
pub(super) fn record(state_dir: &Path, id: &str) -> Result<Option<PathBuf>> {
    let id = id.to_lowercase();
    if !is_conversation_id(&id) {
        return Ok(None);
    }
    let file = transcript_file(state_dir, &id);
    match std::fs::metadata(&file) {
        Ok(meta) => Ok(meta.is_file().then_some(file)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::path("read", &file, source)),
    }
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

/// Says in the host's log why a transcript was not read. Agents can read the
/// log, so the line names neither the conversation nor its file.
fn skipped(file: &Path, source: std::io::Error, tell: &mut dyn FnMut(String)) {
    let why = without_path(&Error::path("read", file, source));
    tell(format!(
        "floti host: an Antigravity conversation was skipped: {why}"
    ));
}

/// What a transcript's lines are gathered into.
struct Gathered {
    id: String,
    /// Lines that were not steps, since the last time they were told of.
    skipped: usize,
}

impl Gathered {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            skipped: 0,
        }
    }

    fn tell_skipped(&mut self, tell: &mut dyn FnMut(String)) {
        let skipped = std::mem::take(&mut self.skipped);
        if skipped > 0 {
            tell(format!(
                "floti host: {skipped} line(s) of an Antigravity conversation were skipped: not a step agy writes"
            ));
        }
    }
}

impl Gather for Gathered {
    fn line(&mut self, at: LineAt, line: &[u8], said: &mut Vec<ArchiveMessage>) -> Flow {
        if line.trim_ascii().is_empty() {
            return Flow::On;
        }
        match parse_line(line) {
            Some(step) if step.is_object() => {
                said.extend(step_messages(&self.id, at.number, &step));
            }
            _ => self.skipped += 1,
        }
        Flow::On
    }

    fn ended(&mut self) {
        self.tell_skipped(&mut |line| crate::log_line!("{line}"));
    }
}

/// A transcript's conversation and messages, or `None` when it cannot be
/// read, with the reason in the host's log.
fn read(id: &str, file: &Path) -> Option<(Conversation, Vec<ArchiveMessage>)> {
    read_telling(id, file, &mut |line| crate::log_line!("{line}"))
}

/// [`read`], giving `tell` each line for the host's log.
fn read_telling(
    id: &str,
    file: &Path,
    tell: &mut dyn FnMut(String),
) -> Option<(Conversation, Vec<ArchiveMessage>)> {
    let mut gathered = Gathered::new(id);
    let messages = reading::whole(file, Encoding::Plain, &mut gathered)
        .map_err(|source| skipped(file, source, tell))
        .ok()?;
    gathered.tell_skipped(tell);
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
        Some("USER_INPUT") => {
            let Prompt { words, pictures } = prompt(content);
            // A message here is text, where other agents tag a picture so.
            let tags = (1..=pictures.len()).map(|n| format!("[Image #{n}]"));
            let said: Vec<String> = tags
                .chain((!words.is_empty()).then(|| words.to_owned()))
                .collect();
            if said.is_empty() {
                return Vec::new();
            }
            let text = said.join(" ");
            vec![message(format!("{id}:{at}"), ArchiveRole::User, text)]
        }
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

/// What the person sent in a `USER_INPUT` step.
pub(super) struct Prompt<'a> {
    pub words: &'a str,
    pub pictures: Vec<Picture>,
}

/// The prompt in a `USER_INPUT` step's `content`: the pictures mentioned on
/// the lines before its words, as Floti types them
/// ([`PictureInput::Mentioned`](crate::agent::input::PictureInput)), then
/// those agy says were attached, and the words without those lines.
pub(super) fn prompt(content: &str) -> Prompt<'_> {
    let (mut words, after) = split_request(content);
    let mut pictures = Vec::new();
    loop {
        let (line, rest) = words.split_once('\n').unwrap_or((words, ""));
        let Some(picture) = mentioned(line) else {
            break;
        };
        pictures.push(picture);
        words = rest;
    }
    pictures.extend(attached(after).filter_map(pictures::named));
    Prompt {
        words: words.trim(),
        pictures,
    }
}

/// The picture `line` mentions, where it holds nothing else. A path may have
/// spaces, so one that ends in a picture's name before a space is a mention
/// with words after it.
fn mentioned(line: &str) -> Option<Picture> {
    let path = line.trim_end().strip_prefix('@')?;
    let words_follow = path
        .match_indices(char::is_whitespace)
        .any(|(at, _)| pictures::named(&path[..at]).is_some());
    pictures::named(path).filter(|_| !words_follow)
}

/// The files the person attached to a request, in what agy wrote `after` it.
/// agy lists them one a line, under how many there are:
/// `The user has uploaded 2 image(s):`.
fn attached(after: &str) -> impl Iterator<Item = &str> {
    after
        .lines()
        .skip_while(|line| {
            !(line.starts_with("The user has uploaded ") && line.trim_end().ends_with("image(s):"))
        })
        .skip(1)
        .map_while(|line| line.strip_prefix("- "))
        .map(str::trim)
}

/// What the person wrote in a `USER_INPUT` step's `content`, and what agy
/// wrote after it. agy records the request inside `<USER_REQUEST>`, then its
/// own `<ADDITIONAL_METADATA>` and at times `<USER_SETTINGS_CHANGE>`, none of it escaped: the request ends where the
/// last of its closing tags has agy's elements or nothing after it, so one
/// the person wrote does not cut it short. Content agy did not wrap is the
/// person's as it is.
fn split_request(content: &str) -> (&str, &str) {
    const CLOSE: &str = "</USER_REQUEST>";
    let content = content.trim();
    let Some(request) = content.strip_prefix("<USER_REQUEST>") else {
        return (content, "");
    };
    let end = request
        .rmatch_indices(CLOSE)
        .find(|(at, _)| {
            let after = request[at + CLOSE.len()..].trim_start();
            after.is_empty()
                || after.starts_with("<ADDITIONAL_METADATA>")
                || after.starts_with("<USER_SETTINGS_CHANGE>")
        })
        .or_else(|| request.rmatch_indices(CLOSE).next())
        .map_or(request.len(), |(at, _)| at);
    (request[..end].trim(), &request[end..])
}

/// What a tool call is called: its name, and for an MCP tool the server and
/// tool it reached.
pub(super) fn tool_name(call: &Value) -> Option<String> {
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
