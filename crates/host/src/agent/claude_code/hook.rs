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
//! Code's own `defer`, which ends a `-p` run. The agent's process comes from
//! `CLAUDE_PID`, which Claude Code sets on what it starts.
//!
//! Every event also carries `permission_mode`, the mode Claude Code runs in
//! (`default` for Manual), by which the hook fails closed when the launch's
//! rules cannot be read.

use floti_protocol::channels::common::PermissionMode;
use serde_json::Value;

use crate::agent::hook::{Answer, Event, EventFormat, NotUnderstood, Point, Reply, ToolCall};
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

/// The answer's reason, which Claude Code shows the model with a refusal.
fn reason(answer: Answer) -> &'static str {
    match answer {
        Answer::Allow => "Floti: this session's rules allow it.",
        Answer::Ask => "Floti: this session's rules ask a person first.",
        _ => "Floti refused it: this session's rules or its permission mode do not allow it.",
    }
}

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
            agent_pid: env("CLAUDE_PID").and_then(|pid| pid.trim().parse().ok()),
            point,
        })
    }

    /// Claude Code takes every answer before a tool, and is asked nothing
    /// at a permission request, which it reports as blocked.
    fn reply(&self, answer: Answer, _point: Option<&Point>) -> Reply {
        let decision = match answer {
            Answer::Allow => "allow",
            Answer::Ask => "ask",
            Answer::Deny => "deny",
            Answer::None => return Reply::silent(),
        };
        let output = serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": decision,
                "permissionDecisionReason": reason(answer),
            }
        });
        Reply {
            stdout: format!("{output}\n").into_bytes(),
            code: 0,
        }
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
