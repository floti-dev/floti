//! Claude Code's transcript as the blocks of a live conversation.
//!
//! The rows [`super::history`] takes as somebody's turn are read here, each
//! content block one block, named by its row's `uuid` and its place in the
//! row. A `tool_use` runs until the `tool_result` naming its id arrives in a
//! later `user` row. Besides what history skips, a subagent's rows
//! (`isSidechain`) and the summary Claude Code writes when it compacts its
//! context (`isCompactSummary`) are not this conversation's turns.
//!
//! **What history does not take.** A message that reached the agent while it
//! worked is recorded as an `attachment` row (`queued_command`), another
//! session's as an `isMeta` row, and a command Claude Code answers itself,
//! with its output, as a `system` row (`local_command`).
//!
//! **Not everything given to the agent as its user is the person's.** The
//! record's `origin.kind` says who sent it. A background task's notice, a
//! message from another session and a command's output are each told as a
//! tool call with its result ([`report`]), though the agent called no tool.
//! A record with no `origin`, from an older Claude Code, is a notice when its
//! text is one and nothing else.
//!
//! **What a call did is on its result's row**, in `toolUseResult`: for an
//! edit the change as hunks. A call that failed has a sentence there. The
//! to-do list is recorded whole only by `TodoWrite`; `TaskCreate` and
//! `TaskUpdate` each record one change to it, so the list is kept here.
//!
//! **A picture is an `image` part** with its base64 in the row: in a
//! `tool_result`'s content, or beside the text of what the person gave,
//! where the text may hold a tag for each (`[Image #1]`). `SendUserFile`
//! names the files the agent sent instead.
//!
//! **What runs in the background** is told by the result of the call that
//! started it: a shell's `backgroundTaskId`, also of one moved there later, a
//! `Monitor`'s `taskId`, or a subagent launched `async_launched` with its
//! `agentId`. A shell's result names the file it writes to
//! (`backgroundOutputPath`; before 2.1.337 it names none), and the others'
//! name none. It ended once a notice names it with a `<status>`, whichever it
//! is, or `TaskStop` stopped it. A notice is recorded as it is queued
//! (`queue-operation`), before the agent takes it as a turn. One with no
//! status is something a monitor saw. A monitor's timeout tells no status
//! either, so one that is not persistent ends by its `timeoutMs`. A
//! compaction adds to the same file, and loses none of it.
//!
//! **The model and the context** are on each answer's row: what its request
//! read, cached or not, is what the conversation takes, as Claude Code counts
//! it itself. A `compact_boundary` says what was left of it. No row says
//! what Claude Code counts it against ([`super::window`]).

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use floti_protocol::channels::sessions::{
    ArchiveRole, BackgroundTaskKind, BlockBody, ContextUse, ConversationBlock, DiffHunk,
    EditChange, FileEdit, ModelUse, TodoItem, TodoState,
};
use serde_json::Value;

use super::history::{TurnRow, row_with, turn_row};
use super::window::window_of;
use crate::agent::edits;
use crate::agent::live::{
    Background, BackgroundLog, BlockChange, Called, LineAt, RecordReader, block, joined_texts,
    message_from, parse_line, prompt, report, tell, todo, todo_list, todo_state, todos_bytes,
    tool_call, tool_result, tool_subject, value_bytes, with_edits, with_todos,
};
use crate::agent::pictures::{self, Picture};
use crate::conversation::weight;

/// Where an `image` part has its base64.
const PICTURE_DATA: &str = "/source/data";

/// What says what a tool was called on, the most telling first.
const SUBJECT_KEYS: [&str; 12] = [
    "file_path",
    "notebook_path",
    "command",
    "pattern",
    "path",
    "url",
    "query",
    "skill",
    "description",
    "subject",
    "name",
    "prompt",
];

#[derive(Default)]
pub(super) struct Reader {
    /// The rows taken, by `uuid`: a forked conversation copies its parent's.
    /// Each as a number, as a long conversation has very many.
    /// A queued message's own id too, so one recorded as a turn under that
    /// id as well is taken once.
    seen: HashSet<u64>,
    /// The calls with no result yet, by the id a result names.
    running: HashMap<String, Call>,
    /// The to-dos `TaskCreate` made, each by its id, as they stand now.
    tasks: Vec<(String, TodoItem)>,
    /// The reading began within the record, so there may be more to-dos.
    is_within: bool,
    /// A to-do list was left out for that.
    left_out: bool,
    background: BackgroundLog,
    using: ModelUse,
    /// The Claude Code that gave the last answer.
    version: Option<String>,
}

/// A call with no result yet.
#[derive(Clone)]
struct Call {
    block: ConversationBlock,
    /// The tool's name.
    tool: String,
    /// What it goes by if it runs in the background.
    called: Called,
    /// What a call that writes the to-do list was given.
    todo: Option<TodoCall>,
    /// The pictures it sends the person.
    sends: Vec<Picture>,
}

#[derive(Clone)]
struct TodoCall {
    tool: TodoTool,
    input: Value,
}

#[derive(Clone, Copy)]
enum TodoTool {
    /// `TodoWrite`: the whole list.
    Write,
    /// `TaskCreate`: one more, whose id is in the result.
    Create,
    /// `TaskUpdate`: a change to one.
    Update,
}

impl Reader {
    /// A reader that begins within a record.
    pub fn within() -> Self {
        Self {
            is_within: true,
            ..Self::default()
        }
    }

    /// The to-do list once `call` was carried out with `result`, or `None`
    /// where either is not as Claude Code records it.
    fn todos_after(&mut self, call: &TodoCall, result: &Value) -> Option<Vec<TodoItem>> {
        let given = |key: &str| call.input.get(key).and_then(Value::as_str);
        match call.tool {
            TodoTool::Write => return todo_list(call.input.get("todos")?, "content"),
            TodoTool::Create | TodoTool::Update if self.is_within => {
                self.left_out = true;
                return None;
            }
            TodoTool::Create => {
                let id = result.get("task")?.get("id")?.as_str()?;
                let made = todo(given("subject")?, TodoState::Pending);
                match self.tasks.iter_mut().find(|(held, _)| held == id) {
                    Some((_, task)) => *task = made,
                    None => self.tasks.push((id.to_owned(), made)),
                }
            }
            TodoTool::Update => {
                let id = given("taskId")?;
                let at = self.tasks.iter().position(|(held, _)| held == id)?;
                if result.get("success").and_then(Value::as_bool) == Some(false) {
                    return None;
                }
                if given("status") == Some("deleted") {
                    self.tasks.remove(at);
                } else {
                    let task = &mut self.tasks[at].1;
                    if let Some(status) = given("status") {
                        task.state = todo_state(status)?;
                    }
                    if let Some(subject) = given("subject") {
                        *task = todo(subject, task.state);
                    }
                }
            }
        }
        Some(self.tasks.iter().map(|(_, task)| task.clone()).collect())
    }

    /// Takes what `call`, answered with `result` at `at`, started in the
    /// background or stopped there.
    fn background_after(&mut self, call: &Call, result: &Value, at: u64) {
        let says = |key: &str| result.get(key).and_then(Value::as_str);
        let command = BackgroundTaskKind::Command;
        if let Some(id) = says("backgroundTaskId") {
            let output = says("backgroundOutputPath");
            self.background
                .started(id, command, &call.called, at, None, output);
        } else if says("status") == Some("async_launched") {
            if let Some(id) = says("agentId") {
                let named = says("description").map(Called::named);
                let called = named.as_ref().unwrap_or(&call.called);
                self.background
                    .started(id, BackgroundTaskKind::Agent, called, at, None, None);
            }
        } else if call.tool == "Monitor" {
            if let Some(id) = says("taskId") {
                let lasts = result
                    .get("timeoutMs")
                    .and_then(Value::as_u64)
                    .filter(|_| !marked(result, "persistent"));
                let ends_by = lasts.map(|lasts| at.saturating_add(lasts));
                self.background
                    .started(id, command, &call.called, at, ends_by, None);
            }
        } else if call.tool == "TaskStop"
            && let Some(id) = says("task_id")
        {
            self.background.ended(id);
        }
    }

    /// Takes the model that gave the answer `value` and what its request read.
    /// What Claude Code says in a model's place, such as an error, has neither.
    fn answered_by(&mut self, value: &Value) {
        let said = |key: &str| value.get("message")?.get(key);
        let Some(model) = said("model").and_then(Value::as_str) else {
            return;
        };
        if model.starts_with('<') || marked(value, "isApiErrorMessage") {
            return;
        }
        let asked = value.get("requestedModel").and_then(Value::as_str);
        let read = |key: &str| said("usage")?.get(key)?.as_u64();
        let context = read("input_tokens").map(|fresh| {
            let cached = ["cache_creation_input_tokens", "cache_read_input_tokens"]
                .into_iter()
                .filter_map(read)
                .fold(0, u64::saturating_add);
            let tokens = fresh.saturating_add(cached);
            ContextUse {
                tokens,
                // One that holds more is not the size it is known by.
                window: window_of(model, asked).filter(|window| tokens <= *window),
            }
        });
        self.version = value
            .get("version")
            .and_then(Value::as_str)
            .map(str::to_owned);
        self.using = ModelUse {
            model: Some(model.to_owned()),
            context,
        };
    }

    /// Takes what a compaction, `value`, left of the context: nothing is known
    /// of it until the next answer where the row does not say.
    fn compacted(&mut self, value: &Value) {
        let left = value
            .get("compactMetadata")
            .and_then(|told| told.get("postTokens")?.as_u64());
        let context = self.using.context.take();
        self.using.context = left.map(|tokens| ContextUse {
            tokens,
            window: context
                .and_then(|before| before.window)
                .filter(|window| tokens <= *window),
        });
    }

    /// Whether the row or message `id` was not taken before. It is now.
    fn is_new(&mut self, id: &str) -> bool {
        let mut hasher = DefaultHasher::new();
        id.hash(&mut hasher);
        self.seen.insert(hasher.finish())
    }

    /// Takes the ends the notice `text` tells of: one notice may name several
    /// tasks.
    fn background_told(&mut self, text: &str) {
        let head = notice_head(text);
        if element(head, "status").is_none() {
            return;
        }
        for (_, rest) in head
            .match_indices("<task-id>")
            .map(|(at, tag)| head.split_at(at + tag.len()))
        {
            if let Some((id, _)) = rest.split_once("</task-id>") {
                self.background.ended(id.trim());
            }
        }
    }
}

impl RecordReader for Reader {
    fn line(&mut self, at: LineAt, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(value) = parse_line(line) else {
            return;
        };
        if marked(&value, "isSidechain") || marked(&value, "isCompactSummary") {
            return;
        }
        if let Some(text) = queued_notice(&value) {
            self.background_told(text);
            return;
        }
        if value.get("subtype").and_then(Value::as_str) == Some("compact_boundary") {
            let uuid = value.get("uuid").and_then(Value::as_str);
            if uuid.is_none_or(|uuid| self.is_new(uuid)) {
                self.compacted(&value);
            }
            return;
        }
        let Some(Given {
            row,
            sender,
            queued,
        }) = given(&value)
        else {
            return;
        };
        if !self.is_new(row.uuid) {
            return;
        }
        if let Some(queued) = queued
            && !self.is_new(queued)
        {
            return;
        }
        if row.role == ArchiveRole::Assistant {
            self.answered_by(&value);
        }
        let id = |n: usize| format!("{}:{n}", row.uuid);
        let sent = match sender {
            Sender::Person => None,
            Sender::Task(origin) => {
                let text = whole(row.content);
                self.background_told(&text);
                Some(notice(id(0), row.at, origin, &text))
            }
            Sender::Peer(origin) => Some(peer(id(0), row.at, origin, &whole(row.content))),
        };
        if let Some(sent) = sent {
            changes.push(BlockChange::New(sent));
            return;
        }
        // Where the row's content is in the line, for the pictures in it.
        let under = match value.get("type").and_then(Value::as_str) {
            Some("attachment") => "/attachment/prompt",
            _ => "/message/content",
        };
        let attached = match row.role {
            ArchiveRole::User => pictures::recorded_in(row.content, under, PICTURE_DATA, at),
            ArchiveRole::Assistant => Vec::new(),
        };
        let said = |n: usize, text: &str| match row.role {
            ArchiveRole::User if attached.is_empty() => typed(id(n), row.at, text),
            ArchiveRole::User => typed(id(n), row.at, pictures::without_tags(text)),
            ArchiveRole::Assistant => {
                let text = text.trim().to_owned();
                (!text.is_empty()).then(|| block(id(n), row.at, BlockBody::Assistant { text }))
            }
        };
        if let Some(text) = row.content.as_str() {
            changes.extend(said(0, text).map(BlockChange::New));
            return;
        }
        let first = changes.len();
        for (n, part) in row.content.as_array().into_iter().flatten().enumerate() {
            let field = |key: &str| part.get(key).and_then(Value::as_str);
            let new = match (field("type"), row.role) {
                (Some("text"), _) => field("text").and_then(|text| said(n, text)),
                (Some("thinking"), ArchiveRole::Assistant) => field("thinking")
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(|text| {
                        let text = text.to_owned();
                        block(id(n), row.at, BlockBody::Thinking { text })
                    }),
                (Some("tool_use"), ArchiveRole::Assistant) => {
                    let subject =
                        tool_subject(part.get("input").unwrap_or(&Value::Null), &SUBJECT_KEYS);
                    let name = field("name").unwrap_or("tool");
                    let call = tool_call(id(n), row.at, name, &subject);
                    if let Some(named) = field("id") {
                        let running = Call {
                            block: call.clone(),
                            tool: name.to_owned(),
                            called: Called::of(
                                part.get("input").unwrap_or(&Value::Null),
                                "description",
                                "command",
                            ),
                            todo: todo_call(name, part.get("input")),
                            sends: sent_pictures(name, part.get("input")),
                        };
                        self.running.insert(named.to_owned(), running);
                    }
                    Some(call)
                }
                (Some("tool_result"), ArchiveRole::User) => {
                    if let Some(call) =
                        field("tool_use_id").and_then(|named| self.running.remove(named))
                    {
                        let failed = part.get("is_error").and_then(Value::as_bool) == Some(true);
                        let result = value.get("toolUseResult").unwrap_or(&Value::Null);
                        self.background_after(&call, result, row.at);
                        let output = match part.get("content") {
                            Some(Value::String(text)) => text.clone(),
                            Some(Value::Array(parts)) => joined_texts(parts),
                            _ => String::new(),
                        };
                        let mut pictures = part.get("content").map_or_else(Vec::new, |parts| {
                            let under = format!("{under}/{n}/content");
                            pictures::recorded_in(parts, &under, PICTURE_DATA, at)
                        });
                        let mut block = tool_result(call.block, failed, &output);
                        if !failed {
                            block = with_edits(block, edited(result).into_iter().collect());
                            if let Some(todos) =
                                call.todo.and_then(|call| self.todos_after(&call, result))
                            {
                                block = with_todos(block, todos);
                            }
                            pictures.extend(call.sends);
                        }
                        tell(BlockChange::Changed, block, pictures, changes);
                    }
                    None
                }
                _ => None,
            };
            changes.extend(new.map(BlockChange::New));
        }
        if attached.is_empty() {
            return;
        }
        // They go with the row's first text, or stand alone where it has none.
        let text = (first..changes.len())
            .find(|&n| matches!(changes[n], BlockChange::New(_)))
            .map(|n| changes.remove(n));
        let block = match text {
            Some(BlockChange::New(block)) => block,
            _ => {
                let parts = row.content.as_array().into_iter().flatten();
                let place = parts
                    .take_while(|part| part.pointer(PICTURE_DATA).is_none())
                    .count();
                let text = String::new();
                block(id(place), row.at, BlockBody::User { text })
            }
        };
        let after = changes.split_off(first);
        tell(BlockChange::New, block, attached, changes);
        changes.extend(after);
    }

    fn fork(&self) -> Box<dyn RecordReader> {
        Box::new(Self {
            running: self.running.clone(),
            tasks: self.tasks.clone(),
            is_within: self.is_within,
            ..Self::default()
        })
    }

    fn bytes(&self) -> usize {
        let running = self.running.iter().map(|(id, call)| {
            let todo = call.todo.as_ref();
            size_of::<Call>()
                + id.len()
                + weight(&call.block)
                + call.tool.len()
                + call.called.bytes()
                + todo.map_or(0, |todo| value_bytes(&todo.input))
                + call.sends.iter().map(Picture::bytes).sum::<usize>()
        });
        let tasks = self.tasks.iter().map(|(id, task)| {
            size_of::<String>() + id.len() + todos_bytes(std::slice::from_ref(task))
        });
        size_of::<u64>() * self.seen.len()
            + running.chain(tasks).sum::<usize>()
            + self.background.bytes()
    }

    fn left_out(&self) -> bool {
        self.left_out
    }

    fn background(&self) -> Option<Vec<Background>> {
        Some(self.background.running())
    }

    fn using(&self) -> ModelUse {
        self.using.clone()
    }

    fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}

/// The notice Claude Code queued for the agent, where the row `value` is that.
fn queued_notice(value: &Value) -> Option<&str> {
    let says = |key: &str| value.get(key).and_then(Value::as_str);
    (says("type") == Some("queue-operation") && says("operation") == Some("enqueue"))
        .then(|| says("content"))?
        .filter(|text| text.trim_start().starts_with("<task-notification>"))
}

/// The pictures among the files a call of the tool `name` with `input` sends
/// the person.
fn sent_pictures(name: &str, input: Option<&Value>) -> Vec<Picture> {
    input
        .filter(|_| name == "SendUserFile")
        .and_then(|input| input.get("files")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(|file| pictures::named(file.as_str()?))
        .collect()
}

/// The call of the tool `name` with `input`, where it writes the to-do list.
fn todo_call(name: &str, input: Option<&Value>) -> Option<TodoCall> {
    let tool = match name {
        "TodoWrite" => TodoTool::Write,
        "TaskCreate" => TodoTool::Create,
        "TaskUpdate" => TodoTool::Update,
        _ => return None,
    };
    Some(TodoCall {
        tool,
        input: input?.clone(),
    })
}

/// What a call changed, from its `toolUseResult`. A file it created has its
/// content there and no hunks. `None` for a result that is no edit's.
fn edited(result: &Value) -> Option<FileEdit> {
    let text = |key: &str| result.get(key)?.as_str();
    let path = text("filePath")?;
    let hunks = result
        .get("structuredPatch")?
        .as_array()?
        .iter()
        .map(hunk)
        .collect::<Option<Vec<_>>>()?;
    let created = text("type") == Some("create");
    if created && hunks.is_empty() {
        return Some(edits::of_content(path, EditChange::Added, text("content")?));
    }
    let mut edit = edits::of_hunks(path, hunks)?;
    if created {
        edit.change = EditChange::Added;
    }
    Some(edit)
}

fn hunk(recorded: &Value) -> Option<DiffHunk> {
    let start = |key: &str| u32::try_from(recorded.get(key)?.as_u64()?).ok();
    let lines = recorded.get("lines")?.as_array()?.iter();
    Some(DiffHunk {
        old_start: start("oldStart"),
        new_start: start("newStart"),
        lines: lines
            .map(|line| line.as_str().map(str::to_owned))
            .collect::<Option<_>>()?,
    })
}

/// Who sent what a row gives, with the record's `origin` where it has one.
#[derive(Clone, Copy)]
enum Sender<'a> {
    /// The person, or the agent itself.
    Person,
    /// Claude Code, telling what a background task came to.
    Task(&'a Value),
    /// Another session or agent.
    Peer(&'a Value),
}

/// A row this conversation shows.
struct Given<'a> {
    row: TurnRow<'a>,
    sender: Sender<'a>,
    /// A queued message's own id.
    queued: Option<&'a str>,
}

fn marked(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool) == Some(true)
}

/// A transcript row as something given to the agent or said by it, or `None`
/// for every other row.
fn given(value: &Value) -> Option<Given<'_>> {
    let turn = || {
        Some(Given {
            row: turn_row(value)?,
            sender: Sender::Person,
            queued: None,
        })
    };
    match value.get("type")?.as_str()? {
        "user" => {
            let content = value.get("message")?.get("content")?;
            let sender = match sender(value.get("origin"), content) {
                // Claude Code marks another session's message `isMeta`.
                Some(sender @ Sender::Peer(_)) => sender,
                Some(sender @ Sender::Task(_)) if !marked(value, "isMeta") => sender,
                _ => return turn(),
            };
            Some(Given {
                row: row_with(value, ArchiveRole::User, content)?,
                sender,
                queued: None,
            })
        }
        "attachment" => {
            let attachment = value.get("attachment")?;
            if attachment.get("type")?.as_str()? != "queued_command" {
                return None;
            }
            let content = attachment.get("prompt")?;
            let sender = sender(value.get("origin").or(attachment.get("origin")), content)?;
            let meta = marked(value, "isMeta") || marked(attachment, "isMeta");
            if meta && !matches!(sender, Sender::Peer(_)) {
                return None;
            }
            Some(Given {
                row: row_with(value, ArchiveRole::User, content)?,
                sender,
                queued: attachment.get("source_uuid").and_then(Value::as_str),
            })
        }
        "system" => {
            let content = value.get("content")?;
            let text = content.as_str()?;
            let shown = value.get("subtype")?.as_str()? == "local_command"
                && !marked(value, "isMeta")
                && (command(text).is_some() || command_output(text).is_some());
            if !shown {
                return None;
            }
            Some(Given {
                row: row_with(value, ArchiveRole::User, content)?,
                sender: Sender::Person,
                queued: None,
            })
        }
        _ => turn(),
    }
}

/// Who `origin` says sent `content`, or `None` for a sender not known here.
fn sender<'a>(origin: Option<&'a Value>, content: &Value) -> Option<Sender<'a>> {
    match origin.and_then(|origin| Some((origin, origin.get("kind")?.as_str()?))) {
        Some((_, "human")) => Some(Sender::Person),
        Some((origin, "task-notification")) => Some(Sender::Task(origin)),
        Some((origin, "peer")) => Some(Sender::Peer(origin)),
        Some(_) => None,
        None if is_notice(&whole(content)) => Some(Sender::Task(&Value::Null)),
        None => Some(Sender::Person),
    }
}

/// All the text of a row's content.
fn whole(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => joined_texts(parts),
        _ => String::new(),
    }
}

/// Whether `text` is one background task's notice and nothing else.
fn is_notice(text: &str) -> bool {
    text.trim()
        .strip_prefix("<task-notification>")
        .and_then(|rest| rest.strip_suffix("</task-notification>"))
        .is_some_and(|inner| !inner.contains("<task-notification>"))
}

/// A notice up to what its task reported, which may hold any tag.
fn notice_head(text: &str) -> &str {
    ["<result>", "<event>"]
        .iter()
        .filter_map(|tag| text.find(tag))
        .min()
        .map_or(text, |from| &text[..from])
}

/// What a background task came to. Its notice is
/// `<task-notification>` around a `<status>`, a `<summary>` and, where the
/// task has something to say, a `<result>` or a monitor's `<event>`, each
/// escaped as XML text.
fn notice(id: String, at: u64, origin: &Value, text: &str) -> ConversationBlock {
    let head = notice_head(text);
    let says = |of: &str, tag: &str| {
        element(of, tag)
            .map(|inner| unescaped(inner.trim()))
            .filter(|inner| !inner.is_empty())
    };
    let summary = says(head, "summary").unwrap_or_else(|| "Background task".to_owned());
    let failed = matches!(
        element(head, "status").map(str::trim),
        Some("failed" | "killed" | "stopped")
    );
    let output = says(text, "result").or_else(|| says(text, "event"));
    // `MCP task <id> (<server>/<tool>) completed.`: the id says nothing.
    let mcp_tool = origin
        .get("mcpTask")
        .and_then(|task| task.get("description")?.as_str())
        .or_else(|| {
            let (_, rest) = summary.strip_prefix("MCP task ")?.split_once('(')?;
            Some(rest.split_once(')')?.0)
        });
    report(
        id,
        at,
        "Background task",
        mcp_tool.unwrap_or(&summary),
        failed,
        output.as_deref().unwrap_or(&summary),
    )
}

/// A message Claude Code brought from another session, or from an agent this
/// one started.
fn peer(id: String, at: u64, origin: &Value, text: &str) -> ConversationBlock {
    let says = |key: &str| {
        origin
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|said| !said.is_empty())
    };
    let name = says("name").unwrap_or("another session");
    let body = says("body")
        .or_else(|| element(text, "cross-session-message"))
        .or_else(|| element(text, "agent-message"))
        .unwrap_or(text);
    message_from(id, at, name, body.trim())
}

/// What the person gave the agent, or what stands in the record as theirs: a
/// slash command as they typed it, what a command answered, and a message
/// Floti typed in for another session.
fn typed(id: String, at: u64, text: &str) -> Option<ConversationBlock> {
    if let Some(output) = command_output(text) {
        let output = output.trim();
        return (!output.is_empty())
            .then(|| report(id, at, "Command output", output, false, output));
    }
    if let Some(text) = command(text) {
        return Some(block(id, at, BlockBody::User { text }));
    }
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // A message Floti types in for another session is recorded as one paste.
    // With anything typed around it, it is the person's own.
    let shown = without_paste_tags(text);
    let shown = shown.trim();
    if shown.is_empty() {
        return None;
    }
    let whole = matches!(first_paste(text), None | Some(("", _, "")));
    Some(if whole {
        prompt(id, at, shown)
    } else {
        let text = shown.to_owned();
        block(id, at, BlockBody::User { text })
    })
}

/// `text` with what was pasted into it in place, without the tags Claude Code
/// records around each paste. A tag inside a paste is part of what was pasted
/// and stays.
fn without_paste_tags(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, pasted, after)) = first_paste(rest) {
        shown.push_str(before);
        shown.push_str(pasted);
        rest = after;
    }
    shown.push_str(rest);
    shown
}

/// What comes before the first paste in `text`, the paste, and what comes
/// after it. Claude Code writes a paste as `<pasted_content id="1f">`, the
/// text on lines of its own, and `</pasted_content id="1f">`: the closing tag
/// repeats the id, and one with another id closes nothing.
fn first_paste(text: &str) -> Option<(&str, &str, &str)> {
    const OPEN: &str = "<pasted_content id=\"";
    text.match_indices(OPEN).find_map(|(from, _)| {
        let (id, inner) = text[from + OPEN.len()..].split_once("\">")?;
        if id.contains(['"', '<', '>', '\n']) {
            return None;
        }
        let (pasted, after) = inner.split_once(&format!("</pasted_content id=\"{id}\">"))?;
        let pasted = pasted.strip_prefix('\n').unwrap_or(pasted);
        let pasted = pasted.strip_suffix('\n').unwrap_or(pasted);
        Some((&text[..from], pasted, after))
    })
}

/// `/name args`, where `text` is the record of a slash command.
fn command(text: &str) -> Option<String> {
    let text = text.trim();
    if !["<command-name>", "<command-message>"]
        .iter()
        .any(|tag| text.starts_with(tag))
    {
        return None;
    }
    let name = element(text, "command-name")?.trim();
    let args = element(text, "command-args").unwrap_or_default().trim();
    Some(
        format!("/{} {args}", name.trim_start_matches('/'))
            .trim_end()
            .to_owned(),
    )
}

/// What a slash command answered, where `text` is the record of that.
fn command_output(text: &str) -> Option<&str> {
    let text = text.trim();
    text.starts_with("<local-command-stdout>")
        .then(|| element(text, "local-command-stdout"))?
}

/// What is inside the first `tag` of `text`, whatever attributes it has, to
/// where the last one closes.
fn element<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let (from, _) = text
        .match_indices(&open)
        .find(|(at, _)| text[at + open.len()..].starts_with(['>', ' ']))?;
    let rest = &text[from..];
    let inner = &rest[rest.find('>')? + 1..];
    Some(&inner[..inner.rfind(&format!("</{tag}"))?])
}

/// XML text as it reads.
fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use std::slice;

    use base64::Engine as _;
    use floti_protocol::channels::sessions::{BlockPicture, ToolOutput, ToolState};
    use serde_json::json;

    use super::*;
    use crate::agent::live::peer_message;
    use crate::agent::pictures::PictureAt;
    use crate::session::SessionId;
    use crate::testkit::pictures::png;

    fn row(kind: &str, uuid: &str, content: Value) -> Value {
        json!({
            "type": kind,
            "uuid": uuid,
            "timestamp": "2026-10-09T08:53:20.000Z",
            "message": { "content": content },
        })
    }

    fn read(reader: &mut Reader, rows: &[Value]) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        for row in rows {
            reader.line(LineAt::default(), row.to_string().as_bytes(), &mut changes);
        }
        changes
    }

    fn new(id: &str, body: BlockBody) -> BlockChange {
        BlockChange::New(ConversationBlock {
            id: id.to_owned(),
            at: 1_791_536_000_000,
            body,
            pictures: Vec::new(),
        })
    }

    #[test]
    fn each_content_block_is_a_block_named_by_its_row_and_place() {
        let read = read(
            &mut Reader::default(),
            &[
                row("user", "u1", json!("fix the leak")),
                row(
                    "assistant",
                    "a1",
                    json!([
                        { "type": "thinking", "thinking": "", "signature": "x" },
                        { "type": "thinking", "thinking": "The handle leaks." },
                        { "type": "text", "text": "**Found it.**" },
                    ]),
                ),
            ],
        );
        assert_eq!(
            read,
            [
                new(
                    "u1:0",
                    BlockBody::User {
                        text: "fix the leak".into()
                    }
                ),
                new(
                    "a1:1",
                    BlockBody::Thinking {
                        text: "The handle leaks.".into()
                    }
                ),
                new(
                    "a1:2",
                    BlockBody::Assistant {
                        text: "**Found it.**".into()
                    }
                ),
            ]
        );
    }

    #[test]
    fn a_tool_call_runs_until_the_result_that_names_it_arrives() {
        let mut reader = Reader::default();
        let calls = read(
            &mut reader,
            &[row(
                "assistant",
                "a1",
                json!([
                    { "type": "tool_use", "id": "t1", "name": "Read", "input": { "file_path": "src/main.rs", "limit": 5 } },
                    { "type": "tool_use", "id": "t2", "name": "Bash", "input": { "command": "cargo test\n--lib", "description": "Run tests" } },
                ]),
            )],
        );
        let call = |name: &str, summary: &str, state, output: Option<&str>| BlockBody::Tool {
            name: name.to_owned(),
            summary: summary.to_owned(),
            state,
            output: output.map(|text| ToolOutput {
                text: text.to_owned(),
                truncated: false,
            }),
            edits: Vec::new(),
            todos: Vec::new(),
            artifact: None,
        };
        assert_eq!(
            calls,
            [
                new(
                    "a1:0",
                    call("Read", "src/main.rs", ToolState::Running, None)
                ),
                new("a1:1", call("Bash", "cargo test", ToolState::Running, None)),
            ]
        );
        // The results come out of order, one a list of parts, and one names
        // no call this conversation made.
        let results = read(
            &mut reader,
            &[
                row(
                    "user",
                    "u2",
                    json!([{ "type": "tool_result", "tool_use_id": "t2", "is_error": true, "content": "exit 1" }]),
                ),
                row(
                    "user",
                    "u3",
                    json!([
                        { "type": "tool_result", "tool_use_id": "t1", "content": [{ "type": "text", "text": "fn main() {}" }, { "type": "image" }] },
                        { "type": "tool_result", "tool_use_id": "other", "content": "x" },
                    ]),
                ),
            ],
        );
        let changed = |id: &str, body| {
            let BlockChange::New(block) = new(id, body) else {
                unreachable!()
            };
            BlockChange::Changed(block)
        };
        assert_eq!(
            results,
            [
                changed(
                    "a1:1",
                    call("Bash", "cargo test", ToolState::Failed, Some("exit 1"))
                ),
                changed(
                    "a1:0",
                    call("Read", "src/main.rs", ToolState::Done, Some("fn main() {}"))
                ),
            ]
        );
    }

    #[test]
    fn a_subagents_rows_meta_rows_a_compact_summary_and_a_row_seen_before_are_skipped() {
        let marked = |key: &str| {
            let mut row = row("user", key, json!("not a turn"));
            row[key] = json!(true);
            row
        };
        let once = row("user", "u1", json!("said once"));
        let read = read(
            &mut Reader::default(),
            &[
                marked("isSidechain"),
                marked("isMeta"),
                marked("isCompactSummary"),
                json!({ "type": "system", "uuid": "s" }),
                once.clone(),
                once,
            ],
        );
        assert_eq!(read.len(), 1, "{read:?}");
        let mut changes = Vec::new();
        Reader::default().line(
            LineAt::default(),
            b"{\"type\":\"user\", not json",
            &mut changes,
        );
        assert!(changes.is_empty());
    }

    /// An answer of `model`, whose request read `fresh` tokens and two cached
    /// parts of 1000.
    fn answer(uuid: &str, model: &str, fresh: u64) -> Value {
        let mut row = row("assistant", uuid, json!([{ "type": "text", "text": "ok" }]));
        row["message"]["model"] = json!(model);
        row["message"]["usage"] = json!({
            "input_tokens": fresh, "output_tokens": 900,
            "cache_creation_input_tokens": 1000, "cache_read_input_tokens": 1000,
        });
        row
    }

    #[test]
    fn the_model_and_context_follow_each_answer_and_a_compaction_but_no_subagent() {
        let mut reader = Reader::default();
        let mut after = |row: Value| {
            read(&mut reader, &[row]);
            let ModelUse { model, context } = reader.using();
            (
                model,
                context.map(|context| (context.tokens, context.window)),
            )
        };
        let at = |model: &str, tokens: u64, window: Option<u64>| {
            (Some(model.to_owned()), Some((tokens, window)))
        };
        assert_eq!(after(row("user", "u1", json!("hi"))), (None, None));
        let opus = at("claude-opus-5", 84_000, Some(1_000_000));
        assert_eq!(after(answer("a1", "claude-opus-5", 82_000)), opus);

        let mut sub = answer("s1", "claude-haiku-4-5", 1);
        sub["isSidechain"] = json!(true);
        assert_eq!(after(sub), opus);
        assert_eq!(after(answer("e1", "<synthetic>", 0)), opus);
        let mut failed = answer("e2", "claude-opus-5", 0);
        failed["isApiErrorMessage"] = json!(true);
        assert_eq!(after(failed), opus);

        let haiku = at("claude-haiku-4-5-20251001", 100_000, Some(200_000));
        assert_eq!(
            after(answer("a2", "claude-haiku-4-5-20251001", 98_000)),
            haiku
        );
        // A row copied from before is not the latest.
        assert_eq!(after(answer("a1", "claude-opus-5", 82_000)), haiku);

        let boundary = |uuid: &str, told: Value| {
            json!({
                "type": "system", "subtype": "compact_boundary", "uuid": uuid,
                "content": "Conversation compacted", "compactMetadata": told,
            })
        };
        assert_eq!(
            after(boundary("c1", json!({ "postTokens": 9_000 }))),
            at("claude-haiku-4-5-20251001", 9_000, Some(200_000))
        );
        assert_eq!(
            after(boundary("c2", json!({ "trigger": "auto" }))),
            (Some("claude-haiku-4-5-20251001".to_owned()), None)
        );
        // More than its window is said to hold.
        assert_eq!(
            after(answer("a3", "claude-haiku-4-5", 300_000)),
            at("claude-haiku-4-5", 302_000, None)
        );
    }

    fn queued(uuid: &str, prompt: Value, origin: Value) -> Value {
        json!({
            "type": "attachment",
            "uuid": uuid,
            "timestamp": "2026-10-09T08:53:20.000Z",
            "attachment": {
                "type": "queued_command",
                "prompt": prompt,
                "origin": origin,
                "source_uuid": format!("{uuid}-queued"),
            },
        })
    }

    /// The block of the call of `name` with `input` once its result's row
    /// says `result`, `failed` or not.
    fn answered(
        reader: &mut Reader,
        n: usize,
        (name, input): (&str, Value),
        failed: bool,
        result: Value,
    ) -> (Vec<FileEdit>, Vec<TodoItem>) {
        let call =
            json!([{ "type": "tool_use", "id": n.to_string(), "name": name, "input": input }]);
        let said = json!([
            { "type": "tool_result", "tool_use_id": n.to_string(), "content": "ok", "is_error": failed },
        ]);
        let mut answer = row("user", &format!("r{n}"), said);
        answer["toolUseResult"] = result;
        let changes = read(reader, &[row("assistant", &format!("a{n}"), call), answer]);
        match changes.as_slice() {
            [BlockChange::New(_), BlockChange::Changed(block)] => match &block.body {
                BlockBody::Tool {
                    state,
                    output,
                    edits,
                    todos,
                    ..
                } => {
                    let wanted = if failed {
                        ToolState::Failed
                    } else {
                        ToolState::Done
                    };
                    assert_eq!(*state, wanted);
                    assert_eq!(output.as_ref().unwrap().text, "ok");
                    (edits.clone(), todos.clone())
                }
                other => panic!("{other:?} is no tool call"),
            },
            other => panic!("a call and its result, not {other:?}"),
        }
    }

    fn edits_of(failed: bool, result: Value) -> Vec<FileEdit> {
        answered(
            &mut Reader::default(),
            1,
            ("Edit", json!({})),
            failed,
            result,
        )
        .0
    }

    #[test]
    fn an_edits_hunks_come_with_its_result() {
        let patch = json!([{
            "oldStart": 4, "oldLines": 2, "newStart": 5, "newLines": 2,
            "lines": [" fn a() {", "-    1", "+    2", "\\ No newline at end of file"],
        }]);
        let hunk = DiffHunk {
            old_start: Some(4),
            new_start: Some(5),
            lines: vec![" fn a() {".into(), "-    1".into(), "+    2".into()],
        };
        let changed = FileEdit {
            path: "C:\\a b\\x.rs".into(),
            change: EditChange::Changed,
            moved_to: None,
            added: 1,
            removed: 1,
            hunks: vec![hunk],
            truncated: false,
        };
        let edit = json!({ "filePath": "C:\\a b\\x.rs", "oldString": "1", "newString": "2",
            "originalFile": null, "structuredPatch": patch, "replaceAll": false });
        assert_eq!(edits_of(false, edit), slice::from_ref(&changed));
        let written = json!({ "type": "update", "filePath": "C:\\a b\\x.rs", "content": "all of it",
            "structuredPatch": patch });
        assert_eq!(edits_of(false, written), [changed]);
    }

    #[test]
    fn a_file_a_write_created_is_all_added() {
        let created = json!({ "type": "create", "filePath": "x.rs", "content": "one\ntwo\n",
            "structuredPatch": [], "originalFile": null });
        assert_eq!(
            edits_of(false, created),
            [edits::of_content("x.rs", EditChange::Added, "one\ntwo\n")]
        );
    }

    #[test]
    fn a_failed_call_and_a_result_that_is_no_edit_give_the_plain_block() {
        assert_eq!(
            edits_of(true, json!("Error: String to replace not found")),
            []
        );
        for result in [
            Value::Null,
            json!({ "type": "text", "file": { "filePath": "x.rs" } }),
            json!({ "filePath": "x.rs", "structuredPatch": [{ "lines": [7] }] }),
            json!({ "filePath": "x.rs", "structuredPatch": [{ "lines": ["no sign"] }] }),
            json!({ "type": "create", "filePath": "x.rs", "structuredPatch": [] }),
        ] {
            assert_eq!(edits_of(false, result.clone()), [], "{result}");
        }
    }

    #[test]
    fn the_to_do_list_is_whole_after_each_task_call() {
        let mut reader = Reader::default();
        let mut n = 0;
        let mut after = |name: &str, input: Value, failed: bool, result: Value| {
            n += 1;
            answered(&mut reader, n, (name, input), failed, result).1
        };
        let made = |id: &str| json!({ "task": { "id": id, "subject": "as the result has it" } });
        let changed = json!({ "success": true });
        use TodoState::{Done, Now, Pending};

        let one = json!({ "subject": "Read", "description": "Read it all" });
        assert_eq!(
            after("TaskCreate", one, false, made("1")),
            [todo("Read", Pending)]
        );
        let two = json!({ "subject": "Write", "description": "" });
        assert_eq!(
            after("TaskCreate", two, false, made("2")),
            [todo("Read", Pending), todo("Write", Pending)]
        );
        let update = json!({ "taskId": "1", "status": "in_progress" });
        assert_eq!(
            after("TaskUpdate", update, false, changed.clone()),
            [todo("Read", Now), todo("Write", Pending)]
        );
        // Calls that change nothing give a plain block.
        for (input, failed, result) in [
            (
                json!({ "taskId": "1", "status": "completed" }),
                true,
                json!("Error: no"),
            ),
            (
                json!({ "taskId": "1", "status": "completed" }),
                false,
                json!({ "success": false }),
            ),
            (
                json!({ "taskId": "9", "status": "completed" }),
                false,
                changed.clone(),
            ),
            (
                json!({ "taskId": "1", "status": "paused" }),
                false,
                changed.clone(),
            ),
        ] {
            assert_eq!(after("TaskUpdate", input, failed, result), []);
        }
        let update = json!({ "taskId": "1", "status": "completed", "subject": "Read all" });
        assert_eq!(
            after("TaskUpdate", update, false, changed.clone()),
            [todo("Read all", Done), todo("Write", Pending)]
        );
        let update = json!({ "taskId": "1", "status": "deleted" });
        assert_eq!(
            after("TaskUpdate", update, false, changed),
            [todo("Write", Pending)]
        );
    }

    #[test]
    fn a_todo_write_gives_its_whole_list() {
        let input = json!({ "todos": [
            { "content": "Read", "status": "completed", "activeForm": "Reading" },
            { "content": "Write", "status": "in_progress", "activeForm": "Writing" },
        ] });
        let (_, todos) = answered(
            &mut Reader::default(),
            1,
            ("TodoWrite", input),
            false,
            json!({ "oldTodos": [], "newTodos": [] }),
        );
        assert_eq!(
            todos,
            [todo("Read", TodoState::Done), todo("Write", TodoState::Now)]
        );
    }

    fn from(mut row: Value, origin: Value) -> Value {
        row["origin"] = origin;
        row
    }

    fn told(name: &str, summary: &str, state: ToolState, output: &str) -> BlockBody {
        BlockBody::Tool {
            name: name.to_owned(),
            summary: summary.to_owned(),
            state,
            output: Some(ToolOutput {
                text: output.to_owned(),
                truncated: false,
            }),
            edits: Vec::new(),
            todos: Vec::new(),
            artifact: None,
        }
    }

    fn said(text: &str) -> BlockBody {
        BlockBody::User { text: text.into() }
    }

    #[test]
    fn a_background_tasks_notice_is_a_row_of_what_it_reported() {
        let task = json!({ "kind": "task-notification" });
        let build = |status: &str| {
            format!(
                "<task-notification>\n<task-id>b1</task-id>\n<output-file>C:\\out</output-file>\n<status>{status}</status>\n<summary>Background command \"Build &amp; test\" {status}</summary>\n</task-notification>"
            )
        };
        let wait = "<task-notification>\n<task-id>m1</task-id>\n<status>completed</status>\n<summary>MCP task m1 (docs/wait) completed.</summary>\n<result>one: &lt;status&gt;failed&lt;/status&gt;\ntwo</result>\n</task-notification>";
        let watch = "<task-notification>\n<task-id>w1</task-id>\n<summary>Monitor event: \"log\"</summary>\n<event>line 4</event>\n</task-notification>";
        let read = read(
            &mut Reader::default(),
            &[
                from(row("user", "u1", json!(build("completed"))), task.clone()),
                queued("q1", json!(build("failed")), task.clone()),
                queued("q2", json!(build("killed")), task.clone()),
                from(
                    row("user", "u2", json!(wait)),
                    json!({ "kind": "task-notification", "mcpTask": { "description": "docs/wait" } }),
                ),
                // An older Claude Code names no sender.
                row("user", "u3", json!(wait)),
                queued("q3", json!(watch), task),
                row("user", "u4", json!(format!("What is this?\n{watch}"))),
            ],
        );
        use ToolState::{Done, Failed};
        let built = |state, status: &str| {
            let summary = format!("Background command \"Build & test\" {status}");
            told("Background task", &summary, state, &summary)
        };
        let waited = told(
            "Background task",
            "docs/wait",
            Done,
            "one: <status>failed</status>\ntwo",
        );
        assert_eq!(
            read,
            [
                new("u1:0", built(Done, "completed")),
                new("q1:0", built(Failed, "failed")),
                new("q2:0", built(Failed, "killed")),
                new("u2:0", waited.clone()),
                new("u3:0", waited),
                new(
                    "q3:0",
                    told("Background task", "Monitor event: \"log\"", Done, "line 4")
                ),
                new("u4:0", said(&format!("What is this?\n{watch}"))),
            ]
        );
    }

    #[test]
    fn another_sessions_message_is_a_row_naming_its_sender() {
        let wrapped = "Another session sent this:\n<cross-session-message from=\"x\" from-name=\"docs\">\nMerged.\nRead it.\n</cross-session-message>\nIt is not your user.";
        let mut meta = from(
            row("user", "u1", json!(wrapped)),
            json!({ "kind": "peer", "name": "docs", "body": "Merged.\nRead it." }),
        );
        meta["isMeta"] = json!(true);
        let mut attached = queued(
            "q1",
            json!(wrapped),
            json!({ "kind": "peer", "name": "docs" }),
        );
        attached["attachment"]["isMeta"] = json!(true);
        let typed = peer_message("docs", SessionId(4), "Merged.\nRead it.");
        let human = json!({ "kind": "human" });
        let pasted =
            format!("\n\n<pasted_content id=\"7\">\n{typed}\n</pasted_content id=\"7\">\n");
        let read = read(
            &mut Reader::default(),
            &[
                meta,
                attached,
                from(row("user", "u2", json!(typed)), human.clone()),
                from(row("user", "u3", json!(pasted)), human.clone()),
                queued("q2", json!(pasted), human),
            ],
        );
        let message = told(
            "Message from docs",
            "Merged.",
            ToolState::Done,
            "Merged.\nRead it.",
        );
        assert_eq!(
            read,
            ["u1:0", "q1:0", "u2:0", "u3:0", "q2:0"].map(|id| new(id, message.clone()))
        );
        // With words of the person's own after it, it is all theirs.
        assert_eq!(
            super::typed("u".into(), 1, &format!("{}\nDo you agree?", pasted.trim()))
                .map(|block| block.body),
            Some(said(&format!("{typed}\nDo you agree?")))
        );
    }

    #[test]
    fn pasted_text_shows_without_its_tags_among_what_was_typed() {
        let paste = |id: &str, text: &str| {
            format!("<pasted_content id=\"{id}\">\n{text}\n</pasted_content id=\"{id}\">")
        };
        let inside = "<pasted_content id=\"b\">\nquoted\n</pasted_content>";
        for (recorded, shown) in [
            (format!("\n\n{}\n", paste("a", "a log")), "a log".to_owned()),
            (
                format!(
                    "Look at\n\n{}\nand at\n{}\nplease",
                    paste("a", "one\n\n  two"),
                    paste("b", "three")
                ),
                "Look at\n\none\n\n  two\nand at\nthree\nplease".to_owned(),
            ),
            // A tag in what was pasted is part of it.
            (paste("a", inside), inside.to_owned()),
            (paste("a", &paste("b", "quoted")), paste("b", "quoted")),
        ] {
            assert_eq!(
                super::typed("u".into(), 1, &recorded).map(|block| block.body),
                Some(said(&shown)),
                "{recorded}"
            );
        }
        // Tags that are not a pair are what was typed.
        for text in [
            "<pasted_content id=\"a\">\na log\n</pasted_content",
            "<pasted_content id=\"a\">\na log\n</pasted_content id=\"b\">",
            "what does <pasted_content id=\"a\"> mean?",
        ] {
            assert_eq!(
                super::typed("u".into(), 1, text).map(|block| block.body),
                Some(said(text))
            );
        }
        // A paste of nothing says nothing.
        assert_eq!(super::typed("u".into(), 1, &paste("a", "")), None);
    }

    #[test]
    fn a_message_sent_while_the_agent_works_is_the_persons_once_and_in_order() {
        let human = json!({ "kind": "human" });
        let mut meta = queued("q3", json!("a reminder"), Value::Null);
        meta["attachment"]["isMeta"] = json!(true);
        let mut subagents = queued("q4", json!("not here"), human.clone());
        subagents["isSidechain"] = json!(true);
        let read = read(
            &mut Reader::default(),
            &[
                row("user", "u1", json!("first")),
                queued("q1", json!("second"), human.clone()),
                row("user", "q1-queued", json!("second")),
                queued(
                    "q2",
                    json!([{ "type": "image" }, { "type": "text", "text": "third" }]),
                    human,
                ),
                meta,
                subagents,
                json!({
                    "type": "attachment", "uuid": "d", "timestamp": "2026-10-09T08:53:20.000Z",
                    "attachment": { "type": "date", "prompt": "today" },
                }),
            ],
        );
        assert_eq!(
            read,
            [
                new("u1:0", said("first")),
                new("q1:0", said("second")),
                new("q2:1", said("third")),
            ]
        );
    }

    fn image() -> Value {
        let data = base64::prelude::BASE64_STANDARD.encode(png(8, 6));
        json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": data } })
    }

    fn shown() -> BlockPicture {
        BlockPicture {
            media_type: "image/png".to_owned(),
            bytes: Some(png(8, 6).len() as u64),
            width: Some(8),
            height: Some(6),
        }
    }

    /// A block told with `pictures`, whose bytes are at `at`.
    fn pictured(
        told: fn(ConversationBlock) -> BlockChange,
        id: &str,
        body: BlockBody,
        pictures: Vec<BlockPicture>,
        at: &[PictureAt],
    ) -> [BlockChange; 2] {
        [
            BlockChange::Pictured {
                id: id.to_owned(),
                at: at.to_vec(),
            },
            told(ConversationBlock {
                id: id.to_owned(),
                at: 1_791_536_000_000,
                body,
                pictures,
            }),
        ]
    }

    fn recorded(pointer: &str) -> PictureAt {
        PictureAt::Recorded {
            line: LineAt::default(),
            pointer: pointer.to_owned(),
        }
    }

    #[test]
    fn the_pictures_a_person_gives_go_with_their_words() {
        let read = read(
            &mut Reader::default(),
            &[
                row(
                    "user",
                    "u1",
                    json!([
                        { "type": "text", "text": "[Image #1] [Image #2] which is newer?" },
                        image(),
                        image(),
                        { "type": "text", "text": "and why?" },
                    ]),
                ),
                queued("q1", json!([image()]), json!({ "kind": "human" })),
            ],
        );
        let expected = [
            pictured(
                BlockChange::New,
                "u1:0",
                said("which is newer?"),
                vec![shown(), shown()],
                &[
                    recorded("/message/content/1/source/data"),
                    recorded("/message/content/2/source/data"),
                ],
            )
            .to_vec(),
            vec![new("u1:3", said("and why?"))],
            pictured(
                BlockChange::New,
                "q1:0",
                said(""),
                vec![shown()],
                &[recorded("/attachment/prompt/0/source/data")],
            )
            .to_vec(),
        ]
        .concat();
        assert_eq!(read, expected);
    }

    #[test]
    fn a_calls_pictures_are_those_in_its_result_or_the_files_it_sent() {
        let dirs = crate::testkit::TestDirs::new();
        let path = |name: &str| dirs.root().join(name).to_string_lossy().into_owned();
        let files = json!({ "files": [path("a b.png"), path("page.html"), "c.png"] });
        let call = |id: &str, name: &str, input: &Value| json!({ "type": "tool_use", "id": id, "name": name, "input": input });
        let answered = |id: &str, failed: bool, content: Value| json!({ "type": "tool_result", "tool_use_id": id, "is_error": failed, "content": content });
        let changes = read(
            &mut Reader::default(),
            &[
                row(
                    "assistant",
                    "a1",
                    json!([
                        call("t1", "Read", &json!({ "file_path": "x.png" })),
                        call("t2", "SendUserFile", &files),
                        call("t3", "SendUserFile", &files),
                    ]),
                ),
                row(
                    "user",
                    "u1",
                    json!([
                        answered(
                            "t1",
                            false,
                            json!([{ "type": "text", "text": "one" }, image()])
                        ),
                        answered("t2", false, json!("sent")),
                        answered("t3", true, json!("no such file")),
                    ]),
                ),
            ],
        );
        let told: Vec<(&str, usize, Option<&[PictureAt]>)> = changes[3..]
            .iter()
            .map(|change| match change {
                BlockChange::Pictured { id, at } => (id.as_str(), at.len(), Some(at.as_slice())),
                BlockChange::Changed(block) => (block.id.as_str(), block.pictures.len(), None),
                BlockChange::New(block) => panic!("nothing new: {block:?}"),
            })
            .collect();
        assert_eq!(
            told,
            [
                (
                    "a1:0",
                    1,
                    Some(&[recorded("/message/content/0/content/1/source/data")][..])
                ),
                ("a1:0", 1, None),
                (
                    "a1:1",
                    1,
                    Some(&[PictureAt::File(path("a b.png").into())][..])
                ),
                ("a1:1", 1, None),
                ("a1:2", 0, None),
            ]
        );
    }

    #[test]
    fn a_slash_command_is_told_as_typed_and_its_output_as_a_row() {
        let system = |uuid: &str, content: &str| {
            json!({
                "type": "system", "subtype": "local_command", "isMeta": false, "uuid": uuid,
                "timestamp": "2026-10-09T08:53:20.000Z", "content": content,
            })
        };
        let output = "<local-command-stdout>Model set.\nIt is kept.</local-command-stdout>";
        let read = read(
            &mut Reader::default(),
            &[
                row(
                    "user",
                    "u1",
                    json!(
                        "<command-message>tidy</command-message>\n<command-name>/tidy</command-name>\n<command-args>the docs\nand notes</command-args>"
                    ),
                ),
                system(
                    "s1",
                    "<command-name>/model</command-name>\n  <command-message>model</command-message>\n  <command-args></command-args>",
                ),
                system("s2", output),
                system("s3", "<local-command-stdout></local-command-stdout>"),
                system("s4", "something else"),
                row("user", "u2", json!(output)),
            ],
        );
        let answered = told(
            "Command output",
            "Model set.",
            ToolState::Done,
            "Model set.\nIt is kept.",
        );
        assert_eq!(
            read,
            [
                new("u1:0", said("/tidy the docs\nand notes")),
                new("s1:0", said("/model")),
                new("s2:0", answered.clone()),
                new("u2:0", answered),
            ]
        );
    }

    /// The rows of the call `id` of `tool` with `input`, answered with
    /// `result`.
    fn called(id: &str, tool: &str, input: Value, result: Value) -> [Value; 2] {
        let call = json!([{ "type": "tool_use", "id": id, "name": tool, "input": input }]);
        let said = json!([{ "type": "tool_result", "tool_use_id": id, "content": "ok" }]);
        let mut answer = row("user", &format!("{id}-result"), said);
        answer["toolUseResult"] = result;
        [row("assistant", id, call), answer]
    }

    fn enqueued(content: &str) -> Value {
        json!({ "type": "queue-operation", "operation": "enqueue", "content": content })
    }

    fn ended(id: &str, status: &str) -> String {
        format!(
            "<task-notification>\n<task-id>{id}</task-id>\n<status>{status}</status>\n\
             <summary>It ended</summary>\n</task-notification>"
        )
    }

    /// Each that runs: its id, its kind, its name, and whether that is its
    /// command line.
    fn running(reader: &Reader) -> Vec<(String, BackgroundTaskKind, String, bool)> {
        let running = reader.background().unwrap().into_iter();
        running
            .map(|each| each.task)
            .map(|task| (task.id, task.kind, task.name, task.name_is_command_line))
            .collect()
    }

    #[test]
    fn what_was_started_in_the_background_runs_under_its_name_until_it_ends() {
        use BackgroundTaskKind::{Agent, Command};
        let mut reader = Reader::default();
        let shell = |id: &str, input: Value| {
            called(
                id,
                "Bash",
                input,
                json!({ "stdout": "", "backgroundTaskId": id, "backgroundOutputPath": format!("/tmp/{id}.output") }),
            )
        };
        let mut rows = Vec::new();
        rows.extend(shell(
            "b1",
            json!({ "command": "pnpm build", "description": "Build the app", "run_in_background": true }),
        ));
        rows.extend(shell("b2", json!({ "command": "pnpm dev\n--host" })));
        rows.extend(called(
            "t3",
            "Agent",
            json!({ "description": "Look", "prompt": "Look at it" }),
            json!({ "status": "async_launched", "agentId": "a3", "description": "Read the docs" }),
        ));
        rows.extend(called(
            "t4",
            "Agent",
            json!({ "prompt": "Wait for it" }),
            json!({ "status": "completed", "agentId": "a4" }),
        ));
        rows.extend(called(
            "t5",
            "Monitor",
            json!({ "command": "tail -f log", "description": "Errors in the log" }),
            json!({ "taskId": "m5", "timeoutMs": 60_000, "persistent": false }),
        ));
        rows.extend(called(
            "t6",
            "Monitor",
            json!({ "command": "tail -f log" }),
            json!({ "taskId": "m6", "timeoutMs": 60_000, "persistent": true }),
        ));
        read(&mut reader, &rows);
        let now = running(&reader);
        let named = |id: &str, kind, name: &str| (id.to_owned(), kind, name.to_owned(), false);
        let line = |id: &str, name: &str| (id.to_owned(), Command, name.to_owned(), true);
        assert_eq!(
            now,
            [
                named("b1", Command, "Build the app"),
                line("b2", "pnpm dev"),
                named("a3", Agent, "Read the docs"),
                named("m5", Command, "Errors in the log"),
                line("m6", "tail -f log"),
            ]
        );
        let at = 1_791_536_000_000;
        let ends: Vec<_> = reader.background().unwrap();
        assert_eq!(ends[0].task.started_at_ms, at);
        assert_eq!(
            ends.iter().map(|each| each.ends_by_ms).collect::<Vec<_>>(),
            [None, None, None, Some(at + 60_000), None]
        );
        let outputs: Vec<_> = ends
            .iter()
            .map(|each| each.task.output.as_deref())
            .collect();
        assert_eq!(
            outputs,
            [
                Some("/tmp/b1.output"),
                Some("/tmp/b2.output"),
                None,
                None,
                None
            ]
        );
        let ids = |reader: &Reader| -> Vec<String> {
            running(reader).into_iter().map(|(id, ..)| id).collect()
        };

        // What a monitor saw ends nothing, nor does what a task reported or
        // the person said.
        let event = "<task-notification>\n<task-id>m6</task-id>\n<summary>Monitor event</summary>\n\
                     <event><status>failed</status></event>\n</task-notification>";
        read(
            &mut reader,
            &[
                enqueued(event),
                enqueued(&format!("why this? {}", ended("b2", "completed"))),
            ],
        );
        assert_eq!(ids(&reader), ["b1", "b2", "a3", "m5", "m6"]);

        // It ended once the notice is queued, whatever it came to, and the
        // turn that takes the notice says it again.
        let mut taken = row("user", "u1", json!(ended("b1", "completed")));
        taken["origin"] = json!({ "kind": "task-notification" });
        read(&mut reader, &[enqueued(&ended("b1", "completed")), taken]);
        assert_eq!(ids(&reader), ["b2", "a3", "m5", "m6"]);
        let several = "<task-notification><task-id>b2</task-id><task-id>a3</task-id>\
                       <status>stopped</status></task-notification>";
        read(&mut reader, &[enqueued(several)]);
        assert_eq!(ids(&reader), ["m5", "m6"]);
        read(
            &mut reader,
            &called(
                "t7",
                "TaskStop",
                json!({ "task_id": "m6" }),
                json!({ "message": "Stopped", "task_id": "m6", "task_type": "local_bash" }),
            ),
        );
        assert_eq!(ids(&reader), ["m5"]);

        // One so short that its end is recorded first never runs.
        read(&mut reader, &[enqueued(&ended("b8", "completed"))]);
        read(&mut reader, &shell("b8", json!({ "command": "true" })));
        assert_eq!(ids(&reader), ["m5"]);
    }

    #[test]
    fn a_compaction_loses_nothing_that_runs_and_a_subagents_own_is_not_told() {
        let mut reader = Reader::default();
        let start = |id: &str| {
            let input = json!({ "command": "pnpm dev" });
            called(id, "Bash", input, json!({ "backgroundTaskId": id }))
        };
        let mut summary = row("user", "s", json!("What was said so far"));
        summary["isCompactSummary"] = json!(true);
        read(&mut reader, &start("b1"));
        read(
            &mut reader,
            &[
                json!({ "type": "system", "subtype": "compact_boundary", "uuid": "c", "content": "Compacted" }),
                summary,
            ],
        );
        let aside = start("b2").map(|mut row| {
            row["isSidechain"] = json!(true);
            row
        });
        read(&mut reader, &aside);
        assert_eq!(running(&reader).len(), 1);
        read(&mut reader, &[enqueued(&ended("b1", "killed"))]);
        assert_eq!(running(&reader), []);
    }
}
