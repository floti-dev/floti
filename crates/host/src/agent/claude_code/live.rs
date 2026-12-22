//! Claude Code's transcript as the blocks of a live conversation.
//!
//! The rows [`super::history`] takes as somebody's turn are the ones read
//! here, each content block one block, named by its row's `uuid` and its
//! place in the row. A `tool_use` runs until the `tool_result` naming its id
//! arrives in a later `user` row. Besides what history skips, a subagent's
//! rows (`isSidechain`) and the summary Claude Code writes when it compacts
//! its context (`isCompactSummary`) are not this conversation's turns.

use std::collections::{HashMap, HashSet};

use floti_protocol::channels::sessions::{ArchiveRole, BlockBody, ConversationBlock};
use serde_json::Value;

use super::history::turn_row;
use crate::agent::live::{
    BlockChange, RecordReader, block, joined_texts, parse_line, tool_call, tool_result,
    tool_subject,
};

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
    seen: HashSet<String>,
    /// The calls with no result yet, by the id a result names.
    running: HashMap<String, ConversationBlock>,
}

impl RecordReader for Reader {
    fn line(&mut self, _at: usize, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(value) = parse_line(line) else {
            return;
        };
        let Some(row) = turn_row(&value) else {
            return;
        };
        let marked = |key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
        if marked("isSidechain") || marked("isCompactSummary") {
            return;
        }
        if !self.seen.insert(row.uuid.to_owned()) {
            return;
        }
        let said = |text: &str| {
            let text = text.trim().to_owned();
            (!text.is_empty()).then(|| match row.role {
                ArchiveRole::User => BlockBody::User { text },
                ArchiveRole::Assistant => BlockBody::Assistant { text },
            })
        };
        let id = |n: usize| format!("{}:{n}", row.uuid);
        if let Some(text) = row.content.as_str() {
            changes.extend(said(text).map(|body| BlockChange::New(block(id(0), row.at, body))));
            return;
        }
        for (n, part) in row.content.as_array().into_iter().flatten().enumerate() {
            let field = |key: &str| part.get(key).and_then(Value::as_str);
            let new = match (field("type"), row.role) {
                (Some("text"), _) => field("text")
                    .and_then(said)
                    .map(|body| block(id(n), row.at, body)),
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
                    let call = tool_call(id(n), row.at, field("name").unwrap_or("tool"), &subject);
                    if let Some(named) = field("id") {
                        self.running.insert(named.to_owned(), call.clone());
                    }
                    Some(call)
                }
                (Some("tool_result"), ArchiveRole::User) => {
                    if let Some(call) =
                        field("tool_use_id").and_then(|named| self.running.remove(named))
                    {
                        let failed = part.get("is_error").and_then(Value::as_bool) == Some(true);
                        let output = match part.get("content") {
                            Some(Value::String(text)) => text.clone(),
                            Some(Value::Array(parts)) => joined_texts(parts),
                            _ => String::new(),
                        };
                        changes.push(BlockChange::Changed(tool_result(call, failed, &output)));
                    }
                    None
                }
                _ => None,
            };
            changes.extend(new.map(BlockChange::New));
        }
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::{ToolOutput, ToolState};
    use serde_json::json;

    use super::*;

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
            reader.line(0, row.to_string().as_bytes(), &mut changes);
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
        let call =
            |id: &str, name: &str, summary: &str, state, output: Option<&str>| BlockBody::Tool {
                name: name.to_owned(),
                summary: summary.to_owned(),
                state,
                output: output.map(|text| {
                    let _ = id;
                    ToolOutput {
                        text: text.to_owned(),
                        truncated: false,
                    }
                }),
            };
        assert_eq!(
            calls,
            [
                new(
                    "a1:0",
                    call("t1", "Read", "src/main.rs", ToolState::Running, None)
                ),
                new(
                    "a1:1",
                    call("t2", "Bash", "cargo test", ToolState::Running, None)
                ),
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
                    call(
                        "t2",
                        "Bash",
                        "cargo test",
                        ToolState::Failed,
                        Some("exit 1")
                    )
                ),
                changed(
                    "a1:0",
                    call(
                        "t1",
                        "Read",
                        "src/main.rs",
                        ToolState::Done,
                        Some("fn main() {}")
                    )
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
        Reader::default().line(0, b"{\"type\":\"user\", not json", &mut changes);
        assert!(changes.is_empty());
    }
}
