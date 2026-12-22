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

use std::collections::{HashMap, HashSet};

use floti_protocol::channels::sessions::{ArchiveRole, BlockBody, ConversationBlock};
use serde_json::Value;

use super::history::{TurnRow, row_with, turn_row};
use crate::agent::live::{
    BlockChange, RecordReader, block, joined_texts, message_from, parse_line, prompt, report,
    tool_call, tool_result, tool_subject,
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
    /// A queued message's own id too, so one recorded as a turn under that
    /// id as well is taken once.
    seen: HashSet<String>,
    /// The calls with no result yet, by the id a result names.
    running: HashMap<String, ConversationBlock>,
}

impl RecordReader for Reader {
    fn line(&mut self, _at: usize, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(value) = parse_line(line) else {
            return;
        };
        if marked(&value, "isSidechain") || marked(&value, "isCompactSummary") {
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
        if !self.seen.insert(row.uuid.to_owned()) {
            return;
        }
        if let Some(queued) = queued
            && !self.seen.insert(queued.to_owned())
        {
            return;
        }
        let id = |n: usize| format!("{}:{n}", row.uuid);
        let sent = match sender {
            Sender::Person => None,
            Sender::Task(origin) => Some(notice(id(0), row.at, origin, &whole(row.content))),
            Sender::Peer(origin) => Some(peer(id(0), row.at, origin, &whole(row.content))),
        };
        if let Some(sent) = sent {
            changes.push(BlockChange::New(sent));
            return;
        }
        let said = |n: usize, text: &str| match row.role {
            ArchiveRole::User => typed(id(n), row.at, text),
            ArchiveRole::Assistant => {
                let text = text.trim().to_owned();
                (!text.is_empty()).then(|| block(id(n), row.at, BlockBody::Assistant { text }))
            }
        };
        if let Some(text) = row.content.as_str() {
            changes.extend(said(0, text).map(BlockChange::New));
            return;
        }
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

/// What a background task came to. Its notice is
/// `<task-notification>` around a `<status>`, a `<summary>` and, where the
/// task has something to say, a `<result>` or a monitor's `<event>`, each
/// escaped as XML text.
fn notice(id: String, at: u64, origin: &Value, text: &str) -> ConversationBlock {
    // What a task reported may hold any tag, so the rest is read before it.
    let head = ["<result>", "<event>"]
        .iter()
        .filter_map(|tag| text.find(tag))
        .min()
        .map_or(text, |from| &text[..from]);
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
    use floti_protocol::channels::sessions::{ToolOutput, ToolState};
    use serde_json::json;

    use super::*;
    use crate::agent::live::peer_message;
    use crate::session::SessionId;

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
        Reader::default().line(0, b"{\"type\":\"user\", not json", &mut changes);
        assert!(changes.is_empty());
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
}
