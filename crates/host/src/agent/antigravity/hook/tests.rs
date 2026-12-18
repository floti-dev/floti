use serde_json::json;

use super::*;
use crate::agent::hook::{Rules, handle};
use crate::agent::rules::{LaunchRules, RuleSet, SessionFolders};
use crate::platform::path_style::{Native as NativePaths, PathSpelling};
use floti_protocol::channels::common::PermissionMode;

fn read(event: Value) -> Event {
    AntigravityFormat
        .read(event.to_string().as_bytes(), &|_| None)
        .expect("an event")
}

fn tool_event(name: &str, args: Value) -> Value {
    json!({
        "conversationId": "c-sub", "rootConversationId": "c-root",
        "cwd": "/work", "hookEventName": "PreToolUse", "stepIdx": 2,
        "toolCall": { "id": "call_1", "name": name, "args": args }
    })
}

fn decided(name: &str, args: Value) -> ToolCall {
    match read(tool_event(name, args)).point {
        Point::BeforeTool(call) => call,
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_event_is_the_point_it_stands_for_and_names_the_root_conversation() {
    let event = |name: &str| {
        read(json!({
            "conversationId": "c-sub", "rootConversationId": "c-root",
            "cwd": "/work", "hookEventName": name, "workspacePaths": ["/work"],
        }))
    };
    let start = event("SessionStart");
    assert_eq!(start.point, Point::Start);
    assert_eq!(start.conversation_id.as_deref(), Some("c-root"));
    assert_eq!(event("PreInvocation").point, Point::Prompt);
    assert_eq!(event("PostToolUse").point, Point::AfterTool);
    assert_eq!(event("Stop").point, Point::TurnEnd);
    assert_eq!(event("PostInvocation").point, Point::Other);
    // No root: the conversation it names.
    let only = read(json!({"conversationId": "c-1", "hookEventName": "Stop"}));
    assert_eq!(only.conversation_id.as_deref(), Some("c-1"));
}

#[test]
fn its_tools_are_floti_actions_with_relative_paths_under_the_events_folder() {
    assert_eq!(
        decided(
            "run_command",
            json!({"CommandLine": "node mark.mjs x", "WaitMsBeforeAsync": 5000})
        ),
        ToolCall::Action(Action::Command {
            line: "node mark.mjs x".into(),
            shell: command_shell(),
            cwd: Some("/work".into()),
        })
    );
    assert_eq!(
        decided(
            "call_mcp_tool",
            json!({"ServerName": "floti-browser", "ToolName": "browser_tabs", "Arguments": {}})
        ),
        ToolCall::Action(Action::Tool {
            server: Some("floti-browser".into()),
            name: "browser_tabs".into(),
        })
    );
    assert_eq!(
        decided("write_file", json!({"Path": "notes.txt", "Content": "x"})),
        ToolCall::Action(Action::Write {
            path: Path::new("/work")
                .join("notes.txt")
                .to_string_lossy()
                .into_owned()
        })
    );
    assert_eq!(
        decided("read_file", json!({"Path": "/abs/a.rs"})),
        ToolCall::Action(Action::Read {
            path: "/abs/a.rs".into()
        })
    );
    assert_eq!(
        decided("search_web", json!({"query": "x"})),
        ToolCall::Action(Action::Web(WebAction::Search))
    );
    assert_eq!(
        decided("read_url_content", json!({"Url": "https://example.com/"})),
        ToolCall::Action(Action::Web(WebAction::Fetch {
            url: "https://example.com/".into()
        }))
    );
    assert_eq!(decided("manage_task", json!({})), ToolCall::Bookkeeping);
    assert_eq!(
        decided("browser_subagent", json!({})),
        ToolCall::Action(Action::Tool {
            server: None,
            name: "browser_subagent".into()
        })
    );
}

#[test]
fn a_tool_call_it_cannot_read_is_not_understood() {
    for event in [
        tool_event("run_command", json!({})),
        tool_event("call_mcp_tool", json!({"ServerName": "x"})),
        tool_event("write_file", json!({"Content": "x"})),
        json!({"hookEventName": "PreToolUse", "cwd": "/w"}),
        json!({"conversationId": "c"}),
    ] {
        assert!(
            AntigravityFormat
                .read(event.to_string().as_bytes(), &|_| None)
                .is_err(),
            "{event}"
        );
    }
}

#[test]
fn answers_are_spelled_auto_approve_force_ask_deny_or_nothing_never_allow_or_empty() {
    let tool = Point::BeforeTool(ToolCall::Bookkeeping);
    let printed = |answer| {
        let reply = AntigravityFormat.reply(answer, Some(&tool));
        assert_eq!(reply.code, 0);
        String::from_utf8(reply.stdout).unwrap()
    };
    let why = "Floti refused it: the tool floti-agents/agents_send matches this session's rule \
               tool(floti-agents/agents_send).";
    for (answer, decision) in [
        (Answer::Allow, "auto_approve"),
        (Answer::Ask, "force_ask"),
        (Answer::Deny(why.into()), "deny"),
    ] {
        let refused = matches!(answer, Answer::Deny(_));
        let said: Value = serde_json::from_str(&printed(answer)).unwrap();
        assert_eq!(said["decision"], decision);
        assert!(
            said["reason"]
                .as_str()
                .is_some_and(|r| r.starts_with("Floti"))
        );
        // A refusal shows its own reason.
        if refused {
            assert_eq!(said["reason"], why);
        }
    }
    assert_eq!(printed(Answer::None), "");
    // An event it could not read is still answered, with exit 0.
    let unread = AntigravityFormat.reply(Answer::Deny(why.into()), None);
    assert_eq!(unread.code, 0);
    assert!(
        String::from_utf8(unread.stdout)
            .unwrap()
            .contains("\"deny\"")
    );
    // A point that decides nothing prints nothing.
    assert_eq!(
        AntigravityFormat.reply(Answer::Deny(why.into()), Some(&Point::Start)),
        Reply::silent()
    );
}

fn rules(mode: PermissionMode) -> LaunchRules {
    LaunchRules {
        mode,
        folders: SessionFolders::new(NativePaths.style(), work(), Vec::new(), work()).unwrap(),
        rules: RuleSet::parse("allow: command(git status *)\ndeny: command(rm *)").unwrap(),
    }
}

fn work() -> String {
    std::env::temp_dir()
        .join("agy work")
        .to_string_lossy()
        .into_owned()
}

/// What `floti hook antigravity` prints for `line` run as a command in `mode`.
fn answered(mode: PermissionMode, line: &str) -> String {
    let event = json!({
        "conversationId": "c", "cwd": work(), "hookEventName": "PreToolUse",
        "toolCall": { "name": "run_command", "args": { "CommandLine": line } }
    });
    let outcome = handle(
        &AntigravityFormat,
        event.to_string().as_bytes(),
        || Rules::Read(Box::new(rules(mode))),
        &|_| None,
        0,
    );
    assert_eq!(outcome.reply.code, 0);
    let printed = String::from_utf8(outcome.reply.stdout).unwrap();
    if printed.is_empty() {
        return "none".into();
    }
    serde_json::from_str::<Value>(&printed).unwrap()["decision"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn each_mode_answers_by_floti_s_table_with_auto_left_to_agy() {
    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan};
    let cases = [
        (Plan, "make", "deny"),
        (Manual, "make", "force_ask"),
        (AcceptEdits, "make", "force_ask"),
        (DontAsk, "make", "deny"),
        (BypassPermissions, "make", "auto_approve"),
        (Auto, "make", "none"),
        (Auto, "git status", "auto_approve"),
        (BypassPermissions, "rm -rf build", "deny"),
    ];
    for (mode, line, expected) in cases {
        assert_eq!(answered(mode, line), expected, "{mode:?} {line}");
    }
}

#[test]
fn an_unreadable_event_or_rules_are_answered_with_exit_0() {
    let outcome = handle(
        &AntigravityFormat,
        b"not json",
        || Rules::Unreadable { mode: None },
        &|_| None,
        0,
    );
    assert_eq!(outcome.reply.code, 0);
    assert!(
        String::from_utf8(outcome.reply.stdout)
            .unwrap()
            .contains("force_ask")
    );
    let outcome = handle(
        &AntigravityFormat,
        b"not json",
        || Rules::Unreadable {
            mode: Some(PermissionMode::DontAsk),
        },
        &|_| None,
        0,
    );
    assert!(
        String::from_utf8(outcome.reply.stdout)
            .unwrap()
            .contains("\"deny\"")
    );
}

fn row(pid: u32, parent_pid: u32, name: &str) -> ProcessRow {
    ProcessRow {
        pid,
        parent_pid,
        name: name.into(),
        command_line: None,
    }
}

#[test]
fn the_agent_is_the_hooks_parent_or_the_parent_of_the_shell_that_ran_it() {
    let through_cmd = [
        row(10, 1, "agy.exe"),
        row(20, 10, "cmd.exe"),
        row(30, 20, "floti.exe"),
    ];
    assert_eq!(agent_pid(&through_cmd, 30), Some(10));
    let through_sh = [row(10, 1, "agy"), row(20, 10, "sh"), row(30, 20, "floti")];
    assert_eq!(agent_pid(&through_sh, 30), Some(10));
    let in_place = [row(10, 1, "agy"), row(30, 10, "floti")];
    assert_eq!(agent_pid(&in_place, 30), Some(10));
    assert_eq!(agent_pid(&[row(30, 0, "floti")], 30), None);
    assert_eq!(agent_pid(&[], 30), None);
}
