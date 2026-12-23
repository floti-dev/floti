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

use std::collections::VecDeque;

use floti_protocol::channels::sessions::{
    BlockBody, ConversationBlock, EditChange, FileEdit, TodoItem,
};
use serde_json::Value;

use super::history::{asked, tool_name};
use crate::agent::edits;
use crate::agent::live::{
    BlockChange, RecordReader, block, parse_line, prompt, todo_list, tool_call, tool_result,
    tool_subject, with_edits, with_todos,
};
use crate::agent::transcript::parse_instant;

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

pub(super) struct Reader {
    id: String,
    /// The last answer's calls that have no result yet, in order.
    running: VecDeque<Call>,
}

/// A call with no result yet.
struct Call {
    block: ConversationBlock,
    /// The to-do list it writes.
    todos: Vec<TodoItem>,
}

impl Reader {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_lowercase(),
            running: VecDeque::new(),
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
    fn line(&mut self, at: usize, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(step) = parse_line(line) else {
            return;
        };
        let field = |key: &str| step.get(key).and_then(Value::as_str);
        let Some(when) = field("created_at").and_then(parse_instant) else {
            return;
        };
        let content = field("content").map(str::trim).unwrap_or_default();
        let id = format!("{}:{at}", self.id);
        match field("type") {
            Some("USER_INPUT") => {
                self.give_up(changes);
                let text = asked(content);
                if !text.is_empty() {
                    changes.push(BlockChange::New(prompt(id, when, text)));
                }
            }
            Some("PLANNER_RESPONSE") => {
                self.give_up(changes);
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
                    let block = with_edits(
                        tool_call(format!("{id}.{n}"), when, &name, &called_on(call)),
                        edited(&name, args).into_iter().collect(),
                    );
                    self.running.push_back(Call {
                        block: block.clone(),
                        todos: todos
                            .and_then(|steps| todo_list(steps, "title"))
                            .unwrap_or_default(),
                    });
                    changes.push(BlockChange::New(block));
                }
            }
            Some("GENERIC") => {
                if let Some(call) = self.running.pop_front() {
                    let code = step.get("exit_code").and_then(Value::as_i64);
                    let failed = matches!(field("status"), Some("ERROR" | "CANCELED"))
                        || code.is_some_and(|code| code != 0);
                    let output = match past_times(content) {
                        "" => field("error").unwrap_or_default(),
                        output => output,
                    };
                    let mut block = tool_result(call.block, failed, output);
                    if !failed {
                        block = with_todos(block, call.todos);
                    }
                    changes.push(BlockChange::Changed(block));
                }
            }
            _ => {}
        }
    }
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
            reader.line(at, step.to_string().as_bytes(), &mut changes);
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
}
