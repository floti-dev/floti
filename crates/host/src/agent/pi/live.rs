//! Pi's session file as the blocks of a live conversation, by the entries
//! [`super::history`] reads, each block named by its entry as history names a
//! message.
//!
//! The conversation is the way to the file's last entry
//! ([`super::entries::Branch`]): the reader reads the file for that way first,
//! and passes over what is not on it. An entry added since that follows
//! another than the last one makes it [`branched`](RecordReader::branched),
//! and the record is read again.
//!
//! An answer's text, thinking and tool calls are parts of one entry, and each
//! call's result an entry of its own that names the call. Pi writes every
//! result of an answer before the next one, so a call still without one when a
//! prompt or an answer comes never finished. An `edit`'s result has its
//! unified diff; a `write`'s call the whole new text.
//!
//! **A picture sent from Floti** is a path in its message, to a file that goes
//! with the session's launch folder. Pi reads it with its `read` tool, whose
//! result keeps a copy, and from then on the message shows that one.
//!
//! **The model and the context** are on each answer. How large the window is,
//! and that a compaction made the count unknown, the launch folder's note says
//! while the session runs ([`counted`]). Nothing says what runs in the
//! background.

use std::path::Path;

use floti_protocol::channels::sessions::{
    BlockBody, ContextUse, ConversationBlock, EditChange, FileEdit, ModelUse,
};
use serde_json::Value;

use super::entries::{self, Branch, HEADER, Place, Sent, text};
use super::note;
use crate::agent::edits;
use crate::agent::live::{
    BlockChange, LaunchedWith, LineAt, RecordReader, block, parse_line, prompt, report, tell,
    tool_call, tool_failed, tool_result, tool_subject, value_bytes, with_edits,
};
use crate::agent::pictures::{self, Picture, PictureAt};
use crate::conversation::weight;

/// What says what a tool was called on, the most telling first.
const SUBJECT_KEYS: [&str; 6] = ["command", "path", "pattern", "url", "query", "task"];

#[derive(Clone)]
pub(super) struct Reader {
    conversation: String,
    branch: Branch,
    branched: bool,
    /// The last answer's calls that have no result yet.
    running: Vec<Call>,
    /// The messages with a picture the record has no copy of yet.
    named: Vec<Named>,
    using: ModelUse,
}

/// A message with pictures that are files it names.
#[derive(Clone)]
struct Named {
    block: ConversationBlock,
    pictures: Vec<Picture>,
}

impl Named {
    fn is_waiting(&self) -> bool {
        self.pictures
            .iter()
            .any(|picture| matches!(picture.at, PictureAt::File(_)))
    }
}

/// A call with no result yet.
#[derive(Clone)]
struct Call {
    id: String,
    name: String,
    arguments: Value,
    block: ConversationBlock,
}

impl Reader {
    /// A reader of `file`, which conversation `conversation` is in. A file
    /// that cannot be read here fails the read this is for as well.
    pub fn new(conversation: &str, file: &Path) -> Self {
        Self::on(conversation, Branch::read(file).unwrap_or_default())
    }

    /// A reader of `file` from the line `at` on, or `None` for a file whose
    /// entries have no ids of their own.
    pub fn within(conversation: &str, file: &Path, at: LineAt) -> Option<Self> {
        let branch = Branch::read_from(file, at).ok()??;
        Some(Self::on(conversation, branch))
    }

    fn on(conversation: &str, branch: Branch) -> Self {
        Self {
            conversation: conversation.to_owned(),
            branch,
            branched: false,
            running: Vec::new(),
            named: Vec::new(),
            using: ModelUse::default(),
        }
    }

    /// The conversation went on without these calls' results.
    fn give_up(&mut self, changes: &mut Vec<BlockChange>) {
        changes.extend(
            self.running
                .drain(..)
                .map(|call| BlockChange::Changed(tool_failed(call.block))),
        );
    }

    fn message(
        &mut self,
        id: String,
        when: u64,
        at: LineAt,
        message: &Value,
        changes: &mut Vec<BlockChange>,
    ) {
        let content = message.get("content").unwrap_or(&Value::Null);
        match text(message, "role") {
            Some("user") => {
                self.give_up(changes);
                let Sent { words, pictures } = entries::sent(content, at);
                if !words.is_empty() || !pictures.is_empty() {
                    let sent = Named {
                        block: prompt(id, when, &words),
                        pictures,
                    };
                    let (block, pictures) = (sent.block.clone(), sent.pictures.clone());
                    tell(BlockChange::New, block, pictures, changes);
                    if sent.is_waiting() {
                        self.named.push(sent);
                    }
                }
            }
            Some("assistant") => {
                self.give_up(changes);
                self.answer(&id, when, message, content, changes);
            }
            Some("toolResult") => self.result(at, message, content, changes),
            // A command the person ran with `!`.
            Some("bashExecution") => {
                let command = text(message, "command").unwrap_or_default();
                let code = message.get("exitCode").and_then(Value::as_i64);
                let failed = code.is_some_and(|code| code != 0)
                    || message.get("cancelled").and_then(Value::as_bool) == Some(true);
                let output = text(message, "output").unwrap_or_default();
                changes.push(BlockChange::New(report(
                    id, when, "bash", command, failed, output,
                )));
            }
            _ => {}
        }
    }

    fn answer(
        &mut self,
        id: &str,
        when: u64,
        message: &Value,
        content: &Value,
        changes: &mut Vec<BlockChange>,
    ) {
        for (n, part) in content.as_array().into_iter().flatten().enumerate() {
            let id = format!("{id}.{n}");
            let said = |key: &str| {
                let text = text(part, key).map(str::trim).unwrap_or_default();
                (!text.is_empty()).then(|| text.to_owned())
            };
            let new = match text(part, "type") {
                Some("text") => {
                    said("text").map(|text| block(id, when, BlockBody::Assistant { text }))
                }
                Some("thinking") => {
                    said("thinking").map(|text| block(id, when, BlockBody::Thinking { text }))
                }
                Some("toolCall") => {
                    let name = text(part, "name").unwrap_or("tool").to_owned();
                    let arguments = part.get("arguments").cloned().unwrap_or(Value::Null);
                    let subject = tool_subject(&arguments, &SUBJECT_KEYS);
                    let block = tool_call(id, when, &name, &subject);
                    self.running.push(Call {
                        id: text(part, "id").unwrap_or_default().to_owned(),
                        name,
                        arguments,
                        block: block.clone(),
                    });
                    Some(block)
                }
                _ => None,
            };
            changes.extend(new.map(BlockChange::New));
        }
        if let (Some(provider), Some(model)) = (text(message, "provider"), text(message, "model")) {
            self.using.model = Some(format!("{provider}/{model}"));
        }
        let stopped = text(message, "stopReason");
        if matches!(stopped, Some("error" | "aborted")) {
            // Its calls are never run.
            self.give_up(changes);
        } else if let Some(tokens) = message.get("usage").and_then(tokens_of) {
            self.using.context = Some(ContextUse {
                tokens,
                window: None,
            });
        }
        if stopped == Some("error")
            && let Some(why) = text(message, "errorMessage")
        {
            changes.push(BlockChange::New(report(
                format!("{id}.error"),
                when,
                "Error",
                why,
                true,
                why,
            )));
        }
    }

    fn result(
        &mut self,
        at: LineAt,
        message: &Value,
        content: &Value,
        changes: &mut Vec<BlockChange>,
    ) {
        let Some(call) = text(message, "toolCallId")
            .and_then(|id| self.running.iter().position(|call| call.id == id))
            .map(|call| self.running.remove(call))
        else {
            return;
        };
        let failed = message.get("isError").and_then(Value::as_bool) == Some(true);
        let edits = edited(&call.name, &call.arguments, message.get("details"));
        let output = entries::content_text(content);
        let block = with_edits(
            tool_result(call.block, failed, &output),
            edits.into_iter().collect(),
        );
        let pictures = pictures::recorded_in(content, "/message/content", "/data", at);
        if let ("read", Some(path), [copy]) = (
            call.name.as_str(),
            text(&call.arguments, "path"),
            pictures.as_slice(),
        ) {
            self.copied(Path::new(path), copy, changes);
        }
        tell(BlockChange::Changed, block, pictures, changes);
    }

    /// The record has `copy` of the file at `path`: the messages that name it
    /// show that.
    fn copied(&mut self, path: &Path, copy: &Picture, changes: &mut Vec<BlockChange>) {
        for sent in &mut self.named {
            let mut names_it = false;
            for picture in &mut sent.pictures {
                if matches!(&picture.at, PictureAt::File(file) if file == path) {
                    *picture = copy.clone();
                    names_it = true;
                }
            }
            if names_it {
                let (block, pictures) = (sent.block.clone(), sent.pictures.clone());
                tell(BlockChange::Changed, block, pictures, changes);
            }
        }
        self.named.retain(Named::is_waiting);
    }
}

impl RecordReader for Reader {
    fn line(&mut self, at: LineAt, line: &[u8], changes: &mut Vec<BlockChange>) {
        if self.branched || self.branch.leaves_out(at.number) {
            return;
        }
        let Some(entry) = parse_line(line) else {
            return;
        };
        let kind = text(&entry, "type");
        if kind == Some(HEADER) {
            return;
        }
        match self.branch.place(at.number, &entry) {
            Place::On => {}
            Place::Off => return,
            Place::Elsewhere => {
                self.branched = true;
                return;
            }
        }
        let Some(when) = entries::recorded_at(&entry) else {
            return;
        };
        let id = entries::name_of(&self.conversation, at.number, &entry);
        let mut told = |name: &str, said: &str| {
            changes.push(BlockChange::New(report(
                id.clone(),
                when,
                name,
                said,
                false,
                said,
            )));
        };
        match kind {
            Some("message") => {
                if let Some(message) = entry.get("message") {
                    self.message(id, when, at, message, changes);
                }
            }
            Some("model_change") => {
                if let (Some(provider), Some(model)) =
                    (text(&entry, "provider"), text(&entry, "modelId"))
                {
                    self.using.model = Some(format!("{provider}/{model}"));
                }
            }
            Some("compaction") => {
                // How much is left the next answer says.
                self.using.context = None;
                told("Compacted", text(&entry, "summary").unwrap_or_default());
            }
            Some("branch_summary") => {
                told(
                    "Summary of the other branch",
                    text(&entry, "summary").unwrap_or_default(),
                );
            }
            // An extension's own message, shown to the person or not.
            Some("custom_message")
                if entry.get("display").and_then(Value::as_bool) == Some(true) =>
            {
                let said = entries::content_text(entry.get("content").unwrap_or(&Value::Null));
                told(text(&entry, "customType").unwrap_or("Extension"), &said);
            }
            _ => {}
        }
    }

    fn bytes(&self) -> usize {
        let running = self.running.iter().map(|call| {
            size_of::<Call>()
                + call.id.len()
                + call.name.len()
                + value_bytes(&call.arguments)
                + weight(&call.block)
        });
        let named = self.named.iter().map(|named| {
            weight(&named.block) + named.pictures.iter().map(Picture::bytes).sum::<usize>()
        });
        running.chain(named).sum::<usize>() + self.branch.bytes()
    }

    fn fork(&self) -> Box<dyn RecordReader> {
        Box::new(self.clone())
    }

    fn branched(&self) -> bool {
        self.branched
    }

    fn using(&self) -> ModelUse {
        self.using.clone()
    }
}

/// How much of the context an answer with `usage` took, as Pi counts it.
fn tokens_of(usage: &Value) -> Option<u64> {
    let count = |key: &str| usage.get(key).and_then(Value::as_u64);
    count("totalTokens")
        .filter(|total| *total > 0)
        .or_else(|| {
            let parts = ["input", "output", "cacheRead", "cacheWrite"];
            Some(parts.into_iter().filter_map(count).sum())
        })
        .filter(|total| *total > 0)
}

/// What a call of the tool `name` that went well changed in a file. `None`
/// for a tool that changes none.
pub(super) fn edited(name: &str, arguments: &Value, details: Option<&Value>) -> Option<FileEdit> {
    let path = text(arguments, "path")?;
    match name {
        "edit" => {
            let patch = details.and_then(|details| text(details, "patch"));
            patch
                .and_then(|patch| edits::of_unified(path, None, patch))
                .or_else(|| {
                    let replaced: Vec<(&str, &str)> = arguments
                        .get("edits")?
                        .as_array()?
                        .iter()
                        .filter_map(|edit| Some((text(edit, "oldText")?, text(edit, "newText")?)))
                        .collect();
                    Some(edits::of_texts(path, &replaced))
                })
        }
        // Whether the file was there before, Pi does not say.
        "write" => Some(edits::of_content(
            path,
            EditChange::Changed,
            text(arguments, "content")?,
        )),
        _ => None,
    }
}

/// `using` with the context as Pi itself counts it now in the session
/// `launched`, while it runs.
pub(super) fn counted(using: ModelUse, launched: &LaunchedWith) -> ModelUse {
    let Some(note) = launched.folder.as_deref().and_then(note::read) else {
        return using;
    };
    ModelUse {
        context: note.context_tokens.map(|tokens| ContextUse {
            tokens,
            window: note.context_window,
        }),
        ..using
    }
}

#[cfg(test)]
mod tests;
