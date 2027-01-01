//! An OpenCode conversation as a file of lines, and the blocks it makes.
//!
//! OpenCode keeps its conversations in a database that Floti does not open. A
//! file of this shape is made in two ways: Floti's plugin writes one in the
//! launch folder as the session goes, and [`super::history`] writes one from
//! what OpenCode's own server says of a past conversation. A line is one of
//!
//! - `{"session": {…}}`, what the conversation is called and where it ran;
//! - `{"message": {…}}`, a message as OpenCode keeps it;
//! - `{"event": "session.…", "id": …, "at": …, "data": {…}}`, one thing that
//!   happened in it, from which OpenCode makes its messages;
//! - `{"background": {…}, "at": …}`, a call that left something running in the
//!   background, with its `name`, `input` and `metadata`. The plugin writes it
//!   before the turn goes on, and the events of the call may come after it;
//! - `{"earlier": …}`, in place of what no longer fits the file;
//! - `{"undone": {…}}`, a line the user has undone and may bring back.
//!
//! A message and the events it was made from give blocks of the same ids, so a
//! line about something told before changes it. A line holds no picture and no
//! credential: whoever writes one leaves them out ([`kept`]).

use std::collections::HashSet;

use floti_protocol::channels::sessions::{
    BackgroundTaskKind, BlockBody, ContextUse, ConversationBlock, EditChange, FileEdit, ModelUse,
};
use serde_json::{Map, Value, json};

use crate::agent::edits;
use crate::agent::live::{
    Background, BackgroundLog, BlockChange, Called, LineAt, RecordReader, block, parse_line,
    prompt, report, tell, todo_list, tool_call, tool_failed, tool_result, tool_subject,
    value_bytes, with_edits, with_todos,
};
use crate::agent::pictures::{self, Picture};
use crate::agent::transcript::parse_instant;

/// What says what a tool was called on, the most telling first.
const SUBJECT_KEYS: [&str; 8] = [
    "command",
    "pattern",
    "path",
    "url",
    "query",
    "description",
    "name",
    "code",
];

/// The most kept of a message's own text, and of any other in a line.
const TEXT_BYTES: usize = crate::agent::live::BLOCK_TEXT_BYTES;
const OTHER_BYTES: usize = 64 * 1024;

/// What OpenCode has in a message that no block is made of: what a provider
/// answered with, which sign-in was used, and its own snapshots.
const LEFT_OUT: [&str; 4] = ["native", "snapshot", "credentialID", "instructionDelta"];

/// What begins the message OpenCode sends itself once something in the
/// background is over.
const BACKGROUND_RESULT: &str = "<background-result ";

/// `value` as a line keeps it: without pictures and [`LEFT_OUT`], its texts
/// cut to what a block shows. The plugin does the same.
pub(super) fn kept(value: Value) -> Value {
    fn cut(text: String, most: usize) -> String {
        if text.len() <= most {
            return text;
        }
        text[..text.floor_char_boundary(most)].to_owned()
    }
    match value {
        Value::Object(fields) => {
            let is_picture = |name: &str, value: &Value| match (name, value) {
                ("data", Value::String(_)) => true,
                ("uri", Value::String(uri)) => uri.starts_with("data:"),
                _ => false,
            };
            let fields: Map<String, Value> = fields
                .into_iter()
                .filter(|(name, value)| {
                    !LEFT_OUT.contains(&name.as_str()) && !is_picture(name, value)
                })
                .map(|(name, value)| match value {
                    Value::String(text) if name == "text" || name == "summary" => {
                        (name, cut(text, TEXT_BYTES).into())
                    }
                    value => (name, kept(value)),
                })
                .collect();
            Value::Object(fields)
        }
        Value::Array(items) => items.into_iter().map(kept).collect(),
        Value::String(text) => cut(text, OTHER_BYTES).into(),
        other => other,
    }
}

/// The line of a message as OpenCode keeps it.
pub(super) fn message_line(message: Value) -> String {
    json!({ "message": kept(message) }).to_string()
}

/// What the user said in `line`, a message or the event of one: a picture
/// alone is something said, without words.
pub(super) fn said_in(line: &Value) -> Option<&str> {
    let (of, said) = match line.get("message") {
        Some(message) => (message, message),
        None => {
            let item = line.pointer("/data/item")?;
            (item, item.get("payload")?)
        }
    };
    (text(of, "type") == Some("user")).then(|| text(said, "text").unwrap_or_default())
}

fn text<'v>(value: &'v Value, key: &str) -> Option<&'v str> {
    value.get(key)?.as_str()
}

/// A time as OpenCode gives one: epoch milliseconds, or a date.
pub(super) fn moment(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    value
        .as_u64()
        .or_else(|| value.as_f64().map(|ms| ms.max(0.0) as u64))
        .or_else(|| parse_instant(value.as_str()?))
}

/// A call with no result yet.
#[derive(Clone)]
struct Call {
    /// Its message's id and its own.
    of: (String, String),
    name: String,
    input: Value,
    at: u64,
}

impl Call {
    fn block(&self) -> ConversationBlock {
        let id = format!("{}.{}", self.of.0, self.of.1);
        let subject = tool_subject(&self.input, &SUBJECT_KEYS);
        tool_call(id, self.at, &self.name, &subject)
    }
}

/// What a call came to.
struct Outcome<'v> {
    failed: bool,
    content: Option<&'v Value>,
    error: Option<&'v Value>,
    metadata: Option<&'v Value>,
}

#[derive(Clone, Default)]
pub(super) struct Reader {
    /// The blocks told of, by their ids.
    told: HashSet<String>,
    running: Vec<Call>,
    background: BackgroundLog,
    /// What a line of its own said runs in the background. The result of its
    /// call says it again, and may come after its end.
    noted: HashSet<String>,
    using: ModelUse,
    /// The last error told, which OpenCode says of the answer and of its turn.
    error: Option<String>,
}

impl Reader {
    fn tell(
        &mut self,
        block: ConversationBlock,
        pictures: Vec<Picture>,
        changes: &mut Vec<BlockChange>,
    ) {
        let told = if self.told.insert(block.id.clone()) {
            BlockChange::New
        } else {
            BlockChange::Changed
        };
        tell(told, block, pictures, changes);
    }

    fn say(&mut self, id: String, at: u64, body: BlockBody, changes: &mut Vec<BlockChange>) {
        if let BlockBody::User { text }
        | BlockBody::Assistant { text }
        | BlockBody::Thinking { text } = &body
            && !text.trim().is_empty()
        {
            self.tell(block(id, at, body), Vec::new(), changes);
        }
    }

    fn report(
        &mut self,
        id: String,
        at: u64,
        name: &str,
        said: &str,
        failed: bool,
        changes: &mut Vec<BlockChange>,
    ) {
        self.tell(
            report(id, at, name, said, failed, said),
            Vec::new(),
            changes,
        );
    }

    fn model(&mut self, model: Option<&Value>) {
        if let Some(model) = model
            && let (Some(provider), Some(id)) = (text(model, "providerID"), text(model, "id"))
        {
            self.using.model = Some(format!("{provider}/{id}"));
        }
    }

    fn tokens(&mut self, tokens: Option<&Value>) {
        let Some(tokens) = tokens else { return };
        let count = |pointer: &str| tokens.pointer(pointer).and_then(Value::as_u64);
        let parts = [
            "/input",
            "/output",
            "/reasoning",
            "/cache/read",
            "/cache/write",
        ];
        let sum: u64 = parts.into_iter().filter_map(count).sum();
        if sum > 0 {
            self.using.context = Some(ContextUse {
                tokens: sum,
                window: None,
            });
        }
    }

    /// The turn is over: a call without a result will have none.
    fn give_up(&mut self, changes: &mut Vec<BlockChange>) {
        for call in std::mem::take(&mut self.running) {
            self.tell(tool_failed(call.block()), Vec::new(), changes);
        }
    }

    fn failed(
        &mut self,
        id: String,
        at: u64,
        error: Option<&Value>,
        changes: &mut Vec<BlockChange>,
    ) {
        let Some(error) = error.filter(|error| text(error, "type") != Some("aborted")) else {
            return;
        };
        let why = text(error, "message")
            .or_else(|| error.pointer("/data/message")?.as_str())
            .unwrap_or_default();
        if !why.is_empty() && self.error.as_deref() != Some(why) {
            self.error = Some(why.to_owned());
            self.report(id, at, "Error", why, true, changes);
        }
    }

    fn user(&mut self, id: &str, at: u64, sent: &Value, changes: &mut Vec<BlockChange>) {
        self.error = None;
        let (words, pictures) = sent_with_pictures(sent);
        if !words.is_empty() || !pictures.is_empty() {
            self.tell(prompt(id.to_owned(), at, words), pictures, changes);
        }
    }

    /// A message nobody typed: the end of something in the background, or a
    /// notice with a description for the user.
    fn synthetic(&mut self, id: &str, at: u64, sent: &Value, changes: &mut Vec<BlockChange>) {
        let said = text(sent, "text").unwrap_or_default();
        if let Some((attributes, rest)) = said
            .trim_start()
            .strip_prefix(BACKGROUND_RESULT)
            .and_then(|rest| rest.split_once(">\n"))
        {
            let named = |name: &str| {
                let (_, value) = attributes.split_once(&format!("{name}=\""))?;
                value.split('"').next()
            };
            let shell = sent.pointer("/metadata/shellID").and_then(Value::as_str);
            for ended in [named("sessionID"), shell].into_iter().flatten() {
                self.background.ended(ended);
            }
            let body = rest
                .rsplit_once("</background-result>")
                .map_or(rest, |(body, _)| body)
                .trim();
            let name = match named("kind") {
                Some("subagent") => "Subagent finished",
                Some("shell") => "Command finished",
                _ => "Background task finished",
            };
            self.report(id.to_owned(), at, name, body, false, changes);
        } else if let Some(shown) = text(sent, "description") {
            let block = report(id.to_owned(), at, "Notice", shown, false, said);
            self.tell(block, Vec::new(), changes);
        }
    }

    fn called(&mut self, call: Call, changes: &mut Vec<BlockChange>) {
        self.tell(call.block(), Vec::new(), changes);
        self.running.retain(|held| held.of != call.of);
        self.running.push(call);
    }

    fn settled(
        &mut self,
        of: (&str, &str),
        at: u64,
        came: &Outcome<'_>,
        changes: &mut Vec<BlockChange>,
    ) {
        let found = self
            .running
            .iter()
            .position(|call| (call.of.0.as_str(), call.of.1.as_str()) == of);
        let Some(call) = found.map(|found| self.running.remove(found)) else {
            return;
        };
        let mut output = content_text(came.content);
        if output.trim().is_empty()
            && let Some(error) = came.error
        {
            output = text(error, "message").unwrap_or_default().to_owned();
        }
        if !came.failed
            && let Some((id, kind)) = left_running(&call.name, came.metadata)
            && !self.noted.contains(id)
        {
            self.goes_on(id, kind, &call.input, at);
        }
        let mut block = with_edits(
            tool_result(call.block(), came.failed, &output),
            edited(&call, came.metadata),
        );
        if call.name == "todowrite" && !came.failed {
            block = with_todos(block, todos(&call.input));
        }
        self.tell(block, Vec::new(), changes);
    }

    /// Notes that a call given `input` left `id` running in the background.
    fn goes_on(&mut self, id: &str, kind: BackgroundTaskKind, input: &Value, at: u64) {
        let called = Called::of(input, "description", "command");
        self.background.started(id, kind, &called, at, None, None);
    }

    /// Notes what the plugin says a call left running.
    fn noted(&mut self, call: &Value, at: u64) {
        let name = text(call, "name").unwrap_or_default();
        if let Some((id, kind)) = left_running(name, call.get("metadata"))
            && self.noted.insert(id.to_owned())
        {
            let input = call.get("input").unwrap_or(&Value::Null);
            self.goes_on(id, kind, input, at);
        }
    }

    fn message(&mut self, message: &Value, changes: &mut Vec<BlockChange>) {
        let (Some(id), Some(at)) = (
            text(message, "id"),
            moment(message.pointer("/time/created")),
        ) else {
            return;
        };
        let own = || id.to_owned();
        let status = text(message, "status");
        match text(message, "type") {
            Some("user") => {
                self.give_up(changes);
                self.user(id, at, message, changes);
            }
            Some("synthetic") => self.synthetic(id, at, message, changes),
            Some("skill") => {
                let name = text(message, "name").unwrap_or_default();
                let read = text(message, "text").unwrap_or_default();
                let block = report(own(), at, "Skill", name, false, read);
                self.tell(block, Vec::new(), changes);
            }
            Some("shell") => {
                let id = text(message, "shellID").unwrap_or(id).to_owned();
                self.shell(id, at, message, message.get("output"), changes);
            }
            Some("assistant") => self.answer(id, at, message, changes),
            Some("compaction") if status == Some("completed") => {
                self.using.context = None;
                let summary = text(message, "summary").unwrap_or_default();
                self.report(own(), at, "Compacted", summary, false, changes);
            }
            Some("compaction") if status == Some("failed") => {
                self.failed(own(), at, message.get("error"), changes);
            }
            Some("model-switched") => self.model(message.get("model")),
            Some("idle") => {
                self.give_up(changes);
                self.failed(own(), at, message.get("error"), changes);
            }
            _ => {}
        }
    }

    /// A command the person ran with `!`: `shell` as OpenCode tells of one.
    fn shell(
        &mut self,
        id: String,
        at: u64,
        shell: &Value,
        output: Option<&Value>,
        changes: &mut Vec<BlockChange>,
    ) {
        let command = text(shell, "command").unwrap_or_default();
        let block = if text(shell, "status") == Some("running") {
            tool_call(id, at, "shell", command)
        } else {
            let failed = shell.get("exit").and_then(Value::as_i64) != Some(0);
            let printed = output
                .and_then(|output| output.as_str().or_else(|| text(output, "output")))
                .unwrap_or_default();
            report(id, at, "shell", command, failed, printed)
        };
        self.tell(block, Vec::new(), changes);
    }

    fn answer(&mut self, id: &str, at: u64, message: &Value, changes: &mut Vec<BlockChange>) {
        self.model(message.get("model"));
        let (mut texts, mut thoughts) = (0, 0);
        let parts = message.get("content").and_then(Value::as_array);
        for part in parts.into_iter().flatten() {
            let said = || text(part, "text").unwrap_or_default().trim().to_owned();
            let began = |pointer: &str| moment(part.pointer(pointer));
            match text(part, "type") {
                Some("text") => {
                    let body = BlockBody::Assistant { text: said() };
                    self.say(text_id(id, texts), at, body, changes);
                    texts += 1;
                }
                Some("reasoning") => {
                    let body = BlockBody::Thinking { text: said() };
                    let at = began("/time/created").unwrap_or(at);
                    self.say(thought_id(id, thoughts), at, body, changes);
                    thoughts += 1;
                }
                Some("tool") => {
                    let at = began("/time/ran")
                        .or_else(|| began("/time/created"))
                        .unwrap_or(at);
                    self.tool(id, at, part, changes);
                }
                _ => {}
            }
        }
        self.tokens(message.get("tokens"));
        self.failed(format!("{id}.error"), at, message.get("error"), changes);
    }

    /// A tool call as a message holds it, as far as it came.
    fn tool(&mut self, message: &str, at: u64, part: &Value, changes: &mut Vec<BlockChange>) {
        let (Some(id), Some(state)) = (text(part, "id"), part.get("state")) else {
            return;
        };
        let status = text(state, "status");
        if status == Some("streaming") {
            return;
        }
        self.called(
            Call {
                of: (message.to_owned(), id.to_owned()),
                name: text(part, "name").unwrap_or("tool").to_owned(),
                input: state.get("input").cloned().unwrap_or(Value::Null),
                at,
            },
            changes,
        );
        if status != Some("running") {
            let came = Outcome {
                failed: status != Some("completed"),
                content: state.get("content"),
                error: state.get("error"),
                metadata: state.get("metadata"),
            };
            let at = moment(part.pointer("/time/completed")).unwrap_or(at);
            self.settled((message, id), at, &came, changes);
        }
    }

    fn event(
        &mut self,
        kind: &str,
        event: &str,
        at: u64,
        data: &Value,
        changes: &mut Vec<BlockChange>,
    ) {
        // A message made from an event is named for it.
        let own = || event.replacen("evt_", "msg_", 1);
        let message = text(data, "assistantMessageID").unwrap_or_default();
        let ordinal = || data.get("ordinal").and_then(Value::as_u64).unwrap_or(0);
        let said = || text(data, "text").unwrap_or_default().trim().to_owned();
        let call = text(data, "id").unwrap_or_default();
        match kind {
            "session.inbox.delivered" => {
                let id = text(data, "inboxID").unwrap_or_default();
                let sent = data.pointer("/item/payload").unwrap_or(&Value::Null);
                match data.pointer("/item/type").and_then(Value::as_str) {
                    Some("user") => self.user(id, at, sent, changes),
                    Some("synthetic") => self.synthetic(id, at, sent, changes),
                    _ => {}
                }
            }
            "session.synthetic" => self.synthetic(&own(), at, data, changes),
            "session.skill.activated" => {
                let name = text(data, "name").unwrap_or_default();
                let read = text(data, "text").unwrap_or_default();
                let block = report(own(), at, "Skill", name, false, read);
                self.tell(block, Vec::new(), changes);
            }
            "session.shell.started" | "session.shell.ended" => {
                // One command is two events, and the row is the command's.
                if let Some(shell) = data.get("shell")
                    && let Some(id) = text(shell, "id")
                {
                    self.shell(id.to_owned(), at, shell, data.get("output"), changes);
                }
            }
            "session.step.started" => self.model(data.get("model")),
            "session.step.ended" => self.tokens(data.get("tokens")),
            "session.step.failed" => {
                self.failed(format!("{message}.error"), at, data.get("error"), changes);
            }
            "session.text.ended" => {
                let body = BlockBody::Assistant { text: said() };
                self.say(text_id(message, ordinal()), at, body, changes);
            }
            "session.reasoning.ended" => {
                let body = BlockBody::Thinking { text: said() };
                self.say(thought_id(message, ordinal()), at, body, changes);
            }
            "session.tool.called" => self.called(
                Call {
                    of: (message.to_owned(), call.to_owned()),
                    name: text(data, "name").unwrap_or("tool").to_owned(),
                    input: data.get("input").cloned().unwrap_or(Value::Null),
                    at,
                },
                changes,
            ),
            "session.tool.success" | "session.tool.failed" => {
                let came = Outcome {
                    failed: kind == "session.tool.failed",
                    content: data.get("content"),
                    error: data.get("error"),
                    metadata: data.get("metadata"),
                };
                self.settled((message, call), at, &came, changes);
            }
            "session.compaction.ended" => {
                self.using.context = None;
                let summary = text(data, "text").unwrap_or_default();
                self.report(own(), at, "Compacted", summary, false, changes);
            }
            "session.model.selected" => self.model(data.get("model")),
            "session.execution.succeeded"
            | "session.execution.failed"
            | "session.execution.interrupted" => {
                self.give_up(changes);
                self.failed(own(), at, data.get("error"), changes);
            }
            _ => {}
        }
    }
}

impl RecordReader for Reader {
    fn line(&mut self, _: LineAt, line: &[u8], changes: &mut Vec<BlockChange>) {
        let Some(line) = parse_line(line) else { return };
        if let Some(message) = line.get("message") {
            self.message(message, changes);
        } else if let (Some(kind), Some(at)) = (text(&line, "event"), moment(line.get("at"))) {
            let data = line.get("data").unwrap_or(&Value::Null);
            let id = text(&line, "id").unwrap_or_default();
            self.event(kind, id, at, data, changes);
        } else if let (Some(call), Some(at)) = (line.get("background"), moment(line.get("at"))) {
            self.noted(call, at);
        } else if let Some(at) = moment(line.get("earlier")) {
            let id = "earlier".to_owned();
            self.report(
                id,
                at,
                "Earlier messages",
                "They are in History.",
                false,
                changes,
            );
        }
    }

    fn bytes(&self) -> usize {
        let running = self.running.iter().map(|call| {
            size_of::<Call>()
                + call.of.0.len()
                + call.of.1.len()
                + call.name.len()
                + value_bytes(&call.input)
        });
        let ids = self.told.iter().chain(&self.noted);
        running
            .chain(ids.map(|id| size_of::<String>() + id.len()))
            .sum::<usize>()
            + self.error.as_ref().map_or(0, String::len)
            + self.background.bytes()
    }

    fn fork(&self) -> Box<dyn RecordReader> {
        Box::new(self.clone())
    }

    fn background(&self) -> Option<Vec<Background>> {
        Some(self.background.running())
    }

    fn using(&self) -> ModelUse {
        self.using.clone()
    }
}

/// What a call of the tool `name` left running, by what its result's
/// `metadata` says.
fn left_running<'v>(
    name: &str,
    metadata: Option<&'v Value>,
) -> Option<(&'v str, BackgroundTaskKind)> {
    let metadata = metadata.filter(|metadata| text(metadata, "status") == Some("running"))?;
    let (key, kind) = match name {
        "subagent" => ("sessionID", BackgroundTaskKind::Agent),
        "shell" => ("shellID", BackgroundTaskKind::Command),
        _ => return None,
    };
    Some((text(metadata, key)?, kind))
}

fn text_id(message: &str, ordinal: u64) -> String {
    format!("{message}.text{ordinal}")
}

fn thought_id(message: &str, ordinal: u64) -> String {
    format!("{message}.thought{ordinal}")
}

/// What a tool answered, or a text in place of its parts.
fn content_text(content: Option<&Value>) -> String {
    let parts = content.and_then(Value::as_array).into_iter().flatten();
    let texts: Vec<&str> = parts.filter_map(|part| text(part, "text")).collect();
    texts.join("\n")
}

/// The user's list as `input` leaves it. One given up is not on it any more.
fn todos(input: &Value) -> Vec<floti_protocol::channels::sessions::TodoItem> {
    let entries: Value = input
        .get("todos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|entry| text(entry, "status") != Some("cancelled"))
        .cloned()
        .collect();
    todo_list(&entries, "content").unwrap_or_default()
}

/// The words of `sent` and the pictures that came with it, each a file it
/// names. A tag OpenCode put for one before or after the words is left out.
fn sent_with_pictures(sent: &Value) -> (&str, Vec<Picture>) {
    let mut words = text(sent, "text").unwrap_or_default().trim();
    let mut pictures = Vec::new();
    let files = sent.get("files").and_then(Value::as_array);
    for file in files.into_iter().flatten() {
        let is_picture = text(file, "mime").is_some_and(|mime| mime.starts_with("image/"));
        if !is_picture {
            continue;
        }
        let named = file
            .pointer("/source/uri")
            .and_then(Value::as_str)
            .and_then(path_of)
            .and_then(|path| pictures::named(&path));
        pictures.extend(named);
        if let Some(tag) = file.pointer("/mention/text").and_then(Value::as_str) {
            words = words
                .strip_prefix(tag)
                .or_else(|| words.strip_suffix(tag))
                .unwrap_or(words)
                .trim();
        }
    }
    (words, pictures)
}

/// The path `uri` names, which is one already or a `file:` address.
fn path_of(uri: &str) -> Option<String> {
    if !uri.starts_with("file:") {
        return Some(uri.to_owned());
    }
    let path = url::Url::parse(uri).ok()?.to_file_path().ok()?;
    Some(path.to_string_lossy().into_owned())
}

/// What `call` changed in files, by the patches of its result.
fn edited(call: &Call, metadata: Option<&Value>) -> Vec<FileEdit> {
    let files = metadata
        .and_then(|metadata| metadata.get("files"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    // Its call names the file as the agent did, where it is of one.
    let path = text(&call.input, "path").filter(|_| files.len() == 1);
    files
        .iter()
        .filter_map(|file| {
            let path = path.or_else(|| text(file, "file"))?;
            let mut edit = edits::of_unified(path, None, text(file, "patch")?)?;
            edit.change = match text(file, "status") {
                Some("added") => EditChange::Added,
                Some("deleted") => EditChange::Deleted,
                _ => EditChange::Changed,
            };
            let count = |key: &str| u32::try_from(file.get(key)?.as_u64()?).ok();
            // The whole change's, where its patch was cut.
            let (added, removed) = (count("additions"), count("deletions"));
            edit.truncated = added.is_some_and(|added| added > edit.added)
                || removed.is_some_and(|removed| removed > edit.removed);
            edit.added = added.unwrap_or(edit.added);
            edit.removed = removed.unwrap_or(edit.removed);
            Some(edit)
        })
        .collect()
}

#[cfg(test)]
mod tests;
