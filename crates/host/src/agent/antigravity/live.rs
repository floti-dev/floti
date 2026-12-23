//! Antigravity's transcript as the blocks of a live conversation, by the
//! steps [`super::history`] reads, each block named by its step's place in
//! the file as history names a message.
//!
//! A `PLANNER_RESPONSE` names the tools it calls and gives them no id; agy
//! writes one `GENERIC` step per call after it, in the order of the calls, so
//! results are joined to calls by that order. A call that has no result when
//! the next prompt or answer is written never ran: it was declined, or the
//! turn was interrupted.

use std::collections::VecDeque;

use floti_protocol::channels::sessions::{BlockBody, ConversationBlock};
use serde_json::Value;

use super::history::{asked, tool_name};
use crate::agent::live::{
    BlockChange, RecordReader, block, parse_line, prompt, tool_call, tool_result, tool_subject,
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
    running: VecDeque<ConversationBlock>,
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
                .map(|call| BlockChange::Changed(tool_result(call, true, ""))),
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
                    let call = tool_call(format!("{id}.{n}"), when, &name, &called_on(call));
                    self.running.push_back(call.clone());
                    changes.push(BlockChange::New(call));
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
                    changes.push(BlockChange::Changed(tool_result(call, failed, output)));
                }
            }
            _ => {}
        }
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
    use floti_protocol::channels::sessions::{ToolOutput, ToolState};
    use serde_json::json;

    use super::*;
    use crate::agent::live::peer_message;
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
