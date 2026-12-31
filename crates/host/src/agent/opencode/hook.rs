//! OpenCode's events and answers, as `floti hook opencode` reads and writes
//! them. Both ends are Floti's: the events are sent by its own plugin
//! ([`super::plugin`]).
//!
//! An event is one JSON object: `event`, the `pid` of OpenCode's process, the
//! `cwd` paths are relative to, and `sessionId`, the session on screen.
//!
//! | event | the session |
//! |---|---|
//! | `session` (`running`) | working where a turn runs, else idle |
//! | `failed` (`message`) | failed |
//! | `evaluate` (`action`, `resources`, `metadata`, `call`, `shell`) | working, and the action is decided |
//! | `asked` (the same, `id`, `asker`, `apart`) | blocked on a permission |
//! | `answered` (`id`, `running`) | working where a turn runs, else idle |
//!
//! `asked` comes as OpenCode's dialog opens, with its `id` for the request, the
//! session `asker` that asks and whether that is `apart`: a subagent's, or
//! another than the one on screen, whose dialog the keys do not answer. It keeps
//! what is asked for a client to be shown, and `answered` takes it away.
//!
//! Only `evaluate` is answered: `{"answer":"allow"}`, `"ask"`, `"deny"` with
//! its `reason`, or `"none"`, with exit 0. Exit 2 is a refusal, whatever was
//! printed. The plugin takes anything else for a refusal too. An ask that only
//! the mode makes has `"by":"mode"`: what the user allowed for good in OpenCode
//! answers that one, and never a rule's.
//!
//! OpenCode's judge sees less than Floti's rules do, so what a mode would
//! leave to one is asked. What the hook cannot decide, as it cannot read the
//! rules or the event, is refused in every mode.
//!
//! `action` and `resources` are what OpenCode asks its permissions for, and
//! `call` is the tool call behind it: its `tool`, its `input` and, for a tool
//! of a server, the `server` and the tool's own `name` there. A server's tool
//! that a script runs comes with a call of its own, not the script's. In
//! Floti's kinds:
//!
//! - `shell` is a command: the whole line of the call, as the resources are
//!   its parts with what it redirects left out. Without the call it is not
//!   understood.
//! - `read`, and `edit` for every tool that writes, name their files. `glob`
//!   and `grep` read the folder they look in.
//! - `webfetch` and `websearch` are the web.
//! - Its to-do list, its questions, a script (`execute`), a subagent and a
//!   skill are bookkeeping: what a script and a subagent do comes here in turn.
//! - Any other action is the tool of that name.

use std::path::Path;

use floti_protocol::channels::sessions::{EditChange, FileEdit, PromptAction};
use serde::Deserialize;
use serde_json::Value;

use crate::agent::edits;
use crate::agent::hook::request::{PromptPoint, PromptRequest, ReplyTo, call_of};
use crate::agent::hook::{Answer, Event, EventFormat, NotUnderstood, Point, Reply, ToolCall};
use crate::agent::rules::{Action, Shell, WebAction};
use crate::session::BlockedKind;

/// OpenCode's format, named `opencode`.
#[derive(Debug, Clone, Copy)]
pub struct OpenCodeFormat;

/// The actions that act on nothing outside the session themselves.
const BOOKKEEPING: &[&str] = &["todowrite", "question", "execute", "subagent", "skill"];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    event: String,
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    running: bool,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    action: String,
    #[serde(default)]
    resources: Vec<String>,
    #[serde(default)]
    metadata: Value,
    #[serde(default)]
    call: Option<Call>,
    /// The program that runs a command.
    #[serde(default)]
    shell: Option<String>,
    /// A request's own id.
    #[serde(default)]
    id: String,
    /// The session a request is of.
    #[serde(default)]
    asker: String,
    /// Whether the plugin answers it, and no key.
    #[serde(default)]
    apart: bool,
}

#[derive(Deserialize)]
struct Call {
    tool: String,
    #[serde(default)]
    input: Value,
    #[serde(default)]
    server: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

impl EventFormat for OpenCodeFormat {
    fn name(&self) -> &'static str {
        "opencode"
    }

    fn read(
        &self,
        input: &[u8],
        _env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood> {
        let input: Input = serde_json::from_slice(input)
            .map_err(|err| NotUnderstood::new(format!("the event does not read: {err}")))?;
        let point = match input.event.as_str() {
            "session" if input.running => Point::AfterTool,
            "session" => Point::TurnEnd,
            "failed" => Point::Failed(input.message.clone()),
            "evaluate" => Point::BeforeTool(input.wanted()?),
            "asked" => Point::Blocked(BlockedKind::Permission),
            "answered" if input.running => Point::AfterTool,
            "answered" => Point::TurnEnd,
            _ => Point::Other,
        };
        Ok(Event {
            conversation_id: input.session_id.filter(|id| !id.is_empty()),
            agent_pid: input.pid,
            point,
        })
    }

    fn prompt(&self, input: &[u8]) -> Option<PromptPoint> {
        let input: Input = serde_json::from_slice(input).ok()?;
        let call = call_of("permission", &Value::from(input.id.as_str()), None);
        match input.event.as_str() {
            "asked" => Some(PromptPoint::Asked {
                call,
                request: input.request(),
            }),
            "answered" => Some(PromptPoint::Finished { call }),
            _ => None,
        }
    }

    fn refusal_code(&self) -> Option<u8> {
        Some(2)
    }

    fn refuses_when_undecided(&self) -> bool {
        true
    }

    fn reply(&self, answer: Answer, point: Option<&Point>) -> Reply {
        let output = match (answer, point) {
            (_, Some(point)) if !matches!(point, Point::BeforeTool(_)) => return Reply::silent(),
            (Answer::Allow, _) => serde_json::json!({ "answer": "allow" }),
            (Answer::None, Some(Point::BeforeTool(ToolCall::Bookkeeping))) => {
                serde_json::json!({ "answer": "none" })
            }
            // Left to the agent's own judge, which Floti does not go by here.
            (Answer::Ask | Answer::None, _) => {
                serde_json::json!({ "answer": "ask", "by": "mode" })
            }
            (Answer::AskByRule, _) => serde_json::json!({ "answer": "ask" }),
            (Answer::Deny(why), _) => serde_json::json!({ "answer": "deny", "reason": why }),
        };
        Reply {
            stdout: format!("{output}\n").into_bytes(),
            code: 0,
        }
    }
}

impl Input {
    /// What OpenCode asks for, in Floti's kinds.
    fn wanted(&self) -> Result<ToolCall, NotUnderstood> {
        let called = |tool: &str| self.call.as_ref().filter(|call| call.tool == tool);
        let each = |action: &dyn Fn(&str) -> Action| {
            if self.resources.is_empty() {
                return Err(NotUnderstood::new(format!("{} names nothing", self.action)));
            }
            Ok(ToolCall::Actions(
                self.resources.iter().map(|text| action(text)).collect(),
            ))
        };
        match self.action.as_str() {
            "" => Err(NotUnderstood::new("an evaluate event names no action")),
            "shell" => {
                let call = called("shell").ok_or_else(|| {
                    NotUnderstood::new("a shell command came without the call it is of")
                })?;
                let field = |name: &str| call.input.get(name).and_then(Value::as_str);
                Ok(ToolCall::Action(Action::Command {
                    line: field("command")
                        .ok_or_else(|| NotUnderstood::new("a shell call has no command"))?
                        .to_owned(),
                    shell: shell(self.shell.as_deref()),
                    cwd: match field("workdir") {
                        Some(folder) => Some(self.placed(folder)),
                        None => self.cwd.clone(),
                    },
                }))
            }
            // What is no file, such as a skill's page or an artifact, is named
            // by an address.
            "read" => each(&|text| {
                if text.contains("://") {
                    Action::Tool {
                        server: None,
                        name: "read".to_owned(),
                    }
                } else {
                    Action::Read {
                        path: self.placed(text),
                    }
                }
            }),
            "edit" => each(&|text| Action::Write {
                path: self.placed(text),
            }),
            "glob" | "grep" => {
                let folder = ["path", "root"]
                    .into_iter()
                    .find_map(|name| self.metadata.get(name)?.as_str())
                    .unwrap_or(".");
                Ok(ToolCall::Action(Action::Read {
                    path: self.placed(folder),
                }))
            }
            "webfetch" => each(&|text| {
                Action::Web(WebAction::Fetch {
                    url: text.to_owned(),
                })
            }),
            "websearch" => Ok(ToolCall::Action(Action::Web(WebAction::Search))),
            action if BOOKKEEPING.contains(&action) => Ok(ToolCall::Bookkeeping),
            action => Ok(ToolCall::Action(self.tool(called(action), action))),
        }
    }

    /// What a person is asked for. A yes there is to all of `resources`.
    fn request(&self) -> PromptRequest {
        let action = self.action.as_str();
        let tool = self.call.as_ref().map_or(action, |call| call.tool.as_str());
        let field = |name: &str| self.call.as_ref()?.input.get(name)?.as_str();
        let named = self.resources.join("\n");
        let request = match action {
            "shell" => PromptRequest::new(PromptAction::Run, tool, field("command"))
                .described(field("description")),
            "edit" => {
                PromptRequest::new(PromptAction::Edit, tool, Some(&named)).editing(self.edits())
            }
            // A tool names nothing, and what it is given says what it does.
            _ if self.resources.iter().all(|text| text == "*") => {
                let given = self.metadata.get("input");
                let given = given.or(self.call.as_ref().map(|call| &call.input));
                let given = given.map(Value::to_string);
                PromptRequest::new(PromptAction::Other, action, given.as_deref())
            }
            _ => PromptRequest::new(PromptAction::Other, action, Some(&named)),
        };
        request.replied_to(self.apart.then(|| ReplyTo {
            session: self.asker.clone(),
            request: self.id.clone(),
        }))
    }

    /// The changes a tool that writes would make: OpenCode's patch of each
    /// file, or what the call itself says. `None` where neither tells them all.
    fn edits(&self) -> Option<Vec<FileEdit>> {
        let patched = |file: &Value| {
            let text = |name: &str| file.get(name).and_then(Value::as_str);
            edits::of_unified(text("file")?, None, text("patch")?)
        };
        let files = self.metadata.get("files").and_then(Value::as_array);
        if let Some(changed) = files
            .filter(|files| !files.is_empty())
            .and_then(|files| files.iter().map(patched).collect())
        {
            return Some(changed);
        }
        let call = self.call.as_ref()?;
        let text = |name: &str| call.input.get(name).and_then(Value::as_str);
        let path = text("path")?;
        let edit = match call.tool.as_str() {
            // Whether the file is there already is not told here.
            "write" => edits::of_content(path, EditChange::Changed, text("content")?),
            "edit" => edits::of_texts(path, &[(text("oldString")?, text("newString")?)]),
            _ => return None,
        };
        Some(vec![edit])
    }

    /// The tool `action` names, a server's where its call says so.
    fn tool(&self, call: Option<&Call>, action: &str) -> Action {
        let served = call.and_then(|call| Some((call.server.clone()?, call.name.clone()?)));
        match served {
            Some((server, name)) => Action::Tool {
                server: Some(server),
                name,
            },
            None => Action::Tool {
                server: None,
                name: action.to_owned(),
            },
        }
    }

    /// `path` from the folder the session works in.
    fn placed(&self, path: &str) -> String {
        let home = path == "~" || path.starts_with("~/") || path.starts_with("~\\");
        match &self.cwd {
            Some(cwd) if !home && Path::new(path).is_relative() => {
                Path::new(cwd).join(path).to_string_lossy().into_owned()
            }
            _ => path.to_owned(),
        }
    }
}

/// How `program` reads a command line.
fn shell(program: Option<&str>) -> Shell {
    let name = program
        .and_then(|program| program.rsplit(['/', '\\']).next())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match name.strip_suffix(".exe").unwrap_or(&name) {
        "pwsh" | "powershell" => Shell::PowerShell,
        "cmd" => Shell::Cmd,
        _ => Shell::Posix,
    }
}

#[cfg(test)]
mod tests;
