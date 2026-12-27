//! Codex's hook events and answers, as `floti hook codex` reads and writes
//! them. Measured against Codex 0.174.0.
//!
//! Every event is one JSON object carrying `hook_event_name`, `session_id`
//! (the conversation, Codex's thread id) and `cwd`. A launch registers the
//! hook for three events only ([`super::HOOK_EVENTS`]); the rest are read
//! for completeness:
//!
//! | event | the session |
//! |---|---|
//! | `SessionStart` | idle: started, or reopened |
//! | `UserPromptSubmit` | working |
//! | `PreToolUse` | working, and the tool is decided |
//! | `PermissionRequest` | Codex is about to ask a person, and the tool is decided |
//! | `PostToolUse` | working |
//! | `Stop`, `Interrupt` | idle |
//! | anything else | nothing |
//!
//! Codex takes few answers, and an answer it does not take at a point counts
//! as a failed hook, after which the call goes ahead as if no hook had
//! answered. So `PreToolUse` is answered only Deny
//! (`permissionDecision: "deny"` with a reason); `PermissionRequest` is
//! answered Allow (`decision.behavior: "allow"`) or Deny (`"deny"` with a
//! message); and a rule's Ask, Defer and no rule print nothing, which leaves
//! the call to Codex's own mode and sandbox. When the hook cannot decide it
//! refuses, since anything else lets Codex go ahead: an event it cannot read,
//! a fault of its own or an answer it cannot write with exit 2, which Codex
//! takes as a refusal, and a tool call whose rules it cannot read with a deny.
//!
//! Its tools in Floti's kinds: `Bash` is a command, run in the user's own
//! shell (PowerShell on Windows); `apply_patch` writes each file its patch
//! names; `mcp__<server>__<tool>` is a tool of a server, Floti's families
//! spelled with underscores (`floti_browser`); `web_search` is a search; any
//! other is one of Codex's own tools by that name. Codex has no read tool: it
//! reads by running commands, so `read()` rules meet it as commands.
//!
//! Every event's `permission_mode` is `default`, whatever Codex runs in, so
//! no mode is read from an event.

use std::path::Path;

use floti_protocol::channels::sessions::PromptAction;
use serde_json::Value;

use super::{patch, server_name};
use crate::agent::hook::request::{PromptPoint, PromptRequest, call_of};
use crate::agent::hook::{Answer, Event, EventFormat, NotUnderstood, Point, Reply, ToolCall};
use crate::agent::rules::{Action, Shell, WebAction};
use crate::platform::command_shell::{CommandShell, Native as NativeShell, ShellFamily};

/// Codex's format, named `codex`.
#[derive(Debug, Clone, Copy)]
pub struct CodexFormat;

impl EventFormat for CodexFormat {
    fn name(&self) -> &'static str {
        "codex"
    }

    /// Codex is launched in the mode Floti's stands for, mapped to its own
    /// approval policy and sandbox, which decide what Floti's rules do not
    /// name.
    fn modes_are_its_own(&self) -> bool {
        true
    }

    fn refuses_when_undecided(&self) -> bool {
        true
    }

    fn read(
        &self,
        input: &[u8],
        _env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood> {
        let event: Value = serde_json::from_slice(input)
            .map_err(|err| NotUnderstood::new(format!("the event does not read: {err}")))?;
        let text = |name: &str| event.get(name).and_then(Value::as_str);
        let name = text("hook_event_name")
            .ok_or_else(|| NotUnderstood::new("the event has no hook_event_name"))?;
        let tool = || -> Result<ToolCall, NotUnderstood> {
            let tool = text("tool_name")
                .ok_or_else(|| NotUnderstood::new(format!("a {name} event names no tool")))?;
            tool_call(
                tool,
                event.get("tool_input").unwrap_or(&Value::Null),
                text("cwd"),
            )
        };
        let point = match name {
            "SessionStart" => Point::Start,
            "UserPromptSubmit" => Point::Prompt,
            "PreToolUse" => Point::BeforeTool(tool()?),
            "PermissionRequest" => Point::PermissionRequest(tool()?),
            "PostToolUse" => Point::AfterTool,
            "Stop" | "Interrupt" => Point::TurnEnd,
            _ => Point::Other,
        };
        Ok(Event {
            conversation_id: text("session_id")
                .filter(|id| !id.is_empty())
                .map(str::to_owned),
            agent_pid: None,
            point,
        })
    }

    fn refusal_code(&self) -> Option<u8> {
        Some(2)
    }

    fn reply(&self, answer: Answer, point: Option<&Point>) -> Reply {
        let output = match (point, answer) {
            // The reason Codex shows the model with a refusal: its why.
            (Some(Point::BeforeTool(_)), Answer::Deny(why)) => serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": why,
                }
            }),
            (Some(Point::PermissionRequest(_)), Answer::Allow) => serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": { "behavior": "allow" },
                }
            }),
            (Some(Point::PermissionRequest(_)), Answer::Deny(why)) => serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": { "behavior": "deny", "message": why },
                }
            }),
            // An event that could not be read: exit 2 refuses at any point.
            (None, Answer::Deny(_)) => return Reply::failed(),
            _ => return Reply::silent(),
        };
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
        let subagent = text("agent_id");
        let call = call_of(tool, input, subagent);
        match name {
            "PermissionRequest" => Some(PromptPoint::Asked {
                call,
                request: request(tool, input).in_terminal_if(subagent.is_some()),
            }),
            "PostToolUse" => Some(PromptPoint::Finished { call }),
            _ => None,
        }
    }
}

/// What the description of a `Bash` request begins with when Codex asks to
/// let a running command reach the network, which is another prompt.
const NETWORK_ACCESS: &str = "network-access";

/// What Codex asks a person for when it asks to use `tool` on `input`.
fn request(tool: &str, input: &Value) -> PromptRequest {
    let description = input.get("description").and_then(Value::as_str);
    match tool {
        "Bash" => PromptRequest::new(
            PromptAction::Run,
            tool,
            input.get("command").and_then(Value::as_str),
        )
        .described(description)
        .in_terminal_if(description.is_some_and(|said| said.trim().starts_with(NETWORK_ACCESS))),
        "apply_patch" => {
            let text = patch_text(input).unwrap_or_default();
            PromptRequest::new(
                PromptAction::Edit,
                tool,
                Some(&patched_files(text).join(", ")),
            )
            .described(description)
            .editing(patch::edits(text))
        }
        _ => PromptRequest::new(PromptAction::Other, tool, Some(&input.to_string())),
    }
}

/// The patch `apply_patch` is given in `input`.
fn patch_text(input: &Value) -> Option<&str> {
    ["command", "input", "patch"]
        .into_iter()
        .find_map(|field| input.get(field).and_then(Value::as_str))
        .or_else(|| input.as_str())
}

/// The shell Codex runs its `Bash` tool's commands in: the user's own.
fn command_shell() -> Shell {
    match NativeShell.family() {
        ShellFamily::PowerShell => Shell::PowerShell,
        ShellFamily::Posix => Shell::Posix,
    }
}

/// Codex's tool `name` with `input`, run in `cwd`, as Floti's actions.
fn tool_call(name: &str, input: &Value, cwd: Option<&str>) -> Result<ToolCall, NotUnderstood> {
    let action = match name {
        "Bash" => Action::Command {
            line: input
                .get("command")
                .and_then(Value::as_str)
                .ok_or_else(|| NotUnderstood::new("Bash's input has no command"))?
                .to_owned(),
            shell: command_shell(),
            cwd: cwd.map(str::to_owned),
        },
        "apply_patch" => {
            let patch = patch_text(input)
                .ok_or_else(|| NotUnderstood::new("apply_patch's input holds no patch"))?;
            let writes: Vec<Action> = patched_files(patch)
                .into_iter()
                .map(|path| Action::Write {
                    path: placed(&path, cwd),
                })
                .collect();
            if writes.is_empty() {
                return Err(NotUnderstood::new("apply_patch's patch names no file"));
            }
            return Ok(ToolCall::Actions(writes));
        }
        "web_search" => Action::Web(WebAction::Search),
        _ => match name.strip_prefix("mcp__") {
            Some(rest) => {
                let (server, tool) = rest
                    .split_once("__")
                    .filter(|(server, tool)| !server.is_empty() && !tool.is_empty())
                    .ok_or_else(|| {
                        NotUnderstood::new(format!("{name} names no server and tool"))
                    })?;
                Action::Tool {
                    server: Some(server_name::floti(server)),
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

/// Every file a patch in Codex's own patch format adds, updates, deletes or
/// moves to, in the order it names them.
pub fn patched_files(patch: &str) -> Vec<String> {
    const HEADERS: [&str; 4] = [
        "*** Add File: ",
        "*** Update File: ",
        "*** Delete File: ",
        "*** Move to: ",
    ];
    patch
        .lines()
        .filter_map(|line| {
            let line = line.trim_end_matches('\r');
            HEADERS
                .iter()
                .find_map(|header| line.strip_prefix(header))
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

/// `path` as the matcher places it: a relative one under `cwd`, where the
/// event names one.
fn placed(path: &str, cwd: Option<&str>) -> String {
    match cwd {
        Some(cwd) if Path::new(path).is_relative() && !path.starts_with('~') => {
            Path::new(cwd).join(path).to_string_lossy().into_owned()
        }
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(event: Value) -> Event {
        CodexFormat
            .read(event.to_string().as_bytes(), &|_| None)
            .expect("an event")
    }

    fn printed(reply: &Reply) -> Value {
        serde_json::from_slice(&reply.stdout).expect("JSON")
    }

    #[test]
    fn session_start_names_the_conversation_and_is_idle() {
        let event = read(json!({
            "session_id": "0190aaaa-0000-7000-8000-000000000001",
            "transcript_path": "C:\\rollout.jsonl",
            "cwd": "C:\\work",
            "hook_event_name": "SessionStart",
            "model": "gpt-6-luna",
            "permission_mode": "default",
            "source": "startup"
        }));
        assert_eq!(event.point, Point::Start);
        assert_eq!(
            event.conversation_id.as_deref(),
            Some("0190aaaa-0000-7000-8000-000000000001")
        );
    }

    #[test]
    fn a_shell_command_is_a_command_in_the_users_shell_run_in_the_events_folder() {
        let event = read(json!({
            "session_id": "s", "cwd": "/work", "hook_event_name": "PreToolUse",
            "tool_name": "Bash", "tool_input": { "command": "node mark.mjs e-deny" },
            "tool_use_id": "exec-1"
        }));
        assert_eq!(
            event.point,
            Point::BeforeTool(ToolCall::Action(Action::Command {
                line: "node mark.mjs e-deny".into(),
                shell: command_shell(),
                cwd: Some("/work".into()),
            }))
        );
    }

    #[test]
    fn a_permission_request_is_a_decided_point_with_its_tool() {
        let event = read(json!({
            "session_id": "s", "cwd": "/work", "hook_event_name": "PermissionRequest",
            "tool_name": "mcp__floti_proof__proof_plain", "tool_input": { "name": "pd1" }
        }));
        assert_eq!(
            event.point,
            Point::PermissionRequest(ToolCall::Action(Action::Tool {
                server: Some("floti-proof".into()),
                name: "proof_plain".into(),
            }))
        );
    }

    #[test]
    fn a_user_server_keeps_its_own_name_and_floti_families_take_their_dashes_back() {
        let tool = |name: &str| match read(json!({
            "session_id": "s", "hook_event_name": "PreToolUse",
            "tool_name": name, "tool_input": {}
        }))
        .point
        {
            Point::BeforeTool(ToolCall::Action(Action::Tool { server, name })) => (server, name),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            tool("mcp__floti_plugin_trackr__get"),
            (Some("floti-plugin-trackr".into()), "get".into())
        );
        assert_eq!(
            tool("mcp__node_repl__js"),
            (Some("node_repl".into()), "js".into())
        );
        assert_eq!(tool("update_plan"), (None, "update_plan".into()));
    }

    #[test]
    fn a_patch_writes_every_file_it_names_placed_under_the_events_folder() {
        let patch = "*** Begin Patch\n*** Add File: notes.txt\n+hi\n*** Update File: /abs/a.rs\n*** Move to: /abs/b.rs\n@@\n-x\n+y\n*** Delete File: old.txt\n*** End Patch\n";
        let event = read(json!({
            "session_id": "s", "cwd": "/work", "hook_event_name": "PreToolUse",
            "tool_name": "apply_patch", "tool_input": { "command": patch }
        }));
        let Point::BeforeTool(ToolCall::Actions(writes)) = event.point else {
            panic!("{:?}", event.point);
        };
        let paths: Vec<String> = writes
            .into_iter()
            .map(|action| match action {
                Action::Write { path } => path,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            paths,
            [
                Path::new("/work")
                    .join("notes.txt")
                    .to_string_lossy()
                    .into_owned(),
                "/abs/a.rs".to_owned(),
                "/abs/b.rs".to_owned(),
                Path::new("/work")
                    .join("old.txt")
                    .to_string_lossy()
                    .into_owned(),
            ]
        );
    }

    #[test]
    fn a_patch_naming_no_file_or_a_tool_with_no_input_is_not_understood() {
        let bad = |tool: &str, input: Value| {
            CodexFormat
                .read(
                    json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input })
                        .to_string()
                        .as_bytes(),
                    &|_| None,
                )
                .is_err()
        };
        assert!(bad(
            "apply_patch",
            json!({ "command": "*** Begin Patch\n*** End Patch" })
        ));
        assert!(bad("Bash", json!({})));
        assert!(bad("mcp__floti_sessions", json!({})));
    }

    /// What a permission request for `tool` with `input` is kept as.
    fn asked(tool: &str, input: Value, agent: Option<&str>) -> PromptRequest {
        let event = json!({
            "hook_event_name": "PermissionRequest", "session_id": "s", "cwd": "/work",
            "tool_name": tool, "tool_input": input, "agent_id": agent
        });
        match CodexFormat.prompt(event.to_string().as_bytes()) {
            Some(PromptPoint::Asked { request, .. }) => request,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_command_and_a_patch_are_told_as_what_they_run_and_change() {
        let run = asked(
            "Bash",
            json!({ "command": "curl x.test", "description": "Read it" }),
            None,
        );
        assert_eq!(run.action, PromptAction::Run);
        assert_eq!(run.text, "curl x.test");
        assert_eq!(run.description.as_deref(), Some("Read it"));
        assert!(!run.terminal_only);

        let patch =
            "*** Begin Patch\n*** Add File: a.txt\n+hi\n*** Delete File: b.txt\n*** End Patch\n";
        let edit = asked("apply_patch", json!({ "command": patch }), None);
        assert_eq!(edit.action, PromptAction::Edit);
        assert_eq!(edit.text, "a.txt, b.txt");
        assert_eq!(edit.edits.map(|edits| edits.len()), Some(2));
        assert!(!edit.terminal_only);
    }

    #[test]
    fn a_prompt_that_is_another_dialog_or_cannot_be_told_whole_is_for_the_terminal() {
        let command = json!({ "command": "ls" });
        for (tool, input, agent) in [
            ("Bash", command, Some("a1")),
            (
                "Bash",
                json!({ "command": "curl x.test", "description": "network-access x.test" }),
                None,
            ),
            ("Bash", json!({ "command": ["ls"] }), None),
            ("apply_patch", json!({ "patch": 1 }), None),
        ] {
            assert!(
                asked(tool, input.clone(), agent).terminal_only,
                "{tool} {input}"
            );
        }
        // A patch that does not read is still a prompt, with no edits.
        let odd = asked(
            "apply_patch",
            json!({ "command": "*** Add File: a\nx" }),
            None,
        );
        assert_eq!((odd.text.as_str(), odd.edits), ("a", None));
        assert!(odd.terminal_only);
    }

    #[test]
    fn its_keys_hold_for_commands_and_patches_and_never_for_mcp_tools() {
        let keys = super::super::PROMPT_KEYS;
        assert_eq!((keys.allow_once, keys.deny), (&b"y"[..], &b"\x1b"[..]));
        for (tool, held) in [
            ("Bash", true),
            ("apply_patch", true),
            ("mcp__docs__read", false),
            ("write_stdin", false),
        ] {
            assert_eq!(keys.hold_for(tool), held, "{tool}");
        }
    }

    const WHY: &str = "Floti refused it: rm -rf build matches this session's rule command(rm *).";

    #[test]
    fn before_a_tool_only_a_refusal_is_printed_with_its_reason() {
        let before = Point::BeforeTool(ToolCall::Bookkeeping);
        let deny = CodexFormat.reply(Answer::Deny(WHY.into()), Some(&before));
        assert_eq!(deny.code, 0);
        assert_eq!(
            printed(&deny),
            json!({ "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": WHY,
            }})
        );
        // Allow and ask there are hook failures to Codex: never printed.
        for answer in [Answer::Allow, Answer::Ask, Answer::None] {
            assert_eq!(CodexFormat.reply(answer, Some(&before)), Reply::silent());
        }
    }

    #[test]
    fn at_a_permission_request_allow_and_deny_are_printed_and_ask_leaves_codexs_prompt() {
        let request = Point::PermissionRequest(ToolCall::Bookkeeping);
        assert_eq!(
            printed(&CodexFormat.reply(Answer::Allow, Some(&request))),
            json!({ "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": { "behavior": "allow" },
            }})
        );
        assert_eq!(
            printed(&CodexFormat.reply(Answer::Deny(WHY.into()), Some(&request))),
            json!({ "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": { "behavior": "deny", "message": WHY },
            }})
        );
        for answer in [Answer::Ask, Answer::None] {
            assert_eq!(CodexFormat.reply(answer, Some(&request)), Reply::silent());
        }
    }

    #[test]
    fn an_unread_event_is_refused_with_exit_2_or_left_alone() {
        assert_eq!(
            CodexFormat.reply(Answer::Deny(WHY.into()), None),
            Reply::failed()
        );
        assert_eq!(CodexFormat.reply(Answer::Ask, None), Reply::silent());
        assert_eq!(
            CodexFormat.reply(Answer::Deny(WHY.into()), Some(&Point::Start)),
            Reply::silent()
        );
    }
}
