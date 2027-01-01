//! Antigravity's transcript as the blocks of a live conversation, by the
//! steps [`super::history`] reads, each block named by its step's place in
//! the file as history names a message.
//!
//! A `PLANNER_RESPONSE` names the tools it calls and gives them no id; agy
//! writes one `GENERIC` step per call after it, in the order of the calls, so
//! results are joined to calls by that order. A call that has no result when
//! the next prompt or answer is written never ran: it was declined, or the
//! turn was interrupted.
//!
//! What an edit changes and the to-do list are in the arguments of their
//! calls. An edit's are the text it replaces and the new one, with no line
//! numbers.
//!
//! **No picture's bytes are in a transcript**, only paths: a prompt's
//! are the files its first lines mention and those agy keeps with the
//! conversation and names after the request ([`super::history::prompt`]), and
//! one the agent read is the file its call was given.
//!
//! **A command in the background** has a result that is `RUNNING` and gives
//! its task's id and the file its output goes to. It ended once a
//! `SYSTEM_MESSAGE` says that id finished, or `manage_task` was asked to kill
//! it, or a `manage_task` status answered that it is done. A one-shot timer
//! (`schedule`) never says it finished: it ends with the message it sends when
//! it goes off. **A subagent's** call has a result that gives its conversation's id,
//! and it ended with the message it sends when it has completed.
//!
//! **The model and the context** are on each `PLANNER_RESPONSE`; how large the
//! window is, no step says. `input_tokens` holds what was read from the cache,
//! as Gemini counts it, unless a step read more from there than it holds.

use std::collections::{HashSet, VecDeque};

use floti_protocol::channels::sessions::{
    BackgroundTaskKind, BlockBody, ContextUse, ConversationBlock, EditChange, FileEdit, ModelUse,
    TodoItem,
};
use serde_json::Value;

use super::history::{self, tool_name};
use crate::agent::edits;
use crate::agent::live::{
    Background, BackgroundLog, BlockChange, Called, LineAt, RecordReader, block, parse_line,
    prompt, tell, todo_list, todos_bytes, tool_call, tool_result, tool_subject, with_edits,
    with_todos,
};
use crate::agent::pictures::{self, Picture};
use crate::agent::transcript::parse_instant;
use crate::conversation::weight;

/// What says what a tool was called on, the most telling first.
const SUBJECT_KEYS: [&str; 9] = [
    "Path",
    "CommandLine",
    "query",
    "Pattern",
    "Url",
    "TaskId",
    "toolSummary",
    "file_path",
    "command",
];

const INVOKES_SUBAGENT: &str = "invoke_subagent";

#[derive(Clone)]
pub(super) struct Reader {
    id: String,
    /// The last answer's calls that have no result yet, in order.
    running: VecDeque<Call>,
    background: BackgroundLog,
    /// The tasks among them that are one-shot timers.
    timers: HashSet<String>,
    using: ModelUse,
    /// The steps count what was read from the cache apart.
    cached_apart: bool,
}

/// A call with no result yet.
#[derive(Clone)]
struct Call {
    block: ConversationBlock,
    /// The to-do list it writes.
    todos: Vec<TodoItem>,
    /// The picture it reads.
    picture: Option<Picture>,
    /// What it goes by if it runs in the background.
    called: Called,
    /// It starts a subagent.
    invokes: bool,
    /// It sets a timer or a schedule.
    schedules: bool,
    /// It asks how a background task stands.
    asks_status: bool,
    /// The background task it kills.
    kills: Option<String>,
}

impl Reader {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_lowercase(),
            running: VecDeque::new(),
            background: BackgroundLog::default(),
            timers: HashSet::new(),
            using: ModelUse::default(),
            cached_apart: false,
        }
    }

    /// Takes the model of the answer `step` and what its request read.
    fn answered_by(&mut self, step: &Value) {
        if let Some(model) = step.get("model").and_then(Value::as_str) {
            self.using.model = Some(model.to_owned());
        }
        let count = |key: &str| step.get(key).and_then(Value::as_u64);
        if let Some(input) = count("input_tokens") {
            let cached = count("cache_read_tokens").unwrap_or(0);
            self.cached_apart |= cached > input;
            let tokens = if self.cached_apart {
                input.saturating_add(cached)
            } else {
                input
            };
            self.using.context = Some(ContextUse {
                tokens,
                window: None,
            });
        }
    }

    /// The turn went on without these calls' results.
    fn give_up(&mut self, changes: &mut Vec<BlockChange>) {
        changes.extend(
            self.running
                .drain(..)
                .map(|call| BlockChange::Changed(tool_result(call.block, true, ""))),
        );
    }
}

impl RecordReader for Reader {
    fn line(&mut self, at: LineAt, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(step) = parse_line(line) else {
            return;
        };
        let field = |key: &str| step.get(key).and_then(Value::as_str);
        let Some(when) = field("created_at").and_then(parse_instant) else {
            return;
        };
        let content = field("content").map(str::trim).unwrap_or_default();
        let id = format!("{}:{}", self.id, at.number);
        match field("type") {
            Some("USER_INPUT") => {
                self.give_up(changes);
                let history::Prompt { words, pictures } = history::prompt(content);
                if !words.is_empty() || !pictures.is_empty() {
                    let block = prompt(id, when, words);
                    tell(BlockChange::New, block, pictures, changes);
                }
            }
            Some("PLANNER_RESPONSE") => {
                self.give_up(changes);
                self.answered_by(&step);
                if let Some(text) = field("thinking").map(str::trim).filter(|t| !t.is_empty()) {
                    let text = text.to_owned();
                    changes.push(BlockChange::New(block(
                        format!("{id}.thinking"),
                        when,
                        BlockBody::Thinking { text },
                    )));
                }
                if !content.is_empty() {
                    let text = content.to_owned();
                    changes.push(BlockChange::New(block(
                        id.clone(),
                        when,
                        BlockBody::Assistant { text },
                    )));
                }
                let calls = step.get("tool_calls").and_then(Value::as_array);
                for (n, call) in calls.into_iter().flatten().enumerate() {
                    let name = tool_name(call).unwrap_or_else(|| "tool".to_owned());
                    let args = call.get("args").unwrap_or(&Value::Null);
                    let todos = args.get("steps").filter(|_| name == "update_steps");
                    let action = args
                        .get("Action")
                        .filter(|_| name == "manage_task")
                        .and_then(Value::as_str);
                    let block = with_edits(
                        tool_call(format!("{id}.{n}"), when, &name, &called_on(call)),
                        edited(&name, args).into_iter().collect(),
                    );
                    self.running.push_back(Call {
                        block: block.clone(),
                        todos: todos
                            .and_then(|steps| todo_list(steps, "title"))
                            .unwrap_or_default(),
                        picture: args
                            .get("Path")
                            .filter(|_| name == "read_file")
                            .and_then(|path| pictures::named(path.as_str()?)),
                        called: if name == INVOKES_SUBAGENT {
                            Called::of(args, "Role", "")
                        } else {
                            Called::of(args, "toolSummary", "CommandLine")
                        },
                        invokes: name == INVOKES_SUBAGENT,
                        schedules: name == "schedule",
                        asks_status: action == Some("status"),
                        kills: args
                            .get("TaskId")
                            .filter(|_| action == Some("kill"))
                            .and_then(|id| Some(id.as_str()?.to_owned())),
                    });
                    changes.push(BlockChange::New(block));
                }
            }
            Some("GENERIC") => {
                if let Some(call) = self.running.pop_front() {
                    if field("status") == Some("RUNNING")
                        && let Some(task) = begun(past_times(content))
                    {
                        let command = BackgroundTaskKind::Command;
                        let output = logged_at(content, task);
                        self.background.started(
                            task,
                            command,
                            &call.called,
                            when,
                            None,
                            output.as_deref(),
                        );
                        if call.schedules && is_timer(content) {
                            self.timers.insert(task.to_owned());
                        }
                    }
                    if call.invokes
                        && field("status") == Some("DONE")
                        && let Some(agent) = invoked(content)
                    {
                        let kind = BackgroundTaskKind::Agent;
                        self.background
                            .started(&agent, kind, &call.called, when, None, None);
                    }
                    if field("status") == Some("DONE")
                        && let Some(task) = &call.kills
                    {
                        self.background.ended(task);
                    }
                    if call.asks_status
                        && let Some(task) = done(past_times(content))
                    {
                        self.background.ended(task);
                    }
                    let code = step.get("exit_code").and_then(Value::as_i64);
                    let failed = matches!(field("status"), Some("ERROR" | "CANCELED"))
                        || code.is_some_and(|code| code != 0);
                    let output = match past_times(content) {
                        "" => field("error").unwrap_or_default(),
                        output => output,
                    };
                    let mut block = tool_result(call.block, failed, output);
                    let mut picture = None;
                    if !failed {
                        block = with_todos(block, call.todos);
                        picture = call.picture;
                    }
                    let pictures = picture.into_iter().collect();
                    tell(BlockChange::Changed, block, pictures, changes);
                }
            }
            Some("SYSTEM_MESSAGE") => {
                for task in finished(content) {
                    self.background.ended(task);
                }
                // A command sends one while it runs, too; a timer only when
                // it goes off.
                if let Some(sender) = sender(content) {
                    if self.timers.remove(sender) {
                        self.background.ended(sender);
                    }
                    self.background.agent_ended(sender);
                }
            }
            _ => {}
        }
    }

    fn bytes(&self) -> usize {
        let running = self.running.iter().map(|call| {
            size_of::<Call>()
                + weight(&call.block)
                + todos_bytes(&call.todos)
                + call.picture.as_ref().map_or(0, Picture::bytes)
                + call.called.bytes()
                + call.kills.as_ref().map_or(0, String::len)
        });
        let timers = self.timers.iter().map(|id| size_of::<String>() + id.len());
        running.chain(timers).sum::<usize>() + self.background.bytes()
    }

    fn fork(&self) -> Box<dyn RecordReader> {
        Box::new(Self {
            background: BackgroundLog::default(),
            ..self.clone()
        })
    }

    fn background(&self) -> Option<Vec<Background>> {
        Some(self.background.running())
    }

    fn using(&self) -> ModelUse {
        self.using.clone()
    }
}

/// The id of the task a result says it went on as.
fn begun(output: &str) -> Option<&str> {
    let (_, rest) = output
        .lines()
        .next()?
        .split_once("running as a background task with task id:")?;
    rest.split_whitespace().next()
}

/// Whether the result of a `schedule` call says it set a one-shot timer.
fn is_timer(output: &str) -> bool {
    output
        .lines()
        .any(|line| line.starts_with("Task Description: Timer:"))
}

/// The id of the task a status answer says is done. What the task wrote comes
/// after the answer's own lines.
fn done(answer: &str) -> Option<&str> {
    let first = |key: &str| {
        let mut lines = answer.lines();
        lines.find_map(|line| Some(line.strip_prefix(key)?.trim()))
    };
    first("Task:").filter(|_| first("Status:") == Some("DONE"))
}

/// The file a result says the output of `task` goes to. The command's own text
/// comes before that, and may hold such a line: agy's names a file called what
/// the task is.
fn logged_at(output: &str, task: &str) -> Option<String> {
    let (_, called) = task.rsplit_once('/')?;
    let named = |line: &str| {
        let at = line.strip_prefix("Task logs are available at:")?;
        let path = url::Url::parse(at.trim()).ok()?.to_file_path().ok()?;
        (path.file_stem()? == called).then(|| path.to_str().map(str::to_owned))?
    };
    output.lines().find_map(named)
}

/// The conversation of the subagent a result says was made.
fn invoked(output: &str) -> Option<String> {
    let made = output.get(output.find('{')?..=output.rfind('}')?)?;
    let made: Value = serde_json::from_str(made).ok()?;
    Some(made.get("conversationId")?.as_str()?.to_owned())
}

/// Who sent the message a step of agy's holds: a conversation, or a task.
fn sender(text: &str) -> Option<&str> {
    let (_, head) = text.split_once("[Message] ")?;
    let (_, sender) = head.lines().next()?.split_once(" sender=")?;
    sender.split_whitespace().next()
}

/// The ids of the tasks agy's message `text` says have finished.
fn finished(text: &str) -> impl Iterator<Item = &str> {
    text.split("Task id \"").skip(1).filter_map(|rest| {
        let (id, says) = rest.split_once('"')?;
        says.starts_with(" finished").then_some(id)
    })
}

/// What a call of the tool `name` changes, from its arguments. `None` for a
/// tool that edits no file.
fn edited(name: &str, args: &Value) -> Option<FileEdit> {
    fn text<'a>(of: &'a Value, key: &str) -> Option<&'a str> {
        of.get(key)?.as_str()
    }
    let path = text(args, "Path")?;
    match name {
        "edit_file" => {
            let replaced = |edit| Some((text(edit, "Target")?, text(edit, "Replacement")?));
            let replaced = match args.get("Edits") {
                Some(edits) => edits
                    .as_array()?
                    .iter()
                    .map(replaced)
                    .collect::<Option<Vec<_>>>()?,
                None => vec![replaced(args)?],
            };
            Some(edits::of_texts(path, &replaced))
        }
        "write_file" => {
            // A write that may take the place of a file does not say whether
            // there was one.
            let change = match args.get("Overwrite").and_then(Value::as_bool) {
                Some(true) => EditChange::Changed,
                _ => EditChange::Added,
            };
            Some(edits::of_content(path, change, text(args, "Content")?))
        }
        _ => None,
    }
}

/// What a call names: of an MCP tool, what the tool was given rather than
/// the server and tool, which are its name.
fn called_on(call: &Value) -> String {
    let args = call.get("args").unwrap_or(&Value::Null);
    match args.get("Arguments") {
        Some(given) if args.get("ToolName").is_some() => tool_subject(given, &SUBJECT_KEYS),
        _ => tool_subject(args, &SUBJECT_KEYS),
    }
}

/// A result past the two lines agy heads one with, when it was made and when
/// it was done.
fn past_times(content: &str) -> &str {
    let mut rest = content;
    for says in ["Created At:", "Completed At:"] {
        if rest.starts_with(says) {
            rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use std::slice;

    use floti_protocol::channels::sessions::{TodoState, ToolOutput, ToolState};
    use serde_json::json;

    use super::*;
    use crate::agent::live::{peer_message, todo};
    use crate::agent::pictures::PictureAt;
    use crate::session::SessionId;

    fn step(kind: &str, extra: Value) -> Value {
        let mut step = json!({
            "type": kind, "status": "DONE", "created_at": "2026-10-09T08:53:20.000Z", "content": "",
        });
        for (key, value) in extra.as_object().unwrap() {
            step[key] = value.clone();
        }
        step
    }

    fn read(steps: &[Value]) -> Vec<BlockChange> {
        let mut reader = Reader::new("C");
        let mut changes = Vec::new();
        for (at, step) in steps.iter().enumerate() {
            let at = LineAt {
                number: at,
                start: 0,
            };
            reader.line(at, step.to_string().as_bytes(), &mut changes);
        }
        changes
    }

    #[test]
    fn the_model_and_context_are_the_last_answers_with_no_window() {
        let mut reader = Reader::new("C");
        let mut after = |extra: Value| {
            let step = step("PLANNER_RESPONSE", extra).to_string();
            reader.line(LineAt::default(), step.as_bytes(), &mut Vec::new());
            let ModelUse { model, context } = reader.using();
            (model.unwrap_or_default(), context)
        };
        let holds = |tokens: u64| {
            Some(ContextUse {
                tokens,
                window: None,
            })
        };
        assert_eq!(
            after(json!({ "model": "gemini-a" })),
            ("gemini-a".to_owned(), None)
        );
        assert_eq!(
            after(
                json!({ "model": "gemini-b", "input_tokens": 84_000, "cache_read_tokens": 80_000 })
            ),
            ("gemini-b".to_owned(), holds(84_000))
        );
        assert_eq!(
            after(json!({ "input_tokens": 2_000, "cache_read_tokens": 84_000 })),
            ("gemini-b".to_owned(), holds(86_000))
        );
    }

    fn new(id: &str, body: BlockBody) -> BlockChange {
        BlockChange::New(ConversationBlock {
            id: id.to_owned(),
            at: 1_791_536_000_000,
            body,
            pictures: Vec::new(),
        })
    }

    fn call(name: &str, summary: &str, state: ToolState, output: Option<&str>) -> BlockBody {
        BlockBody::Tool {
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
        }
    }

    fn changed(id: &str, body: BlockBody) -> BlockChange {
        let BlockChange::New(block) = new(id, body) else {
            unreachable!()
        };
        BlockChange::Changed(block)
    }

    #[test]
    fn results_join_an_answers_calls_in_their_order() {
        let read = read(&[
            step("USER_INPUT", json!({ "content": "look" })),
            step(
                "PLANNER_RESPONSE",
                json!({
                    "content": "Looking.",
                    "thinking": "Two reads.",
                    "tool_calls": [
                        { "name": "read_file", "args": { "Path": "a.rs" } },
                        { "name": "run_command", "args": { "CommandLine": "cargo check", "toolSummary": "Check" } },
                        { "name": "call_mcp_tool", "args": { "ServerName": "docs", "ToolName": "find", "Arguments": { "query": "tail" } } },
                    ],
                }),
            ),
            step(
                "GENERIC",
                json!({ "content": "Created At: 1\nCompleted At: 2\nfn main() {}" }),
            ),
            step("SYSTEM_MESSAGE", json!({ "content": "not a turn" })),
            step(
                "GENERIC",
                json!({ "content": "error: x", "exit_code": 101 }),
            ),
            step(
                "GENERIC",
                json!({ "status": "ERROR", "error": "no server" }),
            ),
            step("GENERIC", json!({ "content": "belongs to no call" })),
        ]);
        use ToolState::{Done, Failed, Running};
        assert_eq!(
            read,
            [
                new(
                    "c:0",
                    BlockBody::User {
                        text: "look".into()
                    }
                ),
                new(
                    "c:1.thinking",
                    BlockBody::Thinking {
                        text: "Two reads.".into()
                    }
                ),
                new(
                    "c:1",
                    BlockBody::Assistant {
                        text: "Looking.".into()
                    }
                ),
                new("c:1.0", call("read_file", "a.rs", Running, None)),
                new("c:1.1", call("run_command", "cargo check", Running, None)),
                new("c:1.2", call("docs/find", "tail", Running, None)),
                changed(
                    "c:1.0",
                    call("read_file", "a.rs", Done, Some("fn main() {}"))
                ),
                changed(
                    "c:1.1",
                    call("run_command", "cargo check", Failed, Some("error: x"))
                ),
                changed(
                    "c:1.2",
                    call("docs/find", "tail", Failed, Some("no server"))
                ),
            ]
        );
    }

    #[test]
    fn a_picture_is_the_file_attached_or_read() {
        let dirs = crate::testkit::TestDirs::new();
        let path = |name: &str| dirs.root().join(name).to_string_lossy().into_owned();
        let (one, two) = (path("uploaded one.png"), path("two.jpg"));
        let asking = |text: &str| {
            let content = format!(
                "<USER_REQUEST>\n{text}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe time is now.\n\n\
                 The user has uploaded 2 image(s):\n- {one}\n- {two}\nYou can embed this image.\n- {two}\n\
                 </ADDITIONAL_METADATA>"
            );
            step("USER_INPUT", json!({ "content": content }))
        };
        let looking = |name: &str, file: &str| {
            step(
                "PLANNER_RESPONSE",
                json!({ "tool_calls": [{ "name": name, "args": { "Path": file } }] }),
            )
        };
        let ask = "- mine.png\nThe user has uploaded 1 image(s):\n- not/one.png";
        let changes = read(&[
            asking(ask),
            asking(&format!("@{two}\n@{one}")),
            looking("read_file", &one),
            step("GENERIC", json!({ "content": "" })),
            looking("read_file", &one),
            step("GENERIC", json!({ "status": "ERROR" })),
            looking("write_file", &one),
            step("GENERIC", json!({})),
        ]);
        let files = |names: &[&String]| -> Vec<PictureAt> {
            names
                .iter()
                .map(|name| PictureAt::File(name.into()))
                .collect()
        };
        let mut at = Vec::new();
        let mut shown = Vec::new();
        for change in changes {
            match change {
                BlockChange::Pictured { id, at: places } => at.push((id, places)),
                BlockChange::New(block) | BlockChange::Changed(block) => {
                    let types: Vec<String> = block
                        .pictures
                        .into_iter()
                        .map(|picture| picture.media_type)
                        .collect();
                    if let BlockBody::User { text } = block.body {
                        shown.push((text, types));
                    } else if !types.is_empty() {
                        shown.push((block.id, types));
                    }
                }
            }
        }
        assert_eq!(
            at,
            [
                ("c:0".to_owned(), files(&[&one, &two])),
                ("c:1".to_owned(), files(&[&two, &one, &one, &two])),
                ("c:2.0".to_owned(), files(&[&one])),
            ]
        );
        let (png, jpeg) = ("image/png".to_owned(), "image/jpeg".to_owned());
        assert_eq!(
            shown,
            [
                (ask.to_owned(), vec![png.clone(), jpeg.clone()]),
                (
                    String::new(),
                    vec![jpeg.clone(), png.clone(), png.clone(), jpeg]
                ),
                ("c:2.0".to_owned(), vec![png]),
            ]
        );
    }

    /// The blocks of one call of `name`, before and after its result.
    fn carried_out(name: &str, args: Value, status: &str) -> [(Vec<FileEdit>, Vec<TodoItem>); 2] {
        let changes = read(&[
            step(
                "PLANNER_RESPONSE",
                json!({ "tool_calls": [{ "name": name, "args": args }] }),
            ),
            step("GENERIC", json!({ "status": status, "content": "ok" })),
        ]);
        let [BlockChange::New(called), BlockChange::Changed(answered)] = changes.as_slice() else {
            panic!("a call and its result, not {changes:?}");
        };
        [called, answered].map(|block| match &block.body {
            BlockBody::Tool { edits, todos, .. } => (edits.clone(), todos.clone()),
            other => panic!("{other:?} is no tool call"),
        })
    }

    #[test]
    fn an_edits_arguments_are_its_change_from_the_call_on() {
        let one = json!({ "Path": "a.rs", "Target": "one", "Replacement": "two" });
        let many = json!({ "Path": "a.rs", "Edits": [
            { "Target": "one", "Replacement": "two" }, { "Target": "three", "Replacement": "" },
        ] });
        let new = json!({ "Path": "a.rs", "Content": "one\n" });
        let over = json!({ "Path": "a.rs", "Content": "one\n", "Overwrite": true });
        for (name, args, edit) in [
            ("edit_file", one, edits::of_texts("a.rs", &[("one", "two")])),
            (
                "edit_file",
                many,
                edits::of_texts("a.rs", &[("one", "two"), ("three", "")]),
            ),
            (
                "write_file",
                new,
                edits::of_content("a.rs", EditChange::Added, "one"),
            ),
            (
                "write_file",
                over,
                edits::of_content("a.rs", EditChange::Changed, "one"),
            ),
        ] {
            let [called, answered] = carried_out(name, args.clone(), "DONE");
            assert_eq!(called.0, slice::from_ref(&edit));
            assert_eq!(answered.0, slice::from_ref(&edit));
            assert_eq!(carried_out(name, args, "ERROR")[1].0, []);
        }
    }

    #[test]
    fn a_call_whose_arguments_are_no_edit_is_a_plain_block() {
        for (name, args) in [
            ("read_file", json!({ "Path": "a.rs", "Content": "x" })),
            ("write_file", json!({ "Path": "a.rs" })),
            ("edit_file", json!({ "Path": "a.rs", "Target": "one" })),
            (
                "edit_file",
                json!({ "Path": "a.rs", "Edits": [{ "Target": "one" }] }),
            ),
        ] {
            assert_eq!(carried_out(name, args, "DONE")[1].0, [], "{name}");
        }
    }

    #[test]
    fn the_steps_are_the_to_do_list_once_they_are_taken() {
        let steps = json!({ "steps": [
            { "title": "Read", "status": "done" },
            { "title": "Write", "status": "in_progress" },
            { "title": "Check", "status": "pending" },
        ] });
        let [called, answered] = carried_out("update_steps", steps.clone(), "DONE");
        assert_eq!(called.1, []);
        use TodoState::{Done, Now, Pending};
        assert_eq!(
            answered.1,
            [
                todo("Read", Done),
                todo("Write", Now),
                todo("Check", Pending)
            ]
        );
        assert_eq!(carried_out("update_steps", steps, "ERROR")[1].1, []);
        let unread = json!({ "steps": [{ "title": "Read", "status": "later" }] });
        assert_eq!(carried_out("update_steps", unread, "DONE")[1].1, []);
    }

    #[test]
    fn a_prompt_is_read_out_of_agys_wrapper_and_another_sessions_message_is_its_senders_row() {
        let wrapped = |text: &str| {
            let content = format!(
                "<USER_REQUEST>\n{text}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nnoon\n</ADDITIONAL_METADATA>"
            );
            step("USER_INPUT", json!({ "content": content }))
        };
        let typed = peer_message("docs", SessionId(4), "Merged.");
        assert_eq!(
            read(&[wrapped("look"), wrapped(&typed), wrapped("")]),
            [
                new(
                    "c:0",
                    BlockBody::User {
                        text: "look".into()
                    }
                ),
                new(
                    "c:1",
                    call(
                        "Message from docs",
                        "Merged.",
                        ToolState::Done,
                        Some("Merged.")
                    )
                ),
            ]
        );
    }

    #[test]
    fn a_call_with_no_result_by_the_next_answer_failed() {
        let read = read(&[
            step(
                "PLANNER_RESPONSE",
                json!({ "tool_calls": [{ "name": "run_command", "args": { "CommandLine": "rm x" } }] }),
            ),
            step(
                "PLANNER_RESPONSE",
                json!({ "status": "CANCELED", "content": "Stopped" }),
            ),
        ]);
        assert_eq!(
            read,
            [
                new(
                    "c:0.0",
                    call("run_command", "rm x", ToolState::Running, None)
                ),
                changed(
                    "c:0.0",
                    call("run_command", "rm x", ToolState::Failed, None)
                ),
                new(
                    "c:1",
                    BlockBody::Assistant {
                        text: "Stopped".into()
                    }
                ),
            ]
        );
    }

    #[test]
    fn a_command_in_the_background_runs_until_it_finished_or_was_killed() {
        let mut reader = Reader::new("C");
        let mut at = 0;
        let mut ids = |steps: &[Value]| -> Vec<(String, String, bool)> {
            for step in steps {
                let line = LineAt {
                    number: at,
                    start: 0,
                };
                at += 1;
                reader.line(line, step.to_string().as_bytes(), &mut Vec::new());
            }
            let running = reader.background().unwrap().into_iter();
            running
                .map(|each| (each.task.id, each.task.name, each.task.name_is_command_line))
                .collect()
        };
        let calls = |calls: Value| step("PLANNER_RESPONSE", json!({ "tool_calls": calls }));
        let went_on = |id: &str| {
            let content = format!(
                "Created At: 1\nTool is running as a background task with task id: {id}\nTask Description: x"
            );
            step(
                "GENERIC",
                json!({ "status": "RUNNING", "content": content }),
            )
        };
        let run = |args: Value| json!({ "name": "run_command", "args": args });
        let named = |id: &str, name: &str| (id.to_owned(), name.to_owned(), false);
        let line = |id: &str, name: &str| (id.to_owned(), name.to_owned(), true);
        let running = ids(&[
            calls(json!([
                run(json!({ "CommandLine": "cargo build", "toolSummary": "Build" })),
                run(json!({ "CommandLine": "pnpm dev" })),
                run(json!({ "CommandLine": "cat notes" })),
            ])),
            went_on("c/task-1"),
            went_on("c/task-2"),
            step(
                "GENERIC",
                json!({ "content": "Tool is running as a background task with task id: c/task-9" }),
            ),
        ]);
        assert_eq!(
            running,
            [named("c/task-1", "Build"), line("c/task-2", "pnpm dev")]
        );
        let finished =
            "From c/task-1 content=Task id \"c/task-1\" finished with result:\nDuration: 2s";
        let manage = |action: &str| {
            calls(json!([
                { "name": "manage_task", "args": { "Action": action, "TaskId": "c/task-2" } },
            ]))
        };
        let still = "<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-27T10:00:00Z sender=c/task-1 priority=MESSAGE_PRIORITY_HIGH content=Background command is still running after 600s: cargo build";
        let running = ids(&[step("SYSTEM_MESSAGE", json!({ "content": still }))]);
        assert_eq!(running.len(), 2, "it says itself that it runs");
        let running = ids(&[
            step("SYSTEM_MESSAGE", json!({ "content": finished })),
            manage("status"),
            step("GENERIC", json!({ "content": "Status: RUNNING" })),
        ]);
        assert_eq!(running, [line("c/task-2", "pnpm dev")]);
        assert_eq!(ids(&[manage("kill"), step("GENERIC", json!({}))]), []);
    }

    fn takes(reader: &mut Reader, steps: &[Value]) {
        for step in steps {
            reader.line(
                LineAt::default(),
                step.to_string().as_bytes(),
                &mut Vec::new(),
            );
        }
    }

    fn running_ids(reader: &Reader) -> Vec<String> {
        let running = reader.background().unwrap().into_iter();
        running.map(|each| each.task.id).collect()
    }

    /// The steps of the call `call` that went on as the task `id`.
    fn went_on_as(call: Value, id: &str, description: &str) -> [Value; 2] {
        let content = format!(
            "Created At: 1\nTool is running as a background task with task id: {id}\nTask Description: {description}"
        );
        [
            step("PLANNER_RESPONSE", json!({ "tool_calls": [call] })),
            step(
                "GENERIC",
                json!({ "status": "RUNNING", "content": content }),
            ),
        ]
    }

    fn message_from(task: &str, says: &str) -> Value {
        let content = format!(
            "<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-31T10:00:00Z sender={task} priority=MESSAGE_PRIORITY_HIGH content={says}"
        );
        step("SYSTEM_MESSAGE", json!({ "content": content }))
    }

    #[test]
    fn a_one_shot_timer_ends_with_the_message_it_sends() {
        let timer =
            json!({ "name": "schedule", "args": { "DurationSeconds": 30, "Prompt": "Look" } });
        let cron = json!({ "name": "schedule", "args": { "CronExpression": "* * * * *", "Prompt": "Look" } });
        let command = json!({ "name": "run_command", "args": { "CommandLine": "pnpm dev" } });
        let mut reader = Reader::new("c");
        takes(
            &mut reader,
            &went_on_as(timer, "c/task-1", "Timer: 30s, Prompt: Look"),
        );
        takes(
            &mut reader,
            &went_on_as(cron, "c/task-2", "Cron: * * * * *, Prompt: Look"),
        );
        takes(
            &mut reader,
            &went_on_as(command, "c/task-3", "Timer: 30s, Prompt: not one"),
        );
        assert_eq!(running_ids(&reader), ["c/task-1", "c/task-2", "c/task-3"]);
        takes(
            &mut reader,
            &["c/task-1", "c/task-2", "c/task-3"].map(|task| message_from(task, "Look")),
        );
        assert_eq!(running_ids(&reader), ["c/task-2", "c/task-3"]);
    }

    #[test]
    fn a_status_of_done_ends_the_task_it_names() {
        let command =
            |line: &str| json!({ "name": "run_command", "args": { "CommandLine": line } });
        let asked = |status: &str| {
            let content = format!(
                "Created At: 1\nTask: c/task-1\nStatus: {status}\nLog output:\nStatus: DONE"
            );
            [
                step(
                    "PLANNER_RESPONSE",
                    json!({ "tool_calls": [{ "name": "manage_task", "args": { "Action": "status", "TaskId": "c/task-1" } }] }),
                ),
                step("GENERIC", json!({ "content": content })),
            ]
        };
        let mut reader = Reader::new("c");
        takes(&mut reader, &went_on_as(command("one"), "c/task-1", "one"));
        takes(&mut reader, &went_on_as(command("two"), "c/task-2", "two"));
        takes(&mut reader, &asked("RUNNING"));
        assert_eq!(running_ids(&reader), ["c/task-1", "c/task-2"]);
        takes(&mut reader, &asked("DONE"));
        assert_eq!(running_ids(&reader), ["c/task-2"]);
    }

    #[test]
    fn a_commands_output_is_the_file_its_result_names() {
        let folder = std::env::temp_dir().join("a folder").join("task-1.log");
        // The command has a line of its own that reads the same.
        let content = format!(
            "Tool is running as a background task with task id: c/task-1\nTask Description: x\nTask logs are available at: {}\nTask logs are available at: {}\nLog output:\n",
            url::Url::from_file_path(folder.with_file_name("other.log")).unwrap(),
            url::Url::from_file_path(&folder).unwrap()
        );
        let mut reader = Reader::new("c");
        let calls = json!([{ "name": "run_command", "args": { "CommandLine": "x" } }]);
        takes(
            &mut reader,
            &[
                step("PLANNER_RESPONSE", json!({ "tool_calls": calls })),
                step(
                    "GENERIC",
                    json!({ "status": "RUNNING", "content": content }),
                ),
            ],
        );
        let output = reader.background().unwrap().remove(0).task.output;
        assert_eq!(output.as_deref(), folder.to_str());
    }

    #[test]
    fn a_subagent_runs_until_the_message_it_sends_when_it_has_completed() {
        let running = |reader: &Reader| -> Vec<(BackgroundTaskKind, String)> {
            let running = reader.background().unwrap().into_iter();
            running
                .map(|each| (each.task.kind, each.task.name))
                .collect()
        };
        let sent = |by: &str| {
            let content = format!(
                "<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-27T10:00:00Z sender={by} priority=MESSAGE_PRIORITY_HIGH content=Done"
            );
            step("SYSTEM_MESSAGE", json!({ "content": content }))
        };
        let made =
            json!({ "conversationId": "s-1", "logAbsoluteUri": "file:///x", "workspaceUris": [] });
        let content = format!(
            "Created the following subagent:\n{made:#}\nThe subagent will send you a message."
        );
        let args = json!({ "Prompt": "Look", "Role": "Icon maker", "TypeName": "research" });
        let mut reader = Reader::new("c");
        takes(
            &mut reader,
            &[
                step(
                    "PLANNER_RESPONSE",
                    json!({ "tool_calls": [{ "name": "invoke_subagent", "args": args }] }),
                ),
                step("GENERIC", json!({ "status": "DONE", "content": content })),
                sent("system"),
            ],
        );
        assert_eq!(
            running(&reader),
            [(BackgroundTaskKind::Agent, "Icon maker".to_owned())]
        );
        takes(&mut reader, &[sent("s-1")]);
        assert_eq!(running(&reader), []);
    }
}
