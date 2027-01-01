//! Reading a conversation while its agent records it: what a backend gives
//! ([`LiveConversations`]) and what its reader makes blocks from.
//!
//! A backend names the file a conversation is kept in and gives a reader
//! that takes the file's lines one at a time, in order, from the first. What
//! a line means is the backend's own knowledge and stays in its module, next
//! to its history reader, whose parsing it shares. The file itself is read by
//! [`crate::conversation`], the same way for every backend.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use floti_protocol::channels::sessions::{
    BackgroundTask, BackgroundTaskKind, BlockBody, ConversationBlock, EDIT_LINES_BYTES, FileEdit,
    ModelUse, PublishedArtifact, TOOL_OUTPUT_BYTES, TOOL_SUMMARY_CHARS, TodoItem, TodoState,
    ToolOutput, ToolState,
};
use serde_json::Value;

use super::edits;
use super::pictures::{Picture, PictureAt};
use crate::Result;
use crate::session::SessionId;

/// The most of one block's text kept, in bytes: a prompt or an answer past
/// it is cut, so that one block always fits a frame.
pub const BLOCK_TEXT_BYTES: usize = 1024 * 1024;

/// A backend's conversations, readable while the agent writes them.
pub trait LiveConversations: Send + Sync {
    /// The folder every record is somewhere under. It may not be there yet.
    fn root(&self) -> PathBuf;

    /// The files conversation `conversation_id` is kept in now: none while
    /// the agent has recorded nothing of it, and more than one where a record
    /// was copied or moved with its project.
    ///
    /// # Errors
    ///
    /// When none is found and a folder it could be in cannot be read.
    fn records(&self, conversation_id: &str) -> Result<Vec<PathBuf>>;

    /// A reader of conversation `conversation_id`'s record `file`, from its
    /// first line.
    fn reader(&self, conversation_id: &str, file: &Path) -> Box<dyn RecordReader>;

    /// A reader of the same record from the line `at` on, for its latest
    /// blocks before the whole of it has been read. It makes the blocks a
    /// reader from the first line makes there, but for what it cannot tell
    /// without the lines before: that it leaves out and says so
    /// ([`RecordReader::left_out`]). A line there again long after its first
    /// it takes for a new one.
    /// `None`, the default, where a record is only read from its first line.
    fn reader_at(
        &self,
        _conversation_id: &str,
        _file: &Path,
        _at: LineAt,
    ) -> Option<Box<dyn RecordReader>> {
        None
    }

    /// Whether a block's id has the number of its line, which a reader that
    /// begins within a record must then be told.
    fn names_by_line(&self) -> bool {
        false
    }

    /// `using`, as an agent of `version` recorded it, with the size the agent
    /// itself counts the context against in the session `launched`. As it was
    /// recorded, the default, for an agent whose records say that size.
    fn counted(
        &self,
        using: ModelUse,
        _version: Option<&str>,
        _launched: &LaunchedWith,
    ) -> ModelUse {
        using
    }

    /// The file beside the record that [`counted`](Self::counted) reads in
    /// the session `launched` and the agent keeps up to date by itself: a
    /// change to it is counted again. None, the default, for an agent that
    /// has none.
    fn counted_from(&self, _launched: &LaunchedWith) -> Option<PathBuf> {
        None
    }
}

/// What a session was started with, as far as its agent's records do not say.
#[derive(Debug, Clone, Default)]
pub struct LaunchedWith {
    pub cwd: PathBuf,
    pub argv: Vec<String>,
    /// Its launch folder, while it runs.
    pub folder: Option<PathBuf>,
}

/// Makes blocks of a record's lines. It keeps what a later line refers to,
/// such as the tool calls that have no result yet.
pub trait RecordReader: Send {
    /// Takes the record's next line, `at` its place in the file, and adds
    /// what it changed to `changes`. A line that is nobody's turn, or not a
    /// record at all, changes nothing.
    fn line(&mut self, at: LineAt, line: &[u8], changes: &mut Vec<BlockChange>);

    /// Another reader that makes the same blocks of the lines to come, to read
    /// them again later. It may have let go of what it knows of the background
    /// and of which lines were there twice.
    fn fork(&self) -> Box<dyn RecordReader>;

    /// About how much memory it takes beside its own size. What a fork shares
    /// with the reader it came from counts for the first fork that has it.
    fn bytes(&self) -> usize;

    /// Whether a block lacks what only the lines before those read could tell.
    /// The default is for a reader whose blocks never do.
    fn left_out(&self) -> bool {
        false
    }

    /// Whether a line taken left what the lines before it made: the
    /// conversation went back and on another way, and its record is to be
    /// read again with a new reader. Never, the default, for an agent whose
    /// records only go on.
    fn branched(&self) -> bool {
        false
    }

    /// What the lines taken say was started in the background and has not
    /// ended, oldest first. One left by a process of the agent's that is gone
    /// may be among them: only the caller knows when this one started.
    /// `None`, the default, for an agent whose records do not say.
    fn background(&self) -> Option<Vec<Background>> {
        None
    }

    /// The model the lines taken say the conversation is on, and how much of
    /// its context it takes. A subagent's never count. Nothing is known, the
    /// default, for an agent whose records do not say.
    fn using(&self) -> ModelUse {
        ModelUse::default()
    }

    /// The version of the agent that gave the last answer, where its records
    /// say and it matters to [`LiveConversations::counted`].
    fn version(&self) -> Option<&str> {
        None
    }
}

/// Something an agent recorded starting in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Background {
    pub task: BackgroundTask,
    /// When it ends if nothing ended it before, in epoch milliseconds.
    pub ends_by_ms: Option<u64>,
}

/// About how much memory `value` takes.
pub fn value_bytes(value: &Value) -> usize {
    /// What an entry of an object takes besides its name and value.
    const ENTRY: usize = 32;
    size_of::<Value>()
        + match value {
            Value::String(text) => text.len(),
            Value::Array(values) => values.iter().map(value_bytes).sum(),
            Value::Object(fields) => fields
                .iter()
                .map(|(name, value)| ENTRY + name.len() + value_bytes(value))
                .sum(),
            Value::Null | Value::Bool(_) | Value::Number(_) => 0,
        }
}

/// About how much memory `todos` take.
pub fn todos_bytes(todos: &[TodoItem]) -> usize {
    let each = todos.iter();
    each.map(|todo| size_of::<TodoItem>() + todo.text.len())
        .sum()
}

/// What something in the background goes by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Called {
    name: String,
    is_command_line: bool,
}

impl Called {
    /// About how much memory it takes beside its own size.
    pub fn bytes(&self) -> usize {
        self.name.len()
    }

    /// What the agent called it.
    pub fn named(name: &str) -> Self {
        Self {
            name: one_line(name),
            is_command_line: false,
        }
    }

    /// What a call given `input` goes by: what is under `description`, else
    /// the command line under `command`, else as [`tool_subject`] finds it.
    pub fn of(input: &Value, description: &str, command: &str) -> Self {
        let says = |key: &str| {
            let text = input.get(key).and_then(Value::as_str);
            text.is_some_and(|text| !text.trim().is_empty())
        };
        Self {
            name: one_line(&tool_subject(input, &[description, command])),
            is_command_line: !says(description) && says(command),
        }
    }
}

/// What an agent's record says runs in the background, kept as its lines are
/// taken.
#[derive(Clone, Default)]
pub struct BackgroundLog {
    running: Vec<Background>,
    /// The ends that name nothing running: one may be recorded before the
    /// start it ends.
    ended: HashSet<String>,
}

impl BackgroundLog {
    /// About how much memory it takes beside its own size.
    pub fn bytes(&self) -> usize {
        let running = self.running.iter().map(|Background { task, .. }| {
            size_of::<Background>()
                + task.id.len()
                + task.name.len()
                + task.output.as_ref().map_or(0, String::len)
        });
        let ended = self.ended.iter().map(|id| size_of::<String>() + id.len());
        running.chain(ended).sum()
    }

    /// `id` was started at `at`, goes by `called` and writes to the file
    /// `output`, where the record names one.
    pub fn started(
        &mut self,
        id: &str,
        kind: BackgroundTaskKind,
        called: &Called,
        at: u64,
        ends_by_ms: Option<u64>,
        output: Option<&str>,
    ) {
        if self.ended.remove(id) || self.running.iter().any(|held| held.task.id == id) {
            return;
        }
        self.running.push(Background {
            task: BackgroundTask {
                id: id.to_owned(),
                kind,
                name: called.name.clone(),
                name_is_command_line: called.is_command_line,
                started_at_ms: at,
                output: output.map(str::to_owned),
            },
            ends_by_ms,
        });
    }

    /// `id` ended, however it did.
    pub fn ended(&mut self, id: &str) {
        let held = self.running.len();
        self.running.retain(|held| held.task.id != id);
        if self.running.len() == held {
            self.ended.insert(id.to_owned());
        }
    }

    /// The subagent `id` ended. Nothing of another kind does by this.
    pub fn agent_ended(&mut self, id: &str) {
        self.running
            .retain(|held| held.task.id != id || held.task.kind != BackgroundTaskKind::Agent);
    }

    pub fn running(&self) -> Vec<Background> {
        self.running.clone()
    }
}

/// A line's place in a record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineAt {
    /// How many lines are before it.
    pub number: usize,
    /// How many bytes are before it, as the record reads: decoded, where the
    /// file is compressed.
    pub start: u64,
}

/// What a line of a record did to its conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockChange {
    /// A block after every one before it.
    New(ConversationBlock),
    /// A block given before is this now.
    Changed(ConversationBlock),
    /// Where the pictures of the block `id` are, in the order the block names
    /// them. It is the host's own and goes to no client.
    Pictured { id: String, at: Vec<PictureAt> },
}

/// Adds `block`, with `pictures` in it, to `changes`: as `told` says it, a
/// new one or one that changed.
pub fn tell(
    told: fn(ConversationBlock) -> BlockChange,
    mut block: ConversationBlock,
    pictures: Vec<Picture>,
    changes: &mut Vec<BlockChange>,
) {
    if !pictures.is_empty() {
        let at;
        (block.pictures, at) = pictures
            .into_iter()
            .map(|picture| (picture.shown, picture.at))
            .unzip();
        changes.push(BlockChange::Pictured {
            id: block.id.clone(),
            at,
        });
    }
    changes.push(told(block));
}

/// One line as JSON, or `None` for one that is not. A character cut or
/// mangled in a string costs that character, not the line.
pub fn parse_line(line: &[u8]) -> Option<Value> {
    serde_json::from_slice(line)
        .or_else(|_| serde_json::from_str(&String::from_utf8_lossy(line)))
        .ok()
}

/// A block of `body`, its text cut to [`BLOCK_TEXT_BYTES`].
pub fn block(id: String, at: u64, body: BlockBody) -> ConversationBlock {
    let cut = |text: String| cut_to(&text, BLOCK_TEXT_BYTES).0;
    let body = match body {
        BlockBody::User { text } => BlockBody::User { text: cut(text) },
        BlockBody::Assistant { text } => BlockBody::Assistant { text: cut(text) },
        BlockBody::Thinking { text } => BlockBody::Thinking { text: cut(text) },
        tool @ BlockBody::Tool { .. } => tool,
    };
    ConversationBlock {
        id,
        at,
        body,
        pictures: Vec::new(),
    }
}

/// A tool call with no result yet, called `name` on `summary`, which is
/// brought to one line.
pub fn tool_call(id: String, at: u64, name: &str, summary: &str) -> ConversationBlock {
    ConversationBlock {
        id,
        at,
        body: BlockBody::Tool {
            name: one_line(name),
            summary: one_line(summary),
            state: ToolState::Running,
            output: None,
            edits: Vec::new(),
            todos: Vec::new(),
            artifact: None,
        },
        pictures: Vec::new(),
    }
}

/// `call` with the result it came to: `output` as the tool wrote it, cut to
/// what a block carries, and nothing where there is nothing to read. One
/// that published an artifact says which.
pub fn tool_result(mut call: ConversationBlock, failed: bool, output: &str) -> ConversationBlock {
    if let BlockBody::Tool {
        name,
        summary,
        state,
        output: answered,
        artifact,
        ..
    } = &mut call.body
    {
        *state = ToolState::Done;
        if !failed && publishes(name, summary) {
            *artifact = published_of(output);
        }
        *answered = (!output.trim().is_empty()).then(|| {
            let (text, truncated) = cut_to(output, TOOL_OUTPUT_BYTES);
            ToolOutput { text, truncated }
        });
    }
    if failed { tool_failed(call) } else { call }
}

/// `call` as one that failed or was declined. It changed nothing, so it
/// carries no edits.
pub fn tool_failed(mut call: ConversationBlock) -> ConversationBlock {
    if let BlockBody::Tool { state, edits, .. } = &mut call.body {
        *state = ToolState::Failed;
        edits.clear();
    }
    call
}

/// `call` with what it changed in files, cut to what a block carries. One
/// that failed stays without.
pub fn with_edits(mut call: ConversationBlock, changed: Vec<FileEdit>) -> ConversationBlock {
    if let BlockBody::Tool { state, edits, .. } = &mut call.body
        && *state != ToolState::Failed
    {
        *edits = edits::cut(changed, EDIT_LINES_BYTES);
    }
    call
}

/// `call` with the agent's whole to-do list as it stands after it.
pub fn with_todos(mut call: ConversationBlock, list: Vec<TodoItem>) -> ConversationBlock {
    if let BlockBody::Tool { todos, .. } = &mut call.body {
        *todos = list;
    }
    call
}

/// The to-do an agent calls `text`, brought to one line.
pub fn todo(text: &str, state: TodoState) -> TodoItem {
    TodoItem {
        text: one_line(text),
        state,
    }
}

/// Where a to-do stands, by the word an agent records for it.
pub fn todo_state(word: &str) -> Option<TodoState> {
    match word {
        "pending" => Some(TodoState::Pending),
        "in_progress" => Some(TodoState::Now),
        "completed" | "done" => Some(TodoState::Done),
        _ => None,
    }
}

/// A whole to-do list as an agent records one: entries with a `status` and,
/// under `text_key`, a text. `None` where an entry is anything else.
pub fn todo_list(entries: &Value, text_key: &str) -> Option<Vec<TodoItem>> {
    entries
        .as_array()?
        .iter()
        .map(|entry| {
            let field = |key: &str| entry.get(key)?.as_str();
            Some(todo(field(text_key)?, todo_state(field("status")?)?))
        })
        .collect()
}

/// The floti-artifacts tool that publishes one.
pub const ARTIFACT_PUBLISH: &str = "artifact_publish";

/// What a publish answers first. [`published_of`] reads it back from the
/// agent's record of the call.
pub fn published(id: &str, version: u32) -> String {
    format!("Published {id}, version {version}.")
}

/// Whether a call named `name`, on `summary`, is one of [`ARTIFACT_PUBLISH`]:
/// every agent puts the server before the tool in a name, in its own way, but
/// for Codex's `exec` and OpenCode's `execute`, which run a script that calls
/// it.
fn publishes(name: &str, summary: &str) -> bool {
    name.ends_with(ARTIFACT_PUBLISH)
        || matches!(name, "exec" | "execute") && summary.contains(&format!("{ARTIFACT_PUBLISH}("))
}

/// The version a publish answered with, wherever in `output` its agent put
/// what the tool said.
fn published_of(output: &str) -> Option<PublishedArtifact> {
    output.split("Published ").skip(1).find_map(|rest| {
        let (id, rest) = rest.split_once(", version ")?;
        let (version, _) = rest.split_once('.')?;
        let named = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
        Some(PublishedArtifact {
            id: named.then(|| id.to_owned())?,
            version: version.parse().ok()?,
        })
    })
}

/// What stands between a sender's number and its words in the line another
/// session's message is typed under.
const PEER_LINE_END: &str = "), another agent session, not your user:";

/// Another session's message as it is typed into its recipient: under one
/// line naming the sender and its number. [`peer_message_of`] reads it back.
pub fn peer_message(sender_name: &str, sender: SessionId, text: &str) -> String {
    format!(
        "Message from {sender_name} (session {}{PEER_LINE_END}\n\n{text}",
        sender.0
    )
}

/// The sender's name and its words, where `text` is a message another
/// session sent through Floti ([`peer_message`]): an agent records one as its
/// user's prompt, since that is how it was typed.
fn peer_message_of(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let (line, body) = text.split_once('\n').unwrap_or((text, ""));
    let sender = line
        .trim_end()
        .strip_prefix("Message from ")?
        .strip_suffix(PEER_LINE_END)?;
    let (name, number) = sender.rsplit_once(" (session ")?;
    number.parse::<i64>().ok()?;
    Some((name, body.trim()))
}

/// A prompt an agent recorded as its user's: what the person said, or the
/// row of a message Floti typed in for another session.
pub fn prompt(id: String, at: u64, text: &str) -> ConversationBlock {
    match peer_message_of(text) {
        Some((name, body)) => message_from(id, at, name, body),
        None => {
            let text = text.trim().to_owned();
            block(id, at, BlockBody::User { text })
        }
    }
}

/// The row of a message another session or agent called `name` sent.
pub fn message_from(id: String, at: u64, name: &str, body: &str) -> ConversationBlock {
    report(id, at, &format!("Message from {name}"), body, false, body)
}

/// A row of something that reached the conversation and nobody typed, such
/// as a notice or another session's message. It is told as a tool call that
/// has its result, so that a client folds it away as it does one.
pub fn report(
    id: String,
    at: u64,
    name: &str,
    summary: &str,
    failed: bool,
    output: &str,
) -> ConversationBlock {
    tool_result(tool_call(id, at, name, summary), failed, output)
}

/// What a tool was called on, from its `input`: the first of `keys` it has a
/// text or a list of texts under, else the first text it holds at all, else
/// nothing. `keys` are the backend's, the most telling first.
pub fn tool_subject(input: &Value, keys: &[&str]) -> String {
    let said = |value: &Value| {
        match value {
            Value::String(text) => Some(text.clone()),
            Value::Array(parts) => {
                let words: Option<Vec<&str>> = parts.iter().map(Value::as_str).collect();
                words.map(|words| words.join(" "))
            }
            _ => None,
        }
        .filter(|text| !text.trim().is_empty())
    };
    keys.iter()
        .find_map(|key| said(input.get(key)?))
        .or_else(|| input.as_object()?.values().find_map(said))
        .or_else(|| input.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// `text` on one line of at most [`TOOL_SUMMARY_CHARS`] characters: its
/// first line with anything on it, its spacing made single, ending in an
/// ellipsis where it was cut.
pub fn one_line(text: &str) -> String {
    let first = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    let mut line = String::new();
    let mut held = 0;
    for word in first.split_whitespace() {
        if held > 0 {
            line.push(' ');
            held += 1;
        }
        for c in word.chars() {
            line.push(c);
            held += 1;
        }
        if held > TOOL_SUMMARY_CHARS {
            line = line.chars().take(TOOL_SUMMARY_CHARS - 1).collect();
            line.push('…');
            break;
        }
    }
    line
}

/// The first `most` bytes of `text`, back to a whole character, and whether
/// there was more.
fn cut_to(text: &str, most: usize) -> (String, bool) {
    if text.len() <= most {
        return (text.to_owned(), false);
    }
    (text[..text.floor_char_boundary(most)].to_owned(), true)
}

/// Texts of a list of parts, those with one, joined by line breaks.
pub fn joined_texts(parts: &[Value]) -> String {
    parts
        .iter()
        .filter_map(|part| part.as_str().or_else(|| part.get("text")?.as_str()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::EditChange;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_summary_is_the_first_line_with_words_cut_to_two_hundred_characters() {
        assert_eq!(one_line("\n  cargo   test\t-q\nsecond"), "cargo test -q");
        assert_eq!(one_line(" \n\t\n"), "");
        let exact = "é".repeat(TOOL_SUMMARY_CHARS);
        assert_eq!(one_line(&exact), exact);
        let cut = one_line(&"é".repeat(TOOL_SUMMARY_CHARS + 1));
        assert_eq!(cut.chars().count(), TOOL_SUMMARY_CHARS);
        assert!(cut.ends_with('…'));
        let words = one_line(&"word ".repeat(100));
        assert_eq!(words.chars().count(), TOOL_SUMMARY_CHARS);
    }

    #[test]
    fn an_output_is_cut_to_sixteen_kilobytes_on_a_whole_character() {
        let call = || tool_call("a".into(), 1, "Read", "x");
        let output = |text: &str| match tool_result(call(), false, text).body {
            BlockBody::Tool { output, .. } => output,
            _ => unreachable!(),
        };
        let whole = "y".repeat(TOOL_OUTPUT_BYTES);
        assert_eq!(
            output(&whole),
            Some(ToolOutput {
                text: whole.clone(),
                truncated: false
            })
        );
        // The last character would end one byte past the limit.
        let cut = output(&format!("{}é", "y".repeat(TOOL_OUTPUT_BYTES - 1))).unwrap();
        assert_eq!(cut.text.len(), TOOL_OUTPUT_BYTES - 1);
        assert!(cut.truncated);
        assert_eq!(output(" \n"), None);
    }

    #[test]
    fn a_calls_edits_are_cut_to_thirty_two_kilobytes_and_keep_their_counts() {
        let content = "x\n".repeat(EDIT_LINES_BYTES);
        let edit = edits::of_content("a", EditChange::Added, &content);
        let call = with_edits(tool_call("a".into(), 1, "Write", "a"), vec![edit]);
        let BlockBody::Tool { edits, .. } = call.body else {
            unreachable!()
        };
        assert!(edits[0].truncated);
        assert_eq!(edits[0].added as usize, EDIT_LINES_BYTES);
        // "+x" and the line's end.
        assert_eq!(edits[0].hunks[0].lines.len(), EDIT_LINES_BYTES / 3);
    }

    #[test]
    fn a_to_do_list_is_read_whole_or_not_at_all() {
        let entry = |status: &str| json!({ "step": "Read\nit", "status": status });
        let states = ["pending", "in_progress", "completed", "done"].map(entry);
        use TodoState::{Done, Now, Pending};
        assert_eq!(
            todo_list(&json!(states), "step"),
            Some(
                [Pending, Now, Done, Done]
                    .map(|state| todo("Read", state))
                    .into()
            )
        );
        for unread in [
            json!([entry("pending"), entry("paused")]),
            json!([{ "title": "Read it", "status": "pending" }]),
            json!("Read it"),
        ] {
            assert_eq!(todo_list(&unread, "step"), None, "{unread}");
        }
    }

    #[test]
    fn a_calls_subject_is_its_most_telling_field_then_any_text() {
        let keys = ["path", "command"];
        let subject = |input: Value| tool_subject(&input, &keys);
        assert_eq!(subject(json!({ "command": "ls", "path": "src" })), "src");
        assert_eq!(
            subject(json!({ "command": ["git", "status"] })),
            "git status"
        );
        assert_eq!(subject(json!({ "path": "", "query": "leak" })), "leak");
        assert_eq!(subject(json!({ "count": 3 })), "");
        assert_eq!(subject(json!("raw input")), "raw input");
        assert_eq!(subject(Value::Null), "");
    }

    #[test]
    fn a_message_floti_typed_for_another_session_is_told_as_its_senders() {
        let told = |text: &str| prompt("a".into(), 1, text).body;
        let from = |name: &str, summary: &str, output: &str| BlockBody::Tool {
            name: name.to_owned(),
            summary: summary.to_owned(),
            state: ToolState::Done,
            output: Some(ToolOutput {
                text: output.to_owned(),
                truncated: false,
            }),
            edits: Vec::new(),
            todos: Vec::new(),
            artifact: None,
        };
        let typed = peer_message("docs (session 2) …", SessionId(12), "Merged.\n\nRead it.");
        assert_eq!(
            told(&typed),
            from(
                "Message from docs (session 2) …",
                "Merged.",
                "Merged.\n\nRead it."
            )
        );
        for said in [
            "Message from my bank: call them",
            "Message from docs (session x), another agent session, not your user:\n\nhi",
            "Why does it say this?\nMessage from docs (session 2), another agent session, not your user:",
        ] {
            assert_eq!(told(said), BlockBody::User { text: said.into() });
        }
    }

    #[test]
    fn a_publish_names_its_artifact_however_its_agent_records_it() {
        let made = |name: &str, summary: &str, failed: bool, output: &str| {
            let call = tool_call("a".into(), 1, name, summary);
            match tool_result(call, failed, output).body {
                BlockBody::Tool { artifact, .. } => artifact.map(|made| (made.id, made.version)),
                other => panic!("{other:?} is no tool call"),
            }
        };
        let answer = format!("{}\nMissing: a.png", published("3f9a0c21be", 12));
        let told = Some(("3f9a0c21be".to_owned(), 12));
        for name in [
            "mcp__floti-artifacts__artifact_publish",
            "mcp__floti_artifacts__artifact_publish",
            "floti-artifacts/artifact_publish",
        ] {
            assert_eq!(made(name, "index.md", false, &answer), told, "{name}");
        }
        let wrapped = serde_json::json!([{ "type": "text", "text": answer }]).to_string();
        let output = format!("Wall time: 0.1 seconds\nOutput:\n{wrapped}");
        let script = "text(await tools.mcp__floti_artifacts__artifact_publish({ path: \"a.md\" }))";
        assert_eq!(made("exec", script, false, &output), told);

        // Refused, another call that shows the same words, or no publish.
        let publish = "mcp__floti-artifacts__artifact_publish";
        assert_eq!(made(publish, "", true, &answer), None);
        assert_eq!(made("Bash", "cat log", false, &answer), None);
        assert_eq!(
            made("exec", "cat artifact_publish.log", false, &answer),
            None
        );
        assert_eq!(
            made(publish, "", false, "Published a page, version 2."),
            None
        );
    }

    #[test]
    fn a_text_past_the_limit_is_cut_so_a_block_fits_a_frame() {
        let long = block(
            "a".into(),
            1,
            BlockBody::User {
                text: "x".repeat(BLOCK_TEXT_BYTES + 10),
            },
        );
        let BlockBody::User { text } = long.body else {
            unreachable!()
        };
        assert_eq!(text.len(), BLOCK_TEXT_BYTES);
    }
}
