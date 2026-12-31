//! Claude Code's hook events and answers, as `floti hook claude-code` reads
//! and writes them. Measured against Claude Code 2.1.337.
//!
//! Every event is one JSON object carrying `hook_event_name`, `session_id`
//! (the conversation) and `cwd`. What each says about the session:
//!
//! | event | the session |
//! |---|---|
//! | `SessionStart` | idle: started, or a new conversation after `/clear` |
//! | `UserPromptSubmit` | working |
//! | `PreToolUse` | working, and the tool is decided |
//! | `PostToolUse`, `PostToolUseFailure` | working: also how a prompt that was answered ends |
//! | `PermissionRequest`, `Notification` of type `permission_prompt` | blocked on a permission prompt |
//! | `Notification` of type `elicitation_dialog` | blocked on a question |
//! | `Stop` | idle |
//! | `StopFailure` | error |
//! | anything else | nothing |
//!
//! A turn ended by Esc at a prompt fires no `Stop`, so the hook cannot see
//! that end; Claude Code's status stays on its own session records.
//!
//! `PreToolUse` is answered with `hookSpecificOutput.permissionDecision`
//! `allow`, `ask` or `deny`. No answer is no output and exit 0, never Claude
//! Code's own `defer`, which ends a `-p` run. Exit 2 refuses the tool, with
//! what is on standard error as its reason: for an answer that could not be
//! written. The agent's process comes from
//! `CLAUDE_PID`, which Claude Code sets on what it starts.
//!
//! Every event also carries `permission_mode`, the mode Claude Code runs in
//! (`default` for Manual), by which the hook fails closed when the launch's
//! rules cannot be read. From 2.1.345 on, most also carry `model` and
//! `context_window.context_window_size`, that model's window, but not the size
//! it compacts at ([`super::window`]).

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::{EditChange, FileEdit, PromptAction};
use serde_json::Value;

use super::window::told_by;
use crate::agent::edits;
use crate::agent::hook::request::{PromptPoint, PromptRequest, call_of};
use crate::agent::hook::{Answer, Event, EventFormat, NotUnderstood, Point, Reply, ToolCall};
use crate::agent::launch_folder::ContextTold;
use crate::agent::live::{one_line, tool_subject};
use crate::agent::rules::{Action, Shell, WebAction};
use crate::session::BlockedKind;

/// Claude Code's format, named `claude-code`.
#[derive(Debug, Clone, Copy)]
pub struct ClaudeCodeFormat;

/// Claude Code's own tools that act on nothing outside the session: its
/// to-do list, its plan, its subagents and background tasks (whose own tool
/// calls come through the hook in turn), its questions to the person, and
/// finding and loading tools and skills.
const BOOKKEEPING: &[&str] = &[
    "TodoWrite",
    "TodoRead",
    "Task",
    "Agent",
    "TaskCreate",
    "TaskUpdate",
    "TaskGet",
    "TaskList",
    "TaskOutput",
    "TaskStop",
    "BashOutput",
    "KillShell",
    "KillBash",
    "ExitPlanMode",
    "EnterPlanMode",
    "AskUserQuestion",
    "Skill",
    "SlashCommand",
    "ToolSearch",
];

impl EventFormat for ClaudeCodeFormat {
    fn name(&self) -> &'static str {
        "claude-code"
    }

    /// Claude Code is launched in the mode Floti's stands for (Manual as
    /// `default`), so its own mode, its user's own rules and its read-only
    /// command allowance decide what Floti's rules do not name, as they did
    /// before the hook.
    fn modes_are_its_own(&self) -> bool {
        true
    }

    fn read(
        &self,
        input: &[u8],
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood> {
        let event: Value = serde_json::from_slice(input)
            .map_err(|err| NotUnderstood::new(format!("the event does not read: {err}")))?;
        let text = |name: &str| event.get(name).and_then(Value::as_str);
        let name = text("hook_event_name")
            .ok_or_else(|| NotUnderstood::new("the event has no hook_event_name"))?;
        let point = match name {
            "SessionStart" => Point::Start,
            "UserPromptSubmit" => Point::Prompt,
            "PreToolUse" => {
                let tool = text("tool_name")
                    .ok_or_else(|| NotUnderstood::new("a PreToolUse event names no tool"))?;
                let input = event.get("tool_input").unwrap_or(&Value::Null);
                Point::BeforeTool(tool_call(tool, input, text("cwd"))?)
            }
            "PostToolUse" | "PostToolUseFailure" => Point::AfterTool,
            "PermissionRequest" => Point::Blocked(BlockedKind::Permission),
            "Notification" => match text("notification_type") {
                Some("permission_prompt") => Point::Blocked(BlockedKind::Permission),
                Some("elicitation_dialog") => Point::Blocked(BlockedKind::Question),
                _ => Point::Other,
            },
            "Stop" => Point::TurnEnd,
            "StopFailure" => Point::Failed(
                ["error", "message"]
                    .into_iter()
                    .find_map(&text)
                    .filter(|message| !message.is_empty())
                    .map(str::to_owned),
            ),
            _ => Point::Other,
        };
        Ok(Event {
            conversation_id: text("session_id")
                .filter(|id| !id.is_empty())
                .map(str::to_owned),
            agent_pid: self.agent_pid(env),
            point,
        })
    }

    fn agent_pid(&self, env: &dyn Fn(&str) -> Option<String>) -> Option<u32> {
        env("CLAUDE_PID").and_then(|pid| pid.trim().parse().ok())
    }

    fn refusal_code(&self) -> Option<u8> {
        Some(2)
    }

    /// Claude Code takes every answer before a tool, and is asked nothing
    /// at a permission request, which it reports as blocked.
    fn reply(&self, answer: Answer, _point: Option<&Point>) -> Reply {
        // The reason Claude Code shows the model, with a refusal its why.
        let (decision, reason) = match &answer {
            Answer::Allow => ("allow", "Floti: this session's rules allow it."),
            Answer::Ask | Answer::AskByRule => {
                ("ask", "Floti: this session's rules ask a person first.")
            }
            Answer::Deny(why) => ("deny", why.as_str()),
            Answer::None => return Reply::silent(),
        };
        let output = serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": decision,
                "permissionDecisionReason": reason,
            }
        });
        Reply {
            stdout: format!("{output}\n").into_bytes(),
            code: 0,
        }
    }

    fn prompt(&self, input: &[u8]) -> Option<PromptPoint> {
        let event: Value = serde_json::from_slice(input).ok()?;
        let text = |name: &str| event.get(name).and_then(Value::as_str);
        let name = text("hook_event_name")?;
        let tool = text("tool_name").unwrap_or_default();
        let input = event.get("tool_input").unwrap_or(&Value::Null);
        // Only a subagent's event has one; `agent_type` alone may be the
        // session's own `--agent`.
        let subagent = text("agent_id");
        let call = call_of(tool, input, subagent);
        match name {
            "PermissionRequest" => Some(PromptPoint::Asked {
                call,
                request: request(tool, input).in_terminal_if(subagent.is_some()),
            }),
            "PostToolUse" | "PostToolUseFailure" => Some(PromptPoint::Finished { call }),
            _ => None,
        }
    }

    fn context(&self, input: &[u8], env: &dyn Fn(&str) -> Option<String>) -> Option<ContextTold> {
        told_by(&serde_json::from_slice(input).ok()?, env)
    }

    fn mode_named(&self, input: &[u8]) -> Option<PermissionMode> {
        let event: Value = serde_json::from_slice(input).ok()?;
        Some(match event.get("permission_mode")?.as_str()? {
            "default" | "manual" => PermissionMode::Manual,
            "acceptEdits" => PermissionMode::AcceptEdits,
            "plan" => PermissionMode::Plan,
            "dontAsk" => PermissionMode::DontAsk,
            "bypassPermissions" => PermissionMode::BypassPermissions,
            "auto" => PermissionMode::Auto,
            _ => return None,
        })
    }
}

/// What Claude Code asks a person for when it asks to use `tool` on `input`.
fn request(tool: &str, input: &Value) -> PromptRequest {
    let text = |field: &str| input.get(field).and_then(Value::as_str);
    let is = |field: &str| input.get(field).and_then(Value::as_bool) == Some(true);
    let asks = |action, subject| PromptRequest::new(action, tool, subject);
    match tool {
        // Nothing a client is shown says a command leaves the sandbox.
        "Bash" | "PowerShell" => asks(PromptAction::Run, text("command"))
            .described(text("description"))
            .in_terminal_if(is("dangerouslyDisableSandbox")),
        "Edit" | "MultiEdit" | "Write" => {
            asks(PromptAction::Edit, text("file_path")).editing(file_edits(tool, input))
        }
        "NotebookEdit" => {
            // What a replaced cell held is not told.
            asks(PromptAction::Edit, text("notebook_path"))
                .editing(file_edits(tool, input))
                .in_terminal_if(text("edit_mode") != Some("insert"))
        }
        "Read" => asks(PromptAction::Other, text("file_path")),
        "WebFetch" => asks(PromptAction::Other, text("url")).described(text("prompt")),
        "WebSearch" => asks(PromptAction::Other, text("query")),
        _ if tool.starts_with("mcp__") => asks(PromptAction::Other, Some(&input.to_string())),
        _ => asks(
            PromptAction::Other,
            Some(&one_line(&tool_subject(input, &["plan", "description"]))),
        ),
    }
}

/// The change `tool` would make to its file, or `None` where `input` does not
/// tell all of it: an edit of every occurrence says nothing of how many there
/// are, and a deleted cell nothing of what it holds.
fn file_edits(tool: &str, input: &Value) -> Option<Vec<FileEdit>> {
    fn text<'a>(of: &'a Value, field: &str) -> Option<&'a str> {
        of.get(field)?.as_str()
    }
    fn replaced(of: &Value) -> Option<(&str, &str)> {
        let everywhere = of.get("replace_all").and_then(Value::as_bool) == Some(true);
        (!everywhere).then_some((text(of, "old_string")?, text(of, "new_string")?))
    }
    let path = text(input, "file_path").or_else(|| text(input, "notebook_path"))?;
    let texts = match tool {
        // Whether the file is there is not asked of the disk: the path is
        // the agent's, and may lead to another computer.
        "Write" => {
            let content = text(input, "content")?;
            return Some(vec![edits::of_content(path, EditChange::Changed, content)]);
        }
        "Edit" => vec![replaced(input)?],
        "MultiEdit" => input
            .get("edits")?
            .as_array()?
            .iter()
            .map(replaced)
            .collect::<Option<_>>()
            .filter(|edits: &Vec<_>| !edits.is_empty())?,
        "NotebookEdit" if text(input, "edit_mode") != Some("delete") => {
            vec![("", text(input, "new_source")?)]
        }
        _ => return None,
    };
    Some(vec![edits::of_texts(path, &texts)])
}

/// Claude Code's tool `name` with `input`, run in `cwd`, as Floti's action.
/// A tool it does not list is one of its own tools by that name, which rules
/// name as `tool(<name>)`.
fn tool_call(name: &str, input: &Value, cwd: Option<&str>) -> Result<ToolCall, NotUnderstood> {
    if BOOKKEEPING.contains(&name) {
        return Ok(ToolCall::Bookkeeping);
    }
    let field = |field: &str| -> Result<String, NotUnderstood> {
        input
            .get(field)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| NotUnderstood::new(format!("{name}'s input has no {field}")))
    };
    // A search with no folder searches the working folder.
    let folder = |field: &str| {
        input
            .get(field)
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
            .or(cwd)
            .unwrap_or(".")
            .to_owned()
    };
    let command = |shell: Shell| -> Result<Action, NotUnderstood> {
        Ok(Action::Command {
            line: field("command")?,
            shell,
            cwd: cwd.map(str::to_owned),
        })
    };
    let action = match name {
        "Read" => Action::Read {
            path: field("file_path")?,
        },
        "NotebookRead" => Action::Read {
            path: field("notebook_path")?,
        },
        "Glob" | "Grep" | "LS" => Action::Read {
            path: folder("path"),
        },
        "Write" | "Edit" | "MultiEdit" => Action::Write {
            path: field("file_path")?,
        },
        "NotebookEdit" => Action::Write {
            path: field("notebook_path")?,
        },
        // Claude Code runs its Bash tool in bash, Git Bash on Windows.
        "Bash" => command(Shell::Posix)?,
        "PowerShell" => command(Shell::PowerShell)?,
        "WebFetch" => Action::Web(WebAction::Fetch { url: field("url")? }),
        "WebSearch" => Action::Web(WebAction::Search),
        _ => match name.strip_prefix("mcp__") {
            Some(rest) => {
                let (server, tool) = rest
                    .split_once("__")
                    .filter(|(server, tool)| !server.is_empty() && !tool.is_empty())
                    .ok_or_else(|| {
                        NotUnderstood::new(format!("{name} names no server and tool"))
                    })?;
                Action::Tool {
                    server: Some(server.to_owned()),
                    name: tool.to_owned(),
                }
            }
            None => Action::Tool {
                server: None,
                name: name.to_owned(),
            },
        },
    };
    Ok(ToolCall::Action(action))
}
