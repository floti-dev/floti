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
//!
//! **A patch is told by an event** (`FileChange`, or `patch_apply_end` in an
//! older rollout) that holds each file's change. Codex applies one inside a
//! script it runs, so the event names no recorded call and is a block of its
//! own, called `apply_patch`; where it does name one, the change is that
//! call's, and so is its failure, whichever of the event and the call's
//! output comes first.
//!
//! **Pictures are `data:` addresses in the items**: beside a prompt's text,
//! among the parts of a call's output, and as the `result` of an
//! `image_generation_call`, which is a call with no output item.
//!
//! **A script in the background** is a call whose output says it is running
//! with a cell's id. It ended once a `wait` for that cell answers anything
//! else, or the turn was interrupted.
//!
//! **The model** is in each turn's `turn_context`, a local one by its id alone, and **the context** in the
//! `token_count` after each answer, with the window Codex gives the model.
//! After a compaction nothing is known of it until the next one.

use std::collections::HashMap;
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;

use floti_protocol::channels::sessions::{
    ArchiveRole, BackgroundTaskKind, BlockBody, ContextUse, ConversationBlock, EditChange,
    FileEdit, ModelUse, TodoItem,
};
use serde_json::{Value, json};

use super::history::{item, kind, shown_prompt};
use super::lines::{self, Encoding};
use super::local::PROVIDER;
use crate::agent::edits;
use crate::agent::live::{
    Background, BackgroundLog, BlockChange, Called, LineAt, RecordReader, block, joined_texts,
    parse_line, prompt, tell, todo_list, todos_bytes, tool_call, tool_failed, tool_result,
    tool_subject, with_edits, with_todos,
};
use crate::agent::local::RECORDED_PREFIX;
use crate::agent::pictures::{self, Picture};
use crate::agent::transcript::parse_instant;
use crate::conversation::{edit_weight, weight};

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

#[derive(Clone)]
pub(super) struct Reader {
    id: String,
    /// The rollout shows prompts as the TUI did, so the items are not read
    /// for them.
    shown: bool,
    /// An item that reads as a prompt, until the next line.
    held: Option<ConversationBlock>,
    /// The pictures of the line before, where it was a `user` item.
    attached: Vec<Picture>,
    /// The calls with no output yet, by `call_id`.
    running: HashMap<String, Call>,
    /// The `apply_patch` calls answered before any event of their patch.
    answered: HashMap<String, Arc<ConversationBlock>>,
    background: BackgroundLog,
    using: ModelUse,
    /// The conversation runs on this computer's models.
    is_local: bool,
}

/// A call with no output yet.
#[derive(Clone)]
struct Call {
    block: ConversationBlock,
    /// It is a call of `apply_patch` itself.
    patches: bool,
    /// What the event of its patch said it changed, and whether it failed.
    patched: Option<(Vec<FileEdit>, bool)>,
    /// The to-do list it writes.
    todos: Vec<TodoItem>,
    /// What it goes by if it runs in the background.
    called: Called,
    /// The cell it waits for.
    waits_for: Option<String>,
}

/// What Codex leaves out of both sides of the share its own screen gives, as
/// its prompt and tools always take it (`BASELINE_TOKENS` in its source).
const ALWAYS_THERE: u64 = 12_000;

/// How far into a rollout its first prompt is looked for.
const HEAD_BYTES: u64 = 1024 * 1024;

impl Reader {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_lowercase(),
            shown: false,
            held: None,
            attached: Vec::new(),
            running: HashMap::new(),
            answered: HashMap::new(),
            background: BackgroundLog::default(),
            using: ModelUse::default(),
            is_local: false,
        }
    }

    /// A reader that begins within the plain rollout `file`. Whether it shows
    /// prompts and whose models it runs on is told at its beginning.
    pub fn within(id: &str, file: &Path) -> io::Result<Self> {
        let mut head = Self::new(id);
        let mut changes = Vec::new();
        lines::for_each_line_from(file, Encoding::Plain, LineAt::default(), |at, line| {
            head.line(at, line, &mut changes);
            changes.clear();
            if head.shown || at.start > HEAD_BYTES {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        Ok(Self {
            shown: head.shown,
            is_local: head.is_local,
            ..Self::new(id)
        })
    }

    /// Takes what `line` says of the model and the context.
    fn use_told(&mut self, line: &Value) {
        let Some(payload) = line.get("payload") else {
            return;
        };
        let event = payload.get("type").and_then(Value::as_str);
        match (kind(line), event) {
            (Some("session_meta"), _) => {
                let provider = payload.get("model_provider").and_then(Value::as_str);
                self.is_local = provider == Some(PROVIDER);
            }
            (Some("turn_context"), _) => {
                if let Some(model) = payload.get("model").and_then(Value::as_str) {
                    let prefix = if self.is_local { RECORDED_PREFIX } else { "" };
                    self.using.model = Some(format!("{prefix}{model}"));
                }
            }
            (Some("compacted"), _) => self.using.context = None,
            (Some("event_msg"), Some("token_count")) => {
                // One with no `info` tells the account's limits alone.
                let Some(info) = payload.get("info") else {
                    return;
                };
                let last = info
                    .get("last_token_usage")
                    .and_then(|usage| usage.get("total_tokens")?.as_u64());
                if let Some(tokens) = last {
                    let window = info
                        .get("model_context_window")
                        .and_then(Value::as_u64)
                        .filter(|window| tokens <= *window && *window > ALWAYS_THERE);
                    self.using.context = Some(match window {
                        Some(window) => ContextUse {
                            tokens: tokens.saturating_sub(ALWAYS_THERE),
                            window: Some(window - ALWAYS_THERE),
                        },
                        None => ContextUse {
                            tokens,
                            window: None,
                        },
                    });
                }
            }
            _ => {}
        }
    }

    /// A call answered `output`: it went on in the background, or what it
    /// waited for ended.
    fn went_on(&mut self, call: &Call, output: &str, at: u64) {
        let Some(says) = output.strip_prefix("Script ") else {
            return;
        };
        let cell = says
            .strip_prefix("running with cell ID ")
            .and_then(|rest| rest.split_whitespace().next());
        match (cell, &call.waits_for) {
            (Some(cell), None) => {
                let command = BackgroundTaskKind::Command;
                self.background
                    .started(cell, command, &call.called, at, None, None);
            }
            (None, Some(cell)) => self.background.ended(cell),
            _ => {}
        }
    }
}

impl RecordReader for Reader {
    fn line(&mut self, at: LineAt, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(line) = parse_line(line) else {
            return;
        };
        self.use_told(&line);
        let id = format!("{}:{}", self.id, at.number);
        let when = line
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_instant);
        let shown = shown_prompt(&line);
        if shown.is_some() {
            self.shown = true;
            self.held = None;
        }
        let mut attached = std::mem::take(&mut self.attached);
        if let Some(held) = self.held.take() {
            tell(
                BlockChange::New,
                held,
                std::mem::take(&mut attached),
                changes,
            );
        }
        let (Some(when), Some(payload)) = (when, line.get("payload")) else {
            return;
        };
        if let Some(text) = shown {
            if let Some(block) = asked(id, when, &text, &attached) {
                tell(BlockChange::New, block, attached, changes);
            }
            return;
        }
        if let Some(patch) = patch(&line) {
            if let Some(call) = patch.id.and_then(|named| self.running.get_mut(named)) {
                call.patched = Some((patch.edits, patch.failed));
                return;
            }
            if let Some(call) = patch.id.and_then(|named| self.answered.remove(named)) {
                let call = Arc::unwrap_or_clone(call);
                changes.push(BlockChange::Changed(if patch.failed {
                    tool_failed(call)
                } else {
                    with_edits(call, patch.edits)
                }));
                return;
            }
            let call = tool_call(id, when, "apply_patch", &patch.files);
            let told = tool_result(call, patch.failed, patch.output);
            changes.push(BlockChange::New(with_edits(told, patch.edits)));
            return;
        }
        let field = |key: &str| payload.get(key).and_then(Value::as_str);
        if kind(&line) == Some("event_msg") && field("type") == Some("turn_aborted") {
            for left in self.background.running() {
                self.background.ended(&left.task.id);
            }
        }
        if kind(&line) != Some("response_item") {
            return;
        }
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
                    let running = Call {
                        block: call.clone(),
                        patches: name == "apply_patch",
                        patched: None,
                        todos: planned(payload).unwrap_or_default(),
                        called: script_called(field("input").unwrap_or(&subject)),
                        waits_for: waits_for(payload),
                    };
                    self.running.insert(named.to_owned(), running);
                }
                changes.push(BlockChange::New(call));
            }
            Some("web_search_call") => {
                let subject =
                    tool_subject(payload.get("action").unwrap_or(&Value::Null), &["query"]);
                let call = tool_call(id.clone(), when, "web_search", &subject);
                changes.push(BlockChange::New(tool_result(call, false, "")));
            }
            Some("image_generation_call") => {
                let subject = field("revised_prompt").unwrap_or_default();
                let call = tool_call(id.clone(), when, "image_generation", subject);
                let picture = field("result")
                    .and_then(|made| pictures::recorded(made, at, "/payload/result".to_owned()));
                let failed = field("status") == Some("failed");
                tell(
                    BlockChange::New,
                    tool_result(call, failed, ""),
                    picture.into_iter().collect(),
                    changes,
                );
            }
            Some(
                "function_call_output" | "custom_tool_call_output" | "local_shell_call_output",
            ) => {
                if let Some((named, call)) =
                    field("call_id").and_then(|named| self.running.remove_entry(named))
                {
                    let (output, failed) = answered(payload.get("output").unwrap_or(&Value::Null));
                    self.went_on(&call, &output, when);
                    let told = call.patched.is_some();
                    let (edits, declined) = call.patched.unwrap_or_default();
                    let failed = failed || declined;
                    let mut block = with_edits(tool_result(call.block, failed, &output), edits);
                    if call.patches && !told {
                        self.answered.insert(named, Arc::new(block.clone()));
                    }
                    if !failed {
                        block = with_todos(block, call.todos);
                    }
                    let pictures = match payload.get("output") {
                        Some(parts @ Value::Array(_)) => pictures_in(parts, "/payload/output", at),
                        Some(output) => output.get("content").map_or_else(Vec::new, |parts| {
                            pictures_in(parts, "/payload/output/content", at)
                        }),
                        None => Vec::new(),
                    };
                    tell(BlockChange::Changed, block, pictures, changes);
                }
            }
            _ => {
                if field("type") == Some("message")
                    && field("role") == Some("user")
                    && let Some(parts) = payload.get("content")
                {
                    self.attached = pictures_in(parts, "/payload/content", at);
                }
                let Some((role, text, thinking)) = item(payload, self.shown) else {
                    return;
                };
                if role == ArchiveRole::User {
                    self.held = asked(id, when, &text, &self.attached);
                    return;
                }
                let text = text.trim().to_owned();
                if !text.is_empty() {
                    let body = if thinking {
                        BlockBody::Thinking { text }
                    } else {
                        BlockBody::Assistant { text }
                    };
                    changes.push(BlockChange::New(block(id, when, body)));
                }
            }
        }
    }

    fn bytes(&self) -> usize {
        let running = self.running.iter().map(|(id, call)| {
            let patched = call.patched.iter().flat_map(|(edits, _)| edits);
            size_of::<Call>()
                + id.len()
                + weight(&call.block)
                + patched.map(edit_weight).sum::<usize>()
                + todos_bytes(&call.todos)
                + call.called.bytes()
                + call.waits_for.as_ref().map_or(0, String::len)
        });
        let answered = self.answered.iter().map(|(id, block)| {
            // Its first fork and the reader have it.
            let is_first = Arc::strong_count(block) <= 2;
            size_of::<String>() + id.len() + if is_first { weight(block) } else { 0 }
        });
        running.chain(answered).sum::<usize>()
            + self.held.as_ref().map_or(0, weight)
            + self.attached.iter().map(Picture::bytes).sum::<usize>()
            + self.background.bytes()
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

/// What a script goes by: the first command line it runs, else its own text.
fn script_called(script: &str) -> Called {
    let command = command_in(script).unwrap_or_else(|| script.to_owned());
    Called::of(&json!({ "command": command }), "description", "command")
}

/// The first command line written out in a script, as the `cmd` of what it
/// calls.
fn command_in(script: &str) -> Option<String> {
    script.match_indices("cmd").find_map(|(at, key)| {
        let rest = script[at + key.len()..].trim_start_matches(['"', '\'']);
        let mut written = rest.trim_start().strip_prefix(':')?.trim_start().chars();
        let quote = written.next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
        let mut command = String::new();
        while let Some(c) = written.next() {
            match c {
                _ if c == quote => return Some(command),
                '\\' => match written.next()? {
                    'n' => command.push('\n'),
                    escaped => command.push(escaped),
                },
                _ => command.push(c),
            }
        }
        None
    })
}

/// The cell a call of `wait` waits for.
fn waits_for(call: &Value) -> Option<String> {
    if call.get("name")?.as_str()? != "wait" {
        return None;
    }
    let arguments: Value = serde_json::from_str(call.get("arguments")?.as_str()?).ok()?;
    match arguments.get("cell_id")? {
        Value::String(cell) => Some(cell.clone()),
        Value::Number(cell) => Some(cell.to_string()),
        _ => None,
    }
}

/// What the person asked with `text` and the pictures `attached`, or `None`
/// where there is nothing of either.
fn asked(id: String, at: u64, text: &str, attached: &[Picture]) -> Option<ConversationBlock> {
    let text = if attached.is_empty() {
        text.trim()
    } else {
        pictures::without_tags(text)
    };
    (!text.is_empty() || !attached.is_empty()).then(|| prompt(id, at, text))
}

/// The pictures among an item's `parts`, a list at `under` in the line `at`.
fn pictures_in(parts: &Value, under: &str, at: LineAt) -> Vec<Picture> {
    pictures::recorded_in(parts, under, "/image_url", at)
}

/// What the event of a patch says of it.
struct Patch<'a> {
    id: Option<&'a str>,
    /// The files it names, on one line.
    files: String,
    /// One a file, or none where one of them cannot be read.
    edits: Vec<FileEdit>,
    /// It was not applied, or was declined.
    failed: bool,
    output: &'a str,
}

/// The patch a rollout's `line` is the event of, or `None` for any other
/// line.
fn patch(line: &Value) -> Option<Patch<'_>> {
    if kind(line) != Some("event_msg") {
        return None;
    }
    let payload = line.get("payload")?;
    let (told, id) = match payload.get("type")?.as_str()? {
        "item_completed" => {
            let item = payload.get("item")?;
            if item.get("type")?.as_str()? != "FileChange" {
                return None;
            }
            (item, "id")
        }
        "patch_apply_end" => (payload, "call_id"),
        _ => return None,
    };
    let field = |key: &str| told.get(key).and_then(Value::as_str);
    let changes = told.get("changes")?.as_object()?;
    let failed = matches!(field("status"), Some("failed" | "declined"))
        || told.get("success").and_then(Value::as_bool) == Some(false);
    let said = |key: &str| field(key).filter(|text| !text.trim().is_empty());
    let output = if failed {
        said("stderr").or(said("stdout"))
    } else {
        said("stdout")
    };
    Some(Patch {
        id: field(id),
        files: changes
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        edits: changes
            .iter()
            .map(|(path, change)| file_edit(path, change))
            .collect::<Option<_>>()
            .unwrap_or_default(),
        failed,
        output: output.unwrap_or_default(),
    })
}

/// One file's change, as Codex records it.
fn file_edit(path: &str, change: &Value) -> Option<FileEdit> {
    let text = |key: &str| change.get(key).and_then(Value::as_str);
    let whole = |of| Some(edits::of_content(path, of, text("content")?));
    match text("type")? {
        "add" => whole(EditChange::Added),
        "delete" => whole(EditChange::Deleted),
        "update" => edits::of_unified(path, text("move_path"), text("unified_diff")?),
        _ => None,
    }
}

/// The to-do list a call of `update_plan` writes.
fn planned(call: &Value) -> Option<Vec<TodoItem>> {
    if call.get("name")?.as_str()? != "update_plan" {
        return None;
    }
    let arguments: Value = serde_json::from_str(call.get("arguments")?.as_str()?).ok()?;
    todo_list(arguments.get("plan")?, "step")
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
    use floti_protocol::channels::sessions::{TodoState, ToolState};
    use serde_json::json;

    use base64::Engine as _;

    use super::*;
    use crate::agent::live::{peer_message, todo};
    use crate::agent::pictures::PictureAt;
    use crate::session::SessionId;
    use crate::testkit::pictures::png;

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
            let at = LineAt {
                number: from + n,
                start: 0,
            };
            reader.line(at, line.to_string().as_bytes(), &mut changes);
        }
        changes
    }

    #[test]
    fn the_model_and_context_follow_each_turn_and_a_compaction() {
        let mut reader = Reader::new("C");
        let mut after = |lines: &[Value]| {
            read(&mut reader, 0, lines);
            let ModelUse { model, context } = reader.using();
            (
                model,
                context.map(|context| (context.tokens, context.window)),
            )
        };
        let turn = |model: &str| line("turn_context", json!({ "cwd": "/work", "model": model }));
        let count = |tokens: u64, window: Value| {
            let info = json!({
                "last_token_usage": { "input_tokens": tokens - 5, "output_tokens": 5, "total_tokens": tokens },
                "total_token_usage": { "total_tokens": 9_000_000 },
                "model_context_window": window,
            });
            line("event_msg", json!({ "type": "token_count", "info": info }))
        };
        let limits = line("event_msg", json!({ "type": "token_count", "info": null }));
        let model = |id: &str| Some(id.to_owned());

        assert_eq!(after(&[turn("gpt-a")]), (model("gpt-a"), None));
        let first = (model("gpt-a"), Some((72_000, Some(260_000))));
        assert_eq!(after(&[count(84_000, json!(272_000))]), first);
        assert_eq!(after(&[limits]), first);
        assert_eq!(
            after(&[turn("gpt-b"), count(90_000, json!(128_000))]),
            (model("gpt-b"), Some((78_000, Some(116_000))))
        );
        assert_eq!(
            after(&[line("compacted", json!({ "message": "" }))]),
            (model("gpt-b"), None)
        );
        assert_eq!(
            after(&[count(7_000, Value::Null)]),
            (model("gpt-b"), Some((7_000, None)))
        );
    }

    /// Each change as its block's id and text, or a tool's name, summary,
    /// state and output.
    fn told(changes: &[BlockChange]) -> Vec<(String, String)> {
        changes
            .iter()
            .filter_map(|change| {
                let (BlockChange::New(block) | BlockChange::Changed(block)) = change else {
                    return None;
                };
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
                Some((block.id.clone(), told))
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

    /// A patch's event, new and old, with `id`, `changes` and `status`.
    fn patched(id: &str, changes: Value, status: &str) -> [Value; 2] {
        let mut item = json!({ "type": "FileChange", "id": id, "changes": changes,
            "status": status, "stdout": "Success.", "stderr": "" });
        let new = line(
            "event_msg",
            json!({ "type": "item_completed", "item": item.clone() }),
        );
        item["type"] = json!("patch_apply_end");
        item["call_id"] = item["id"].take();
        item["success"] = json!(status == "completed");
        [new, line("event_msg", item)]
    }

    fn tool(change: &BlockChange) -> (&str, ToolState, &[FileEdit], &[TodoItem]) {
        let (BlockChange::New(block) | BlockChange::Changed(block)) = change else {
            panic!("{change:?} is no block");
        };
        match &block.body {
            BlockBody::Tool {
                summary,
                state,
                edits,
                todos,
                ..
            } => (summary, *state, edits, todos),
            other => panic!("{other:?} is no tool call"),
        }
    }

    /// Where the pictures of each block are, by its id: the line and the
    /// pointer.
    fn pictured(changes: &[BlockChange]) -> Vec<(String, Vec<(usize, String)>)> {
        changes
            .iter()
            .filter_map(|change| {
                let BlockChange::Pictured { id, at } = change else {
                    return None;
                };
                let places = at.iter().map(|at| match at {
                    PictureAt::Recorded { line, pointer } => (line.number, pointer.clone()),
                    PictureAt::File(path) => panic!("no file: {path:?}"),
                });
                Some((id.clone(), places.collect()))
            })
            .collect()
    }

    fn data(bytes: &[u8]) -> String {
        format!(
            "data:image/png;base64,{}",
            base64::prelude::BASE64_STANDARD.encode(bytes)
        )
    }

    #[test]
    fn a_prompts_pictures_go_with_its_words_and_codexs_own_do_not_show() {
        let picture = data(&png(8, 6));
        let attached = |text: &str| {
            line(
                "response_item",
                json!({ "type": "message", "role": "user", "content": [
                    { "type": "input_text", "text": "<image name=[Image #1] path=\"/tmp/a b.png\">" },
                    { "type": "input_image", "image_url": picture, "detail": "original" },
                    { "type": "input_text", "text": "</image>" },
                    { "type": "input_text", "text": text },
                ]}),
            )
        };
        let next = line("event_msg", json!({ "type": "item_completed" }));
        let at = |line: usize| vec![(line, "/payload/content/1/image_url".to_owned())];

        let items = read(
            &mut Reader::new("c"),
            0,
            &[
                attached("[Image #1] why is it red?"),
                next.clone(),
                attached("[Image #1]"),
                next.clone(),
                given("and now?"),
                next,
            ],
        );
        assert_eq!(
            told(&items),
            told_as(&[
                ("c:0", "user: why is it red?"),
                ("c:2", "user: "),
                ("c:4", "user: and now?"),
            ])
        );
        assert_eq!(
            pictured(&items),
            [("c:0".to_owned(), at(0)), ("c:2".to_owned(), at(2))]
        );

        // Where the TUI's own record of a prompt is taken, the pictures are
        // those of the item before it, for the first prompt and the next.
        let shown = read(
            &mut Reader::new("c"),
            0,
            &[
                attached("[Image #1] red?"),
                showed("[Image #1] red?"),
                attached("[Image #1]"),
                showed("[Image #1]"),
                given("thanks"),
                showed("thanks"),
            ],
        );
        assert_eq!(
            told(&shown),
            told_as(&[
                ("c:1", "user: red?"),
                ("c:3", "user: "),
                ("c:5", "user: thanks")
            ])
        );
        assert_eq!(
            pictured(&shown),
            [("c:1".to_owned(), at(0)), ("c:3".to_owned(), at(2))]
        );
    }

    #[test]
    fn a_calls_pictures_are_in_its_output_and_a_made_one_is_a_call() {
        let picture = data(&png(8, 6));
        let image = json!({ "type": "input_image", "image_url": picture });
        let call = |id: &str| {
            line(
                "response_item",
                json!({ "type": "custom_tool_call", "name": "exec", "input": "look", "call_id": id }),
            )
        };
        let output = |id: &str, output: Value| {
            line(
                "response_item",
                json!({ "type": "custom_tool_call_output", "call_id": id, "output": output }),
            )
        };
        let read = read(
            &mut Reader::new("c"),
            0,
            &[
                call("1"),
                call("2"),
                output(
                    "1",
                    json!([{ "type": "input_text", "text": "seen" }, image]),
                ),
                output("2", json!({ "content": [image], "success": true })),
                line(
                    "response_item",
                    json!({ "type": "image_generation_call", "id": "ig", "status": "completed",
                            "revised_prompt": "a red door", "result": picture.split_once(',').unwrap().1 }),
                ),
            ],
        );
        assert_eq!(
            told(&read)[2..],
            told_as(&[
                ("c:0", "exec(look) Done Some(\"seen\")"),
                ("c:1", "exec(look) Done None"),
                ("c:4", "image_generation(a red door) Done None"),
            ])
        );
        let place = |id: &str, line: usize, pointer: &str| {
            (id.to_owned(), vec![(line, pointer.to_owned())])
        };
        assert_eq!(
            pictured(&read),
            [
                place("c:0", 2, "/payload/output/1/image_url"),
                place("c:1", 3, "/payload/output/content/0/image_url"),
                place("c:4", 4, "/payload/result"),
            ]
        );
    }

    #[test]
    fn a_patch_is_a_block_of_its_own_with_an_edit_a_file() {
        let changes = json!({
            "a.rs": { "type": "update", "unified_diff": "@@ -3 +3 @@\n-one\n+two\n", "move_path": null },
            "b.rs": { "type": "add", "content": "new\n" },
            "c.rs": { "type": "delete", "content": "old\n" },
            "d.rs": { "type": "update", "unified_diff": "", "move_path": "e.rs" },
        });
        let edits = [
            edits::of_unified("a.rs", None, "@@ -3 +3 @@\n-one\n+two\n").unwrap(),
            edits::of_content("b.rs", EditChange::Added, "new"),
            edits::of_content("c.rs", EditChange::Deleted, "old"),
            edits::of_unified("d.rs", Some("e.rs"), "").unwrap(),
        ];
        for event in patched("exec-1", changes, "completed") {
            let read = read(&mut Reader::new("c"), 4, &[event]);
            let summary = "apply_patch(a.rs, b.rs, c.rs, d.rs) Done Some(\"Success.\")";
            assert_eq!(told(&read), told_as(&[("c:4", summary)]));
            assert!(matches!(read[0], BlockChange::New(_)));
            assert_eq!(tool(&read[0]).2, edits);
        }
    }

    #[test]
    fn a_patch_declined_or_failed_is_a_failed_block() {
        let changes = json!({ "b.rs": { "type": "add", "content": "new\n" } });
        for status in ["failed", "declined"] {
            for event in patched("exec-1", changes.clone(), status) {
                let read = read(&mut Reader::new("c"), 0, &[event]);
                let (_, state, edits, _) = tool(&read[0]);
                assert_eq!((state, edits), (ToolState::Failed, &[][..]), "{status}");
            }
        }
    }

    #[test]
    fn a_patch_with_a_change_not_known_here_keeps_its_block_and_no_edit() {
        let changes = json!({
            "a.rs": { "type": "update", "unified_diff": "no diff" },
            "b.rs": { "type": "add", "content": "new\n" },
        });
        for event in patched("exec-1", changes, "completed") {
            let read = read(&mut Reader::new("c"), 0, &[event]);
            let (summary, state, edits, _) = tool(&read[0]);
            assert_eq!((summary, state), ("a.rs, b.rs", ToolState::Done));
            assert_eq!(edits, []);
        }
        let other = json!({ "type": "item_completed", "item": { "type": "Plan", "id": "1" } });
        assert_eq!(
            read(&mut Reader::new("c"), 0, &[line("event_msg", other)]),
            []
        );
    }

    #[test]
    fn a_patch_that_names_a_recorded_call_is_that_calls_whichever_record_comes_first() {
        let changes = json!({ "b.rs": { "type": "add", "content": "new\n" } });
        let call = json!({ "type": "custom_tool_call", "name": "apply_patch", "call_id": "7",
            "input": "*** Begin Patch\n*** Add File: b.rs\n+new\n*** End Patch" });
        for (status, said, state, edits) in [
            ("completed", "ok", ToolState::Done, 1),
            ("declined", "patch rejected by user", ToolState::Failed, 0),
            ("failed", "patch did not apply", ToolState::Failed, 0),
            // The output alone says it failed.
            (
                "completed",
                "aborted by user after 1s",
                ToolState::Failed,
                0,
            ),
        ] {
            let output =
                json!({ "type": "custom_tool_call_output", "call_id": "7", "output": said });
            let output = line("response_item", output);
            for event in patched("7", changes.clone(), status) {
                for records in [[event.clone(), output.clone()], [output.clone(), event]] {
                    let mut reader = Reader::new("c");
                    let called = read(&mut reader, 0, &[line("response_item", call.clone())]);
                    assert_eq!(
                        told(&called),
                        told_as(&[("c:0", "apply_patch(b.rs) Running None")])
                    );
                    let read = read(&mut reader, 1, &records);
                    let last = format!("apply_patch(b.rs) {state:?} Some({said:?})");
                    assert_eq!(told(&read[read.len() - 1..]), told_as(&[("c:0", &last)]));
                    assert!(read.iter().all(|c| matches!(c, BlockChange::Changed(_))));
                    assert_eq!(tool(read.last().unwrap()).2.len(), edits, "{status}");
                }
            }
        }
    }

    #[test]
    fn a_plan_is_the_to_do_list_once_it_is_taken() {
        let todos_after = |arguments: Value, output: &str| {
            let call = json!({ "type": "function_call", "name": "update_plan", "call_id": "1",
                "arguments": arguments.to_string() });
            let output =
                json!({ "type": "function_call_output", "call_id": "1", "output": output });
            let read = read(
                &mut Reader::new("c"),
                0,
                &[line("response_item", call), line("response_item", output)],
            );
            assert_eq!(read.len(), 2);
            tool(&read[1]).3.to_vec()
        };
        let plan = json!({ "explanation": "Two steps", "plan": [
            { "step": "Read", "status": "completed" },
            { "step": "Write", "status": "in_progress" },
        ] });
        assert_eq!(
            todos_after(plan.clone(), "Plan updated"),
            [todo("Read", TodoState::Done), todo("Write", TodoState::Now)]
        );
        assert_eq!(todos_after(plan, "aborted by user after 1s"), []);
        assert_eq!(todos_after(json!({ "plan": "Read" }), "Plan updated"), []);
    }

    #[test]
    fn a_script_runs_in_the_background_until_a_wait_for_it_ends_or_the_turn_is_interrupted() {
        let script = |id: &str, input: &str| json!({ "type": "custom_tool_call", "name": "exec", "call_id": id, "input": input });
        let waits = |id: &str, cell: &str| {
            json!({ "type": "function_call", "name": "wait", "call_id": id,
                "arguments": json!({ "cell_id": cell }).to_string() })
        };
        let says = |id: &str, text: &str| {
            json!({ "type": "custom_tool_call_output", "call_id": id,
                "output": [{ "type": "input_text", "text": text }] })
        };
        let mut reader = Reader::new("c");
        let mut after = |payloads: &[Value]| {
            let lines: Vec<Value> = payloads
                .iter()
                .map(|payload| line("response_item", payload.clone()))
                .collect();
            read(&mut reader, 0, &lines);
            names(&reader)
        };
        let test = r#"const r = await tools.exec_command({ cmd: "pnpm \"test\"" }); text(r)"#;
        let went_on = "Script running with cell ID 7\nWall time 10.0 seconds\nOutput:\n";
        assert_eq!(
            after(&[script("1", test), says("1", went_on)]),
            [r#"pnpm "test""#]
        );
        // One that is over at once never was, and one with no command goes by its text.
        let told = after(&[
            script("2", "await rest()"),
            says("2", "Script completed\nOutput:\n"),
        ]);
        assert_eq!(told, [r#"pnpm "test""#]);
        let eight = "Script running with cell ID 8\n";
        let told = after(&[script("3", "await rest()"), says("3", eight)]);
        assert_eq!(told, [r#"pnpm "test""#, "await rest()"]);
        // A wait may end before what it waits for, and an interrupted one says nothing of it.
        assert_eq!(after(&[waits("4", "7"), says("4", went_on)]).len(), 2);
        assert_eq!(
            after(&[waits("5", "7"), says("5", "aborted by user after 1s")]).len(),
            2
        );
        assert_eq!(
            after(&[waits("6", "7"), says("6", "Script failed\n")]),
            ["await rest()"]
        );
        read(
            &mut reader,
            0,
            &[line("event_msg", json!({ "type": "turn_aborted" }))],
        );
        assert_eq!(names(&reader), [""; 0]);
    }

    fn names(reader: &Reader) -> Vec<String> {
        let running = reader.background().unwrap();
        running.into_iter().map(|held| held.task.name).collect()
    }

    #[test]
    fn a_scripts_command_line_is_read_in_each_way_it_is_quoted() {
        for (script, command) in [
            ("tools.exec_command({cmd:`git log`})", Some("git log")),
            (r"tools.exec_command({ 'cmd': 'a \'b\'' })", Some("a 'b'")),
            (r#"const cmd = 1; f({"cmd": "a\nb"})"#, Some("a\nb")),
            ("tools.exec_command({ cmd: built })", None),
            ("tools.exec_command({ cmd: \"cut", None),
        ] {
            assert_eq!(command_in(script).as_deref(), command, "{script}");
        }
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
