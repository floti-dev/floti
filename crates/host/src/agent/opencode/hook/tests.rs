//! What each of the plugin's events reads as, and how each answer is spelled.
//! The rules' own decisions are the matcher's tests.

use serde_json::json;

use super::*;
use crate::testkit::TestDirs;

fn read(event: &Value) -> Result<Event, NotUnderstood> {
    OpenCodeFormat.read(event.to_string().as_bytes(), &|_| None)
}

/// The actions `event` asks for, as an evaluation in `cwd`.
fn wanted(cwd: &Path, mut event: Value) -> Vec<Action> {
    event["event"] = "evaluate".into();
    event["cwd"] = cwd.to_str().into();
    match read(&event).unwrap().point {
        Point::BeforeTool(ToolCall::Action(action)) => vec![action],
        Point::BeforeTool(ToolCall::Actions(actions)) => actions,
        other => panic!("{other:?}"),
    }
}

fn text(path: impl AsRef<Path>) -> String {
    path.as_ref().to_str().unwrap().to_owned()
}

#[test]
fn a_command_is_the_whole_line_of_its_call_in_the_shell_that_runs_it() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("app");
    let command = |shell: Option<&str>, input: Value| {
        wanted(
            &cwd,
            json!({
                "action": "shell",
                "resources": ["echo x"],
                "shell": shell,
                "call": { "tool": "shell", "input": input },
            }),
        )
    };
    let line = "echo x > ../out";
    for (program, shell) in [
        (
            Some("C:\\Program Files\\PowerShell\\7\\pwsh.exe"),
            Shell::PowerShell,
        ),
        (Some("powershell"), Shell::PowerShell),
        (Some("C:\\Windows\\System32\\cmd.exe"), Shell::Cmd),
        (Some("/bin/zsh"), Shell::Posix),
        (None, Shell::Posix),
    ] {
        assert_eq!(
            command(program, json!({ "command": line })),
            [Action::Command {
                line: line.into(),
                shell,
                cwd: Some(text(&cwd)),
            }]
        );
    }
    assert_eq!(
        command(None, json!({ "command": line, "workdir": "sub" })),
        [Action::Command {
            line: line.into(),
            shell: Shell::Posix,
            cwd: Some(text(cwd.join("sub"))),
        }]
    );
}

#[test]
fn files_are_placed_from_the_folder_the_session_works_in() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("app");
    let outside = text(dirs.folder("other").join("b.txt"));
    let read = |path: String| Action::Read { path };
    let write = |path: String| Action::Write { path };
    assert_eq!(
        wanted(
            &cwd,
            json!({ "action": "edit", "resources": ["a.txt", outside] })
        ),
        [write(text(cwd.join("a.txt"))), write(outside.clone())]
    );
    assert_eq!(
        wanted(&cwd, json!({ "action": "read", "resources": [outside] })),
        [read(outside.clone())]
    );
    assert_eq!(
        wanted(
            &cwd,
            json!({ "action": "grep", "resources": ["TODO"], "metadata": { "path": "src" } })
        ),
        [read(text(cwd.join("src")))]
    );
    assert_eq!(
        wanted(&cwd, json!({ "action": "glob", "resources": ["*"] })),
        [read(text(cwd.join(".")))]
    );
    assert_eq!(
        wanted(
            &cwd,
            json!({ "action": "read", "resources": ["opencode://skills/x"] })
        ),
        [Action::Tool {
            server: None,
            name: "read".into()
        }]
    );
}

#[test]
fn the_web_a_servers_tool_and_any_other_action_are_what_they_are() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("app");
    assert_eq!(
        wanted(
            &cwd,
            json!({ "action": "webfetch", "resources": ["https://example.com/a"] })
        ),
        [Action::Web(WebAction::Fetch {
            url: "https://example.com/a".into()
        })]
    );
    assert_eq!(
        wanted(
            &cwd,
            json!({ "action": "websearch", "resources": ["cats"] })
        ),
        [Action::Web(WebAction::Search)]
    );
    let call = json!({ "tool": "my_server_do_it", "server": "my_server", "name": "do_it" });
    assert_eq!(
        wanted(
            &cwd,
            json!({ "action": "my_server_do_it", "resources": ["*"], "call": call })
        ),
        [Action::Tool {
            server: Some("my_server".into()),
            name: "do_it".into()
        }]
    );
    assert_eq!(
        wanted(
            &cwd,
            json!({ "action": "external_directory", "resources": ["/x/*"], "call": call })
        ),
        [Action::Tool {
            server: None,
            name: "external_directory".into()
        }]
    );
}

#[test]
fn its_bookkeeping_is_answered_with_none() {
    for action in BOOKKEEPING {
        let event = read(&json!({ "event": "evaluate", "action": action, "resources": ["*"] }));
        let point = event.unwrap().point;
        assert_eq!(point, Point::BeforeTool(ToolCall::Bookkeeping), "{action}");
        let reply = OpenCodeFormat.reply(Answer::None, Some(&point));
        assert_eq!(reply.stdout, b"{\"answer\":\"none\"}\n");
    }
}

#[test]
fn an_evaluation_that_does_not_say_what_it_is_of_is_not_understood() {
    let shell = |call: Value| json!({ "event": "evaluate", "action": "shell", "resources": ["ls"], "call": call });
    for event in [
        json!({ "event": "evaluate" }),
        json!({ "event": "evaluate", "action": "edit" }),
        shell(Value::Null),
        shell(json!({ "tool": "execute", "input": { "command": "ls" } })),
        shell(json!({ "tool": "shell", "input": {} })),
    ] {
        assert!(read(&event).is_err(), "{event}");
    }
}

#[test]
fn what_the_session_is_doing_comes_with_the_one_on_screen() {
    for (event, point) in [
        (
            json!({ "event": "session", "running": true }),
            Point::AfterTool,
        ),
        (json!({ "event": "session" }), Point::TurnEnd),
        (
            json!({ "event": "failed", "message": "no credit" }),
            Point::Failed(Some("no credit".into())),
        ),
        (json!({ "event": "something" }), Point::Other),
    ] {
        let mut event = event;
        event["sessionId"] = "ses_1".into();
        event["pid"] = 7.into();
        assert_eq!(
            read(&event).unwrap(),
            Event {
                conversation_id: Some("ses_1".into()),
                agent_pid: Some(7),
                point
            }
        );
    }
}

#[test]
fn only_a_tool_is_answered_and_nothing_undecided_is_let_through() {
    let command = Point::BeforeTool(ToolCall::Action(Action::Web(WebAction::Search)));
    let said = |answer, point| {
        let reply = OpenCodeFormat.reply(answer, point);
        assert_eq!(reply.code, 0);
        serde_json::from_slice::<Value>(&reply.stdout).unwrap()
    };
    assert_eq!(
        said(Answer::Allow, Some(&command)),
        json!({ "answer": "allow" })
    );
    assert_eq!(
        said(Answer::None, Some(&command)),
        json!({ "answer": "ask", "by": "mode" })
    );
    assert_eq!(
        said(Answer::Ask, None),
        json!({ "answer": "ask", "by": "mode" })
    );
    assert_eq!(said(Answer::AskByRule, None), json!({ "answer": "ask" }));
    assert_eq!(
        said(Answer::Deny("no".into()), Some(&command)),
        json!({ "answer": "deny", "reason": "no" })
    );
    assert_eq!(
        OpenCodeFormat.reply(Answer::None, Some(&Point::TurnEnd)),
        Reply::silent()
    );
    assert_eq!(OpenCodeFormat.refusal_code(), Some(2));
    assert!(OpenCodeFormat.refuses_when_undecided());
}

/// What a client is shown of a request, and what answers it.
fn asks(event: &Value) -> PromptRequest {
    let mut event = event.clone();
    event["event"] = "asked".into();
    event["id"] = "per_1".into();
    event["asker"] = "ses_2".into();
    assert_eq!(
        read(&event).unwrap().point,
        Point::Blocked(BlockedKind::Permission)
    );
    match OpenCodeFormat.prompt(event.to_string().as_bytes()) {
        Some(PromptPoint::Asked { request, .. }) => request,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_command_is_asked_about_whole_and_one_not_known_is_left_to_the_terminal() {
    let mut event = json!({ "action": "shell", "resources": ["make"],
        "call": { "tool": "shell", "input": { "command": "make > a", "description": "Builds it" } } });
    let request = asks(&event);
    assert_eq!(
        (request.action, request.tool.as_str(), request.text.as_str()),
        (PromptAction::Run, "shell", "make > a")
    );
    assert_eq!(request.description.as_deref(), Some("Builds it"));
    assert!(!request.terminal_only && request.reply_to.is_none());
    event["call"] = Value::Null;
    assert!(asks(&event).terminal_only);
}

#[test]
fn an_edit_is_shown_by_its_patches_or_by_what_the_call_says() {
    let mut event = json!({ "action": "edit", "resources": ["a.txt"],
        "metadata": { "files": [{ "file": "a.txt", "patch": "--- a\n+++ a\n@@ -1,1 +1,1 @@\n-one\n+two\n" }] },
        "call": { "tool": "edit", "input": { "path": "a.txt", "oldString": "1", "newString": "2" } } });
    let lines = |request: &PromptRequest| -> Vec<String> {
        let edits = request.edits.iter().flatten();
        edits
            .flat_map(|edit| edit.hunks.iter().flat_map(|hunk| hunk.lines.clone()))
            .collect()
    };
    let request = asks(&event);
    assert_eq!(
        (request.action, request.text.as_str()),
        (PromptAction::Edit, "a.txt")
    );
    assert_eq!(lines(&request), ["-one", "+two"]);
    assert!(!request.terminal_only);

    event["metadata"] = json!({ "files": [{ "file": "a.txt", "status": "modified" }] });
    assert_eq!(lines(&asks(&event)), ["-1", "+2"]);
    event["call"] = json!({ "tool": "write", "input": { "path": "a.txt", "content": "all" } });
    assert_eq!(lines(&asks(&event)), ["+all"]);
    event["call"] = json!({ "tool": "patch", "input": {} });
    assert!(asks(&event).terminal_only, "its change is not known");
}

#[test]
fn a_tool_is_shown_with_what_it_is_given_and_anything_else_by_what_it_names() {
    let tool = json!({ "action": "files_drop", "resources": ["*"], "metadata": { "input": { "id": 7 } },
        "call": { "tool": "execute", "input": { "code": "" } } });
    let request = asks(&tool);
    assert_eq!(
        (request.tool.as_str(), request.text.as_str()),
        ("files_drop", r#"{"id":7}"#)
    );
    let fetch = json!({ "action": "webfetch", "resources": ["https://example.com"] });
    assert_eq!(asks(&fetch).text, "https://example.com");
}

#[test]
fn a_subagents_request_is_answered_by_its_ids_and_goes_when_it_is_answered() {
    let request = asks(&json!({ "action": "read", "resources": ["a"], "apart": true }));
    assert_eq!(
        request.reply_to,
        Some(ReplyTo {
            session: "ses_2".into(),
            request: "per_1".into()
        })
    );
    let call = |event: &str, id: &str| {
        let event = json!({ "event": event, "id": id, "action": "read", "resources": ["a"] });
        match OpenCodeFormat.prompt(event.to_string().as_bytes()) {
            Some(PromptPoint::Asked { call, .. } | PromptPoint::Finished { call }) => call,
            None => panic!("{event}"),
        }
    };
    assert_eq!(call("asked", "per_1"), call("answered", "per_1"));
    assert_ne!(call("asked", "per_1"), call("answered", "per_2"));
    for (running, point) in [(true, Point::AfterTool), (false, Point::TurnEnd)] {
        let event = json!({ "event": "answered", "id": "per_1", "running": running });
        assert_eq!(read(&event).unwrap().point, point);
    }
}
