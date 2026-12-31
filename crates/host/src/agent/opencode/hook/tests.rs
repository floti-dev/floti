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
        json!({ "answer": "ask" })
    );
    assert_eq!(said(Answer::Ask, None), json!({ "answer": "ask" }));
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
