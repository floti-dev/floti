//! Floti's own event format: an event in Floti's terms, for an agent whose
//! hook calls are written for Floti (an extension of Floti's own) and for the
//! tests that stand in for an agent.
//!
//! One JSON object on the input:
//!
//! ```json
//! { "event": "tool", "conversation": "c-1", "pid": 4068,
//!   "tool": { "kind": "command", "line": "git status", "shell": "posix", "cwd": "/work/app" } }
//! ```
//!
//! `event` is `start`, `prompt`, `tool`, `after-tool`, `blocked` (with
//! `blocked`: `permission`, `question` or `auth`), `turn-end`, `error` (with
//! an optional `message`) or `other`. `conversation` and `pid` are optional.
//! `tool`, which `tool` needs, is one of `{"kind": "read", "path"}`,
//! `{"kind": "write", "path"}`, `{"kind": "command", "line", "shell"
//! (`posix`, `powershell` or `cmd`), "cwd"?}`, `{"kind": "fetch", "url"}`,
//! `{"kind": "search"}`, `{"kind": "tool", "server"?, "name"}` and
//! `{"kind": "bookkeeping"}`.
//!
//! The answer is one line, `{"answer":"allow"}`, `"ask"` or `"deny"`, and
//! nothing for no answer; a deny also says why, in one sentence, as
//! `{"answer":"deny","reason":"Floti refused it: ..."}`. The exit code is 0
//! either way. Exit 2 is a deny, whatever was printed: the hook could not
//! spell its answer or could not write it.

use serde::Deserialize;

use super::{Answer, Event, EventFormat, NotUnderstood, Point, Reply, ToolCall};
use crate::agent::rules::{Action, Shell, WebAction};
use crate::session::BlockedKind;

/// Floti's own format, named `floti`.
#[derive(Debug, Clone, Copy)]
pub struct FlotiFormat;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    event: EventName,
    #[serde(default)]
    conversation: Option<String>,
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default)]
    blocked: Option<BlockedName>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    tool: Option<Tool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum EventName {
    Start,
    Prompt,
    Tool,
    AfterTool,
    Blocked,
    TurnEnd,
    Error,
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum BlockedName {
    Permission,
    Question,
    Auth,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[allow(clippy::enum_variant_names)]
enum Tool {
    Read {
        path: String,
    },
    Write {
        path: String,
    },
    Command {
        line: String,
        shell: ShellName,
        #[serde(default)]
        cwd: Option<String>,
    },
    Fetch {
        url: String,
    },
    Search,
    Tool {
        #[serde(default)]
        server: Option<String>,
        name: String,
    },
    Bookkeeping,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum ShellName {
    Posix,
    Powershell,
    Cmd,
}

impl Tool {
    fn call(self) -> ToolCall {
        ToolCall::Action(match self {
            Self::Read { path } => Action::Read { path },
            Self::Write { path } => Action::Write { path },
            Self::Command { line, shell, cwd } => Action::Command {
                line,
                shell: match shell {
                    ShellName::Posix => Shell::Posix,
                    ShellName::Powershell => Shell::PowerShell,
                    ShellName::Cmd => Shell::Cmd,
                },
                cwd,
            },
            Self::Fetch { url } => Action::Web(WebAction::Fetch { url }),
            Self::Search => Action::Web(WebAction::Search),
            Self::Tool { server, name } => Action::Tool { server, name },
            Self::Bookkeeping => return ToolCall::Bookkeeping,
        })
    }
}

impl EventFormat for FlotiFormat {
    fn name(&self) -> &'static str {
        "floti"
    }

    fn read(
        &self,
        input: &[u8],
        _env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood> {
        let input: Input = serde_json::from_slice(input)
            .map_err(|err| NotUnderstood::new(format!("the event does not read: {err}")))?;
        let point = match input.event {
            EventName::Start => Point::Start,
            EventName::Prompt => Point::Prompt,
            EventName::Tool => Point::BeforeTool(
                input
                    .tool
                    .ok_or_else(|| NotUnderstood::new("a tool event names no tool"))?
                    .call(),
            ),
            EventName::AfterTool => Point::AfterTool,
            EventName::Blocked => Point::Blocked(
                match input
                    .blocked
                    .ok_or_else(|| NotUnderstood::new("a blocked event says not on what"))?
                {
                    BlockedName::Permission => BlockedKind::Permission,
                    BlockedName::Question => BlockedKind::Question,
                    BlockedName::Auth => BlockedKind::Auth,
                },
            ),
            EventName::TurnEnd => Point::TurnEnd,
            EventName::Error => Point::Failed(input.message.filter(|text| !text.is_empty())),
            EventName::Other => Point::Other,
        };
        Ok(Event {
            conversation_id: input.conversation.filter(|id| !id.is_empty()),
            agent_pid: input.pid,
            point,
        })
    }

    fn refusal_code(&self) -> Option<u8> {
        Some(2)
    }

    fn reply(&self, answer: Answer, _point: Option<&Point>) -> Reply {
        let output = match answer {
            Answer::Allow => serde_json::json!({ "answer": "allow" }),
            Answer::Ask | Answer::AskByRule => serde_json::json!({ "answer": "ask" }),
            Answer::Deny(why) => serde_json::json!({ "answer": "deny", "reason": why }),
            Answer::None => return Reply::silent(),
        };
        Reply {
            stdout: format!("{output}\n").into_bytes(),
            code: 0,
        }
    }
}
