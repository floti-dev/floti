use floti_protocol::channels::common::PermissionMode;
use serde_json::json;

use super::*;
use crate::agent::hook::{Outcome, Rules, handle};
use crate::agent::launch_folder::HookState;
use crate::agent::rules::{LaunchRules, RuleSet, SessionFolders};

fn read(event: &Value) -> Result<Event, NotUnderstood> {
    PiFormat.read(event.to_string().as_bytes(), &|_| None)
}

fn tool_event(name: &str, input: &Value) -> Value {
    json!({ "event": "tool_call", "pid": 7, "cwd": work(), "toolName": name, "input": input })
}

fn action(name: &str, input: &Value) -> Action {
    match read(&tool_event(name, input)).expect("an event").point {
        Point::BeforeTool(ToolCall::Action(action)) => action,
        other => panic!("{other:?}"),
    }
}

fn work() -> String {
    std::env::temp_dir()
        .join("pi work")
        .to_string_lossy()
        .into_owned()
}

fn inside(name: &str) -> String {
    Path::new(&work()).join(name).to_string_lossy().into_owned()
}

/// `event` under `rules` in `mode`.
fn handled(event: &Value, mode: PermissionMode, rules: &str) -> Outcome {
    let rules = LaunchRules {
        mode,
        folders: SessionFolders::new(NativePaths.style(), work(), Vec::new(), work()).unwrap(),
        rules: RuleSet::parse(rules).unwrap(),
    };
    handle(
        &PiFormat,
        event.to_string().as_bytes(),
        || Rules::Read(Box::new(rules.clone())),
        &|_| None,
        5,
    )
}

fn said(outcome: &Outcome) -> Value {
    assert_eq!(outcome.reply.code, 0);
    serde_json::from_slice(&outcome.reply.stdout).expect("an answer")
}

#[test]
fn each_event_says_what_the_session_is_doing_and_where_its_conversation_is() {
    use BlockedKind::{Permission, Question};
    use HookState::{Blocked, Idle, Working};
    for (event, more, state) in [
        ("session_start", json!({}), Some(Idle)),
        ("agent_start", json!({}), Some(Working)),
        (
            "ui_prompt_start",
            json!({ "kind": "confirm" }),
            Some(Blocked(Permission)),
        ),
        (
            "ui_prompt_start",
            json!({ "kind": "select" }),
            Some(Blocked(Question)),
        ),
        ("ui_prompt_end", json!({ "running": true }), Some(Working)),
        ("ui_prompt_end", json!({ "running": false }), Some(Idle)),
        ("agent_settled", json!({}), Some(Idle)),
        ("session_shutdown", json!({}), Some(Idle)),
        ("model_select", json!({}), None),
    ] {
        let mut sent = json!({
            "event": event, "pid": 4068, "cwd": work(),
            "sessionId": "p-1", "sessionFile": "/sessions/p-1.jsonl",
        });
        sent.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let outcome = handled(&sent, PermissionMode::Manual, "");
        assert_eq!(outcome.reply, Reply::silent(), "{sent}");
        let status = outcome.status;
        assert_eq!(status.as_ref().map(|s| &s.state), state.as_ref(), "{sent}");
        if let Some(status) = status {
            assert_eq!(status.conversation_id.as_deref(), Some("p-1"));
            assert_eq!(
                status.conversation_file.as_deref(),
                Some("/sessions/p-1.jsonl")
            );
            assert_eq!(status.agent_pid, Some(4068));
        }
    }
    // A session Pi keeps no file of.
    let kept_nowhere = json!({ "event": "agent_start", "sessionId": "p-1" });
    let status = handled(&kept_nowhere, PermissionMode::Manual, "").status;
    assert_eq!(status.unwrap().conversation_file, None);
}

#[test]
fn its_tools_are_floti_actions() {
    for (name, shell) in [("bash", Shell::Posix), ("powershell", Shell::PowerShell)] {
        assert_eq!(
            action(name, &json!({ "command": "git status", "timeout": null })),
            Action::Command {
                line: "git status".into(),
                shell,
                cwd: Some(work()),
            }
        );
    }
    for name in ["read", "grep", "find", "ls"] {
        assert_eq!(
            action(name, &json!({ "path": "a.rs", "pattern": "x" })),
            Action::Read {
                path: inside("a.rs")
            }
        );
    }
    assert_eq!(
        action("grep", &json!({ "pattern": "x" })),
        Action::Read { path: inside(".") }
    );
    for name in ["write", "edit"] {
        assert_eq!(
            action(name, &json!({ "path": "a.rs" })),
            Action::Write {
                path: inside("a.rs")
            }
        );
    }
    for (name, server, tool) in [
        (
            "mcp__floti_agents__agents_start",
            Some("floti_agents"),
            "agents_start",
        ),
        ("mcp__odd", None, "mcp__odd"),
        ("deploy", None, "deploy"),
    ] {
        assert_eq!(
            action(name, &json!({})),
            Action::Tool {
                server: server.map(str::to_owned),
                name: tool.into(),
            }
        );
    }
    for name in ["tool_search", "codemode"] {
        assert_eq!(
            read(&tool_event(name, &json!({}))).unwrap().point,
            Point::BeforeTool(ToolCall::Bookkeeping)
        );
    }
}

#[test]
fn a_path_is_the_file_pi_opens_for_it() {
    let windows = |path: &str| placed(path, None, PathStyle::Windows).unwrap();
    for (written, opened) in [
        ("/c/work/a.rs", r"C:\work\a.rs"),
        ("/mnt/d/a", r"D:\a"),
        ("/cygdrive/e", r"E:\"),
        ("/etc/a", "/etc/a"),
        ("//c/a", "//c/a"),
        ("/c\\a", "/c\\a"),
        ("~\\a", "~\\a"),
    ] {
        assert_eq!(windows(written), opened, "{written}");
    }
    let posix = |path: &str| placed(path, None, PathStyle::Posix).unwrap();
    assert_eq!(posix("/c/work"), "/c/work");

    let native = |path: &str| placed(path, Some(&work()), NativePaths.style());
    assert_eq!(native("~x"), Some(inside("~x")));
    assert_eq!(native("~/x").as_deref(), Some("~/x"));
    let file = inside("a b.rs");
    let address = url::Url::from_file_path(&file).unwrap();
    assert_eq!(native(address.as_str()), Some(file));
    assert_eq!(native("file://[/a"), None);

    // As it is, and as Pi read it before 1.11.
    let both = |path: &str| places(as_written(path), Some(&work()), NativePaths.style()).unwrap();
    assert_eq!(both("a.rs"), [inside("a.rs")]);
    assert_eq!(both("@.env"), [inside("@.env"), inside(".env")]);
    assert_eq!(both("a\u{00A0}b"), [inside("a\u{00A0}b"), inside("a b")]);
    assert_eq!(both("@~/x"), [inside("@~/x"), "~/x".to_owned()]);
}

#[test]
fn a_deny_rule_holds_for_a_path_however_pi_takes_it() {
    let address = url::Url::from_file_path(inside(".env")).unwrap();
    let answer = |path: &str| {
        let event = tool_event("read", &json!({ "path": path }));
        let rules = "deny: read(.env), read(@kept)";
        said(&handled(&event, PermissionMode::BypassPermissions, rules))["answer"].clone()
    };
    for path in [".env", "@.env", "./.env", address.as_str(), "@kept"] {
        assert_eq!(answer(path), "deny", "{path}");
    }
    assert_eq!(answer("@other"), "allow");
}

/// Where no file is there by the name it was given, Pi opens the one macOS
/// would have named so.
#[test]
fn a_deny_rule_holds_for_each_name_pi_looks_for() {
    let answer = |tool: &str, path: &str, denied: &str| {
        let event = tool_event(tool, &json!({ "path": path }));
        let rules = format!("deny: read({denied}), write({denied})");
        said(&handled(&event, PermissionMode::BypassPermissions, &rules))["answer"].clone()
    };
    for (path, denied) in [
        ("Client's keys.txt", "Client\u{2019}s keys.txt"),
        ("Shot 9.41 AM.png", "Shot 9.41\u{202F}AM.png"),
        ("Shot 9.41 pm.png", "Shot 9.41\u{202F}pm.png"),
        ("caf\u{e9}.txt", "cafe\u{301}.txt"),
        ("l'\u{e9}t\u{e9}.txt", "l\u{2019}e\u{301}te\u{301}.txt"),
        ("a\u{A0}l'b.txt", "a l\u{2019}b.txt"),
        ("Shot\u{A0}9.41\u{A0}AM.png", "Shot 9.41\u{202F}AM.png"),
    ] {
        let address = url::Url::from_file_path(inside(path)).unwrap();
        for tool in ["read", "edit", "grep", "find", "ls"] {
            for path in [path, address.as_str()] {
                assert_eq!(answer(tool, path, denied), "deny", "{tool} {path}");
            }
        }
        // It makes the file by the name it was given.
        assert_eq!(answer("write", path, denied), "allow", "{path}");
    }
    assert_eq!(
        answer("read", "Shot AMx.png", "Shot\u{202F}AMx.png"),
        "allow"
    );
}

#[test]
fn both_shells_and_a_servers_tools_are_answered_by_the_rules_and_the_mode() {
    const RULES: &str = "allow: command(git status *), tool(docs/search)\n\
                         deny: command(rm *), tool(docs/drop)";
    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan};
    let command = |name: &str, line: &str| tool_event(name, &json!({ "command": line }));
    for shell in ["bash", "powershell"] {
        for (mode, line, answer) in [
            (Manual, "git status", "allow"),
            (Manual, "rm x", "deny"),
            (Manual, "make", "ask"),
            (AcceptEdits, "make", "ask"),
            (Plan, "make", "deny"),
            (DontAsk, "make", "deny"),
            (BypassPermissions, "make", "allow"),
            (BypassPermissions, "rm x", "deny"),
            // Pi has no judge to leave it to.
            (Auto, "make", "ask"),
        ] {
            let said = said(&handled(&command(shell, line), mode, RULES));
            assert_eq!(said["answer"], answer, "{shell} {mode:?} {line}");
            assert_eq!(said["reason"].is_string(), answer == "deny", "{said}");
        }
    }
    for (tool, answer) in [
        ("mcp__docs__search", "allow"),
        ("mcp__docs__drop", "deny"),
        ("mcp__docs__other", "ask"),
        // It says so, since printing nothing is a failed hook to the extension.
        ("codemode", "none"),
    ] {
        let outcome = handled(&tool_event(tool, &json!({})), Manual, RULES);
        assert_eq!(said(&outcome)["answer"], answer, "{tool}");
        assert_eq!(outcome.status.unwrap().state, HookState::Working);
    }
}

#[test]
fn a_call_it_cannot_read_is_asked_about_or_refused_in_dont_ask() {
    for event in [
        json!({ "event": "tool_call" }),
        tool_event("bash", &json!({})),
        tool_event("bash", &json!({ "command": 5 })),
        tool_event("read", &json!({})),
        tool_event("ls", &json!({ "path": 5 })),
        tool_event("write", &json!({ "content": "x" })),
        json!({ "pid": 5 }),
    ] {
        assert!(read(&event).is_err(), "{event}");
        for (mode, answer) in [
            (PermissionMode::BypassPermissions, "ask"),
            (PermissionMode::DontAsk, "deny"),
        ] {
            let outcome = handled(&event, mode, "");
            assert_eq!(said(&outcome)["answer"], answer, "{event}");
            assert_eq!(outcome.status, None);
        }
    }
}

#[test]
fn what_its_dialog_asks_is_kept_for_a_client_until_it_closes() {
    let point = |event: &str, tool: &str, input: &Value| {
        let mut told = tool_event(tool, input);
        told["event"] = json!(event);
        let told = told.to_string();
        let outcome = handled(
            &serde_json::from_str(&told).unwrap(),
            PermissionMode::Manual,
            "",
        );
        assert_eq!((outcome.status, outcome.reply.stdout), (None, Vec::new()));
        PiFormat.prompt(told.as_bytes())
    };
    let asked = |tool: &str, input: &Value| {
        let Some(PromptPoint::Asked { call, request }) = point("ask_start", tool, input) else {
            panic!("{tool} is asked about");
        };
        let ended = point("ask_end", tool, input);
        assert_eq!(ended, Some(PromptPoint::Finished { call }));
        assert_eq!(request.tool, tool);
        request
    };
    let replaced = json!([{ "oldText": "a", "newText": "b" }]);
    for (tool, input, action, text) in [
        (
            "bash",
            json!({ "command": "make" }),
            PromptAction::Run,
            "make",
        ),
        (
            "powershell",
            json!({ "command": "ls" }),
            PromptAction::Run,
            "ls",
        ),
        (
            "read",
            json!({ "path": "a.txt" }),
            PromptAction::Other,
            "a.txt",
        ),
        (
            "write",
            json!({ "path": "a.txt", "content": "b\n" }),
            PromptAction::Edit,
            "a.txt",
        ),
        (
            "edit",
            json!({ "path": "a.txt", "edits": replaced }),
            PromptAction::Edit,
            "a.txt",
        ),
        (
            "ls",
            json!({ "path": "." }),
            PromptAction::Other,
            r#"{"path":"."}"#,
        ),
        (
            "mcp__docs__run",
            json!({ "of": 1 }),
            PromptAction::Other,
            r#"{"of":1}"#,
        ),
    ] {
        let request = asked(tool, &input);
        assert_eq!((request.action, request.text.as_str()), (action, text));
        assert!(!request.terminal_only, "{tool}");
        assert_eq!(request.edits.is_some(), action == PromptAction::Edit);
    }
    assert!(asked("edit", &json!({ "path": "a.txt" })).terminal_only);
    assert!(asked("bash", &json!({})).terminal_only);
    assert_eq!(point("model_select", "bash", &json!({})), None);
}
