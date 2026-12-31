//! Antigravity's hook events and answers, as `floti hook antigravity` reads
//! and writes them. Measured against agy 1.6.0.
//!
//! Every event is one JSON object carrying `hookEventName`, `conversationId`,
//! `rootConversationId` (the conversation the session's own turns are in; a
//! subagent's events name their own `conversationId` under it), `cwd` and
//! `workspacePaths`. A launch registers the hook for four events
//! ([`super::HOOK_EVENTS`]); the rest are read for completeness:
//!
//! | event | the session |
//! |---|---|
//! | `SessionStart` | idle: its first prompt, which names its conversation |
//! | `PreInvocation` | working: a turn began |
//! | `PreToolUse` | working, and the tool is decided |
//! | `PostToolUse` | working |
//! | `PostInvocation` | nothing |
//! | `Stop` | idle |
//!
//! agy has no event for waiting on a person: blocked comes from its own OSC
//! 7501 reports.
//!
//! An answer is `{"decision": ..., "reason": ...}` on standard output with
//! exit 0. Allow is `auto_approve`, the one decision that lets through what
//! agy would otherwise hold; Ask is `force_ask`, a one-time prompt; Deny is
//! `deny`; no answer prints nothing, and agy's mode decides. `allow` and `{}`
//! are never written: agy reads both as no answer. A hook that exits non-zero
//! (even with a deny printed), prints something agy cannot read or times out
//! is no answer either, so an event the hook cannot read is answered with
//! the fail-closed decision, printed with exit 0, never with exit 2. An
//! answer that cannot be written is therefore no answer to agy, which then
//! holds the deny rules its settings file has ([`super::launch`]) and decides
//! the rest in its own mode; the hook exits 1, a failed hook.
//!
//! Its tools in Floti's kinds: `run_command` is a command (`CommandLine`),
//! run in the user's kind of shell (PowerShell on Windows, POSIX elsewhere);
//! the file tools read or write the path their arguments name;
//! `call_mcp_tool` is a tool of a server (`ServerName`, `ToolName`), by the
//! name the launch gave it, which is Floti's family name; `search_web` is a
//! search and the URL readers a fetch; its planning, question and subagent
//! tools are bookkeeping; any other is one of agy's own tools by that name.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;

use crate::agent::hook::{Answer, Event, EventFormat, NotUnderstood, Point, Reply, ToolCall};
use crate::agent::rules::{Action, Shell, WebAction};
use crate::platform::command_shell::{CommandShell, Native as NativeShell, ShellFamily};
use crate::platform::process_table::{Native as NativeTable, ProcessRow, ProcessTable};

/// Antigravity's format, named `antigravity`.
#[derive(Debug, Clone, Copy)]
pub struct AntigravityFormat;

/// How long the hook looks for agy's own process at `SessionStart` before
/// it reports none: well inside the hook's timeout, so a slow process table
/// never turns its answer into no answer.
pub const FIND_AGENT_WITHIN: Duration = Duration::from_secs(2);

/// The reason agy shows with an allow or an ask; a refusal shows its why.
const ALLOWED: &str = "Floti: this session's rules allow it.";
const ASKED: &str = "Floti: this session's rules ask a person first.";

/// agy's own tools that act on nothing outside the session: its plan and
/// task list, a question to the person, and its subagents and messages,
/// whose own tool calls come to the hook one by one.
const BOOKKEEPING: &[&str] = &[
    "manage_task",
    "update_steps",
    "ask_question",
    "define_subagent",
    "invoke_subagent",
    "manage_subagents",
    "send_message",
    "schedule",
    "run_workflow",
    "swarm",
];

/// agy's tools that read a file or folder.
const READS: &[&str] = &[
    "read_file",
    "view_file",
    "view_file_outline",
    "list_dir",
    "list_directory",
    "grep_search",
    "find_by_name",
    "codebase_search",
];

/// agy's tools that write a file.
const WRITES: &[&str] = &[
    "write_file",
    "write_to_file",
    "edit_file",
    "replace_file_content",
    "multi_replace_file_content",
];

/// agy's tools that fetch a page.
const FETCHES: &[&str] = &["read_url", "read_url_content", "download_url"];

/// The argument names a file tool gives its path under.
const PATH_FIELDS: &[&str] = &[
    "Path",
    "AbsolutePath",
    "TargetFile",
    "File",
    "DirectoryPath",
    "SearchPath",
    "SearchDirectory",
];

impl EventFormat for AntigravityFormat {
    fn name(&self) -> &'static str {
        "antigravity"
    }

    fn read(
        &self,
        input: &[u8],
        _env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood> {
        let event: Value = serde_json::from_slice(input)
            .map_err(|err| NotUnderstood::new(format!("the event does not read: {err}")))?;
        let text = |name: &str| {
            event
                .get(name)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
        };
        let name = text("hookEventName")
            .ok_or_else(|| NotUnderstood::new("the event has no hookEventName"))?;
        let point = match name {
            "SessionStart" => Point::Start,
            "PreInvocation" => Point::Prompt,
            "PreToolUse" => Point::BeforeTool(tool_call(
                event
                    .get("toolCall")
                    .ok_or_else(|| NotUnderstood::new("a PreToolUse event has no toolCall"))?,
                text("cwd"),
            )?),
            "PostToolUse" => Point::AfterTool,
            "Stop" => Point::TurnEnd,
            _ => Point::Other,
        };
        let agent_pid = matches!(point, Point::Start)
            .then(|| agent_pid_within(FIND_AGENT_WITHIN))
            .flatten();
        Ok(Event {
            conversation_id: text("rootConversationId")
                .or_else(|| text("conversationId"))
                .map(str::to_owned),
            agent_pid,
            point,
        })
    }

    /// agy goes on past a hook that exits non-zero, whatever the code.
    fn refusal_code(&self) -> Option<u8> {
        None
    }

    fn reply(&self, answer: Answer, point: Option<&Point>) -> Reply {
        let decided = matches!(point, None | Some(Point::BeforeTool(_)));
        let (decision, reason) = match &answer {
            _ if !decided => return Reply::silent(),
            Answer::Allow => ("auto_approve", ALLOWED),
            Answer::Ask | Answer::AskByRule => ("force_ask", ASKED),
            Answer::Deny(why) => ("deny", why.as_str()),
            Answer::None => return Reply::silent(),
        };
        let output = serde_json::json!({ "decision": decision, "reason": reason });
        Reply {
            stdout: format!("{output}\n").into_bytes(),
            code: 0,
        }
    }
}

/// The shell agy runs `run_command` in: the user's kind.
fn command_shell() -> Shell {
    match NativeShell.family() {
        ShellFamily::PowerShell => Shell::PowerShell,
        ShellFamily::Posix => Shell::Posix,
    }
}

/// agy's `toolCall` (`name` and `args`), run in `cwd`, as Floti's actions.
fn tool_call(call: &Value, cwd: Option<&str>) -> Result<ToolCall, NotUnderstood> {
    let name = call
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| NotUnderstood::new("the toolCall has no name"))?;
    let args = call.get("args").unwrap_or(&Value::Null);
    let field = |field: &str| args.get(field).and_then(Value::as_str);
    let path = || -> Result<String, NotUnderstood> {
        PATH_FIELDS
            .iter()
            .find_map(|key| field(key))
            .map(|path| placed(path, cwd))
            .ok_or_else(|| NotUnderstood::new(format!("{name}'s arguments name no path")))
    };
    if BOOKKEEPING.contains(&name) {
        return Ok(ToolCall::Bookkeeping);
    }
    let action = match name {
        "run_command" => Action::Command {
            line: field("CommandLine")
                .ok_or_else(|| NotUnderstood::new("run_command's arguments have no CommandLine"))?
                .to_owned(),
            shell: command_shell(),
            cwd: cwd.map(str::to_owned),
        },
        "call_mcp_tool" => {
            let server = field("ServerName").filter(|server| !server.is_empty());
            let tool = field("ToolName").filter(|tool| !tool.is_empty());
            let (Some(server), Some(tool)) = (server, tool) else {
                return Err(NotUnderstood::new(
                    "call_mcp_tool's arguments name no server and tool",
                ));
            };
            Action::Tool {
                server: Some(server.to_owned()),
                name: tool.to_owned(),
            }
        }
        "search_web" => Action::Web(WebAction::Search),
        name if READS.contains(&name) => Action::Read { path: path()? },
        name if WRITES.contains(&name) => Action::Write { path: path()? },
        name if FETCHES.contains(&name) => Action::Web(WebAction::Fetch {
            url: ["Url", "URL", "url"]
                .into_iter()
                .find_map(field)
                .ok_or_else(|| NotUnderstood::new(format!("{name}'s arguments name no URL")))?
                .to_owned(),
        }),
        name => Action::Tool {
            server: None,
            name: name.to_owned(),
        },
    };
    Ok(ToolCall::Action(action))
}

/// `path` as the agent meant it: a relative one is under `cwd`.
fn placed(path: &str, cwd: Option<&str>) -> String {
    match cwd {
        Some(cwd) if Path::new(path).is_relative() && !path.starts_with('~') => {
            Path::new(cwd).join(path).to_string_lossy().into_owned()
        }
        _ => path.to_owned(),
    }
}

/// agy's own process, found from the process table within `within`, or
/// `None` when it could not be read in time.
fn agent_pid_within(within: Duration) -> Option<u32> {
    let (sent, received) = mpsc::channel();
    std::thread::spawn(move || {
        let found = NativeTable
            .processes()
            .ok()
            .and_then(|rows| agent_pid(&rows, std::process::id()));
        let _ = sent.send(found);
    });
    received.recv_timeout(within).ok().flatten()
}

/// The shells agy runs a hook command through: `cmd.exe` on Windows, `sh`
/// elsewhere, which may run the hook in its own place or as its child.
const HOOK_SHELLS: &[&str] = &["cmd.exe", "cmd", "sh", "bash", "dash", "zsh"];

/// The process that ran the hook `own` through its shell: the hook's
/// parent, or that shell's parent where the parent is one of
/// [`HOOK_SHELLS`]. `None` where the table does not say.
pub fn agent_pid(rows: &[ProcessRow], own: u32) -> Option<u32> {
    let parent_of = |pid: u32| {
        rows.iter()
            .find(|row| row.pid == pid)
            .map(|row| row.parent_pid)
            .filter(|parent| *parent != 0)
    };
    let parent = parent_of(own)?;
    let is_shell = rows
        .iter()
        .find(|row| row.pid == parent)
        .is_some_and(|row| {
            HOOK_SHELLS
                .iter()
                .any(|shell| row.name.eq_ignore_ascii_case(shell))
        });
    if is_shell {
        parent_of(parent)
    } else {
        Some(parent)
    }
}

#[cfg(test)]
mod tests;
