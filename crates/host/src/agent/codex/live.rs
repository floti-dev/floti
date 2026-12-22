//! Codex's rollout as the blocks of a live conversation, by the rules
//! [`super::history`] reads one by, each block named by its line's place in
//! the file as history names a message.
//!
//! **A prompt is recorded twice by some versions**: as what the model was
//! given (a `user` item) and, on the next line, as what the TUI showed (a
//! `user_message` event). Others write the item alone. An item that reads as
//! a prompt is therefore held until the next line, which either shows the
//! prompt, and is taken in its place, or is anything else, and lets it go.
//!
//! **A tool call** runs until the output item with its `call_id`. A web
//! search has no output item: Codex records it once it has been made.

use std::collections::HashMap;

use floti_protocol::channels::sessions::{ArchiveRole, BlockBody, ConversationBlock};
use serde_json::Value;

use super::history::{item, kind, shown_prompt};
use crate::agent::live::{
    BlockChange, RecordReader, block, joined_texts, parse_line, prompt, tool_call, tool_result,
    tool_subject,
};
use crate::agent::transcript::parse_instant;

/// What says what a tool was called on, the most telling first.
const SUBJECT_KEYS: [&str; 9] = [
    "command",
    "cmd",
    "path",
    "file_path",
    "query",
    "url",
    "pattern",
    "title",
    "cell_id",
];

pub(super) struct Reader {
    id: String,
    /// The rollout shows prompts as the TUI did, so the items are not read
    /// for them.
    shown: bool,
    /// An item that reads as a prompt, until the next line.
    held: Option<ConversationBlock>,
    /// The calls with no output yet, by `call_id`.
    running: HashMap<String, ConversationBlock>,
}

impl Reader {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_lowercase(),
            shown: false,
            held: None,
            running: HashMap::new(),
        }
    }
}

impl RecordReader for Reader {
    fn line(&mut self, at: usize, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(line) = parse_line(line) else {
            return;
        };
        let id = format!("{}:{at}", self.id);
        let when = line
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_instant);
        let shown = shown_prompt(&line);
        if shown.is_some() {
            self.shown = true;
            self.held = None;
        }
        changes.extend(self.held.take().map(BlockChange::New));
        let (Some(when), Some(payload)) = (when, line.get("payload")) else {
            return;
        };
        let said = |role: ArchiveRole, thinking: bool, text: &str| {
            let text = text.trim().to_owned();
            (!text.is_empty()).then(|| {
                let body = match role {
                    ArchiveRole::User => return prompt(id.clone(), when, &text),
                    ArchiveRole::Assistant if thinking => BlockBody::Thinking { text },
                    ArchiveRole::Assistant => BlockBody::Assistant { text },
                };
                block(id.clone(), when, body)
            })
        };
        if let Some(text) = shown {
            changes.extend(said(ArchiveRole::User, false, &text).map(BlockChange::New));
            return;
        }
        if kind(&line) != Some("response_item") {
            return;
        }
        let field = |key: &str| payload.get(key).and_then(Value::as_str);
        match field("type") {
            Some(called @ ("function_call" | "custom_tool_call" | "local_shell_call")) => {
                let (name, subject) = match called {
                    "local_shell_call" => (
                        "shell",
                        tool_subject(payload.get("action").unwrap_or(&Value::Null), &SUBJECT_KEYS),
                    ),
                    _ => (field("name").unwrap_or("tool"), called_on(payload)),
                };
                let call = tool_call(id.clone(), when, name, &subject);
                if let Some(named) = field("call_id") {
                    self.running.insert(named.to_owned(), call.clone());
                }
                changes.push(BlockChange::New(call));
            }
            Some("web_search_call") => {
                let subject =
                    tool_subject(payload.get("action").unwrap_or(&Value::Null), &["query"]);
                let call = tool_call(id.clone(), when, "web_search", &subject);
                changes.push(BlockChange::New(tool_result(call, false, "")));
            }
            Some(
                "function_call_output" | "custom_tool_call_output" | "local_shell_call_output",
            ) => {
                if let Some(call) = field("call_id").and_then(|named| self.running.remove(named)) {
                    let (output, failed) = answered(payload.get("output").unwrap_or(&Value::Null));
                    changes.push(BlockChange::Changed(tool_result(call, failed, &output)));
                }
            }
            _ => {
                let Some((role, text, thinking)) = item(payload, self.shown) else {
                    return;
                };
                let block = said(role, thinking, &text);
                if role == ArchiveRole::User {
                    self.held = block;
                } else {
                    changes.extend(block.map(BlockChange::New));
                }
            }
        }
    }
}

/// What a call names: its `arguments`, a JSON object as text, or its
/// `input`, which is free text and for a patch names the files it changes.
fn called_on(payload: &Value) -> String {
    let text = |key: &str| payload.get(key).and_then(Value::as_str);
    if let Some(arguments) = text("arguments") {
        return match serde_json::from_str::<Value>(arguments) {
            Ok(input) => tool_subject(&input, &SUBJECT_KEYS),
            Err(_) => arguments.to_owned(),
        };
    }
    let input = text("input").unwrap_or_default();
    let files: Vec<&str> = input
        .lines()
        .filter_map(|line| {
            ["*** Add File: ", "*** Update File: ", "*** Delete File: "]
                .iter()
                .find_map(|says| line.strip_prefix(says))
        })
        .map(str::trim)
        .collect();
    if input.trim_start().starts_with("*** Begin Patch") && !files.is_empty() {
        files.join(", ")
    } else {
        input.to_owned()
    }
}

/// A call's output as text, and whether it says the call failed. Codex has
/// written it as text, as a list of parts, as an object with `content` and
/// `success`, and as text that is itself JSON with `output` and the exit
/// code in `metadata`.
fn answered(output: &Value) -> (String, bool) {
    match output {
        Value::String(text) => {
            if let Ok(Value::Object(kept)) = serde_json::from_str::<Value>(text)
                && let Some(output) = kept.get("output").and_then(Value::as_str)
            {
                let code = kept
                    .get("metadata")
                    .and_then(|metadata| metadata.get("exit_code")?.as_i64());
                return (output.to_owned(), code.is_some_and(|code| code != 0));
            }
            (text.clone(), says_failed(text))
        }
        Value::Array(parts) => {
            let text = joined_texts(parts);
            let failed = says_failed(&text);
            (text, failed)
        }
        Value::Object(kept) => {
            let (text, failed) = answered(kept.get("content").unwrap_or(&Value::Null));
            let refused = kept.get("success").and_then(Value::as_bool) == Some(false);
            (text, failed || refused)
        }
        _ => (String::new(), false),
    }
}

/// Whether the head Codex writes over a call's output says it failed: a
/// script that failed, a call refused or interrupted, or an exit code that is
/// not 0. The output itself starts at `Output:` and is not read for it.
fn says_failed(text: &str) -> bool {
    let first = text.lines().next().unwrap_or_default();
    if ["Script failed", "aborted by user", "Tool call blocked"]
        .iter()
        .any(|says| first.starts_with(says))
    {
        return true;
    }
    text.lines()
        .take(6)
        .take_while(|line| !line.starts_with("Output:"))
        .filter_map(|line| {
            ["Exit code: ", "Process exited with code "]
                .iter()
                .find_map(|says| line.strip_prefix(says))
        })
        .any(|code| code.trim().parse::<i64>().is_ok_and(|code| code != 0))
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::ToolState;
    use serde_json::json;

    use super::*;
    use crate::agent::live::peer_message;
    use crate::session::SessionId;

    fn line(kind: &str, payload: Value) -> Value {
        json!({ "timestamp": "2026-10-09T08:53:20.000Z", "type": kind, "payload": payload })
    }

    fn given(text: &str) -> Value {
        line(
            "response_item",
            json!({ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": text }] }),
        )
    }

    fn showed(text: &str) -> Value {
        line(
            "event_msg",
            json!({ "type": "user_message", "message": text }),
        )
    }

    fn read(reader: &mut Reader, from: usize, lines: &[Value]) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        for (n, line) in lines.iter().enumerate() {
            reader.line(from + n, line.to_string().as_bytes(), &mut changes);
        }
        changes
    }

    /// Each change as its block's id and text, or a tool's name, summary,
    /// state and output.
    fn told(changes: &[BlockChange]) -> Vec<(String, String)> {
        changes
            .iter()
            .map(|change| {
                let (BlockChange::New(block) | BlockChange::Changed(block)) = change;
                let told = match &block.body {
                    BlockBody::User { text } => format!("user: {text}"),
                    BlockBody::Assistant { text } => format!("assistant: {text}"),
                    BlockBody::Thinking { text } => format!("thinking: {text}"),
                    BlockBody::Tool {
                        name,
                        summary,
                        state,
                        output,
                        ..
                    } => {
                        let output = output.as_ref().map(|output| output.text.as_str());
                        format!("{name}({summary}) {state:?} {output:?}")
                    }
                };
                (block.id.clone(), told)
            })
            .collect()
    }

    fn told_as(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected
            .iter()
            .map(|(id, told)| ((*id).to_owned(), (*told).to_owned()))
            .collect()
    }

    #[test]
    fn a_prompt_the_tui_showed_is_taken_once_in_place_of_the_item_before_it() {
        let read = read(
            &mut Reader::new("C"),
            0,
            &[
                given("<environment_context>\n</environment_context>"),
                given("fix it"),
                showed("fix it"),
                given("context nobody typed"),
                line(
                    "response_item",
                    json!({ "type": "reasoning", "summary": [{ "text": "Looking." }] }),
                ),
                line(
                    "response_item",
                    json!({ "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "Done." }] }),
                ),
                line(
                    "event_msg",
                    json!({ "type": "agent_message", "message": "Done." }),
                ),
            ],
        );
        assert_eq!(
            told(&read),
            told_as(&[
                ("c:2", "user: fix it"),
                ("c:4", "thinking: Looking."),
                ("c:5", "assistant: Done."),
            ])
        );
    }

    #[test]
    fn a_prompt_only_the_item_records_is_told_at_the_next_line() {
        let mut reader = Reader::new("c");
        assert!(read(&mut reader, 0, &[given("fix it")]).is_empty());
        let next = read(
            &mut reader,
            1,
            &[line("event_msg", json!({ "type": "item_completed" }))],
        );
        assert_eq!(told(&next), told_as(&[("c:0", "user: fix it")]));
    }

    #[test]
    fn another_sessions_message_is_its_senders_row_however_it_is_recorded() {
        let typed = peer_message("docs", SessionId(4), "Merged.");
        let read = read(
            &mut Reader::new("c"),
            0,
            &[
                given(&typed),
                line("event_msg", json!({ "type": "item_completed" })),
                showed(&typed),
            ],
        );
        let row = "Message from docs(Merged.) Done Some(\"Merged.\")";
        assert_eq!(told(&read), told_as(&[("c:0", row), ("c:2", row)]));
    }

    #[test]
    fn a_call_is_done_or_failed_by_the_output_with_its_id() {
        let call = |id: &str, name: &str, arguments: Value| {
            line(
                "response_item",
                json!({ "type": "function_call", "name": name, "arguments": arguments.to_string(), "call_id": id }),
            )
        };
        let output = |id: &str, output: Value| {
            line(
                "response_item",
                json!({ "type": "function_call_output", "call_id": id, "output": output }),
            )
        };
        let read = read(
            &mut Reader::new("c"),
            0,
            &[
                call(
                    "1",
                    "shell_command",
                    json!({ "command": "ls", "workdir": "." }),
                ),
                line(
                    "response_item",
                    json!({ "type": "custom_tool_call", "name": "apply_patch", "call_id": "2",
                        "input": "*** Begin Patch\n*** Update File: a.rs\n@@\n*** Add File: b.rs\n*** End Patch" }),
                ),
                output(
                    "1",
                    json!("Exit code: 2\nWall time: 1s\nOutput:\nno such file"),
                ),
                line(
                    "response_item",
                    json!({ "type": "custom_tool_call_output", "call_id": "2",
                        "output": [{ "type": "input_text", "text": "Script completed" }] }),
                ),
                output("9", json!("no call has this id")),
                line(
                    "response_item",
                    json!({ "type": "web_search_call", "action": { "type": "search", "query": "tokio" } }),
                ),
            ],
        );
        assert_eq!(
            told(&read),
            told_as(&[
                ("c:0", "shell_command(ls) Running None"),
                ("c:1", "apply_patch(a.rs, b.rs) Running None"),
                (
                    "c:0",
                    "shell_command(ls) Failed Some(\"Exit code: 2\\nWall time: 1s\\nOutput:\\nno such file\")"
                ),
                (
                    "c:1",
                    "apply_patch(a.rs, b.rs) Done Some(\"Script completed\")"
                ),
                ("c:5", "web_search(tokio) Done None"),
            ])
        );
        assert!(matches!(&read[2], BlockChange::Changed(_)));
    }

    #[test]
    fn every_form_of_output_says_whether_the_call_failed() {
        let failed = |output: Value| {
            let call = tool_call("a".into(), 0, "t", "");
            let (text, failed) = answered(&output);
            match tool_result(call, failed, &text).body {
                BlockBody::Tool { state, output, .. } => {
                    (state == ToolState::Failed, output.map(|output| output.text))
                }
                _ => unreachable!(),
            }
        };
        let said = |text: &str| Some(text.to_owned());
        assert_eq!(
            failed(json!("{\"output\":\"x\",\"metadata\":{\"exit_code\":1}}")),
            (true, said("x"))
        );
        assert_eq!(
            failed(json!({ "content": "no", "success": false })),
            (true, said("no"))
        );
        assert!(failed(json!([{ "type": "input_text", "text": "Script failed\nWall time" }])).0);
        assert!(failed(json!("aborted by user after 3.1s")).0);
        assert!(!failed(json!("Exit code: 0\nOutput:\nfine")).0);
        // What the command printed is not its exit code.
        assert!(!failed(json!("Exit code: 0\nOutput:\nExit code: 3")).0);
        assert_eq!(failed(Value::Null), (false, None));
    }
}
