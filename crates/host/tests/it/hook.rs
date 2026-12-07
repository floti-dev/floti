//! `floti hook`, the built binary, against a launch folder: each decision,
//! each status it writes and each way it fails closed, in Floti's own event
//! format, which stands in for an agent's, and in Claude Code's. Then a host
//! whose backend's rules the hook decides: the rules are in the launch folder
//! before the agent starts and on no command line, and the record the hook
//! writes is the session's status and conversation.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use floti_host::agent::launch_folder::{HookState, HookStatus, STATUS_FILE, read_status};
use floti_host::agent::rules::{
    Action, Decision, LaunchRules, RULES_FILE, RuleSet, SessionFolders,
};
use floti_host::agent::{AgentBackend, ToolRules};
use floti_host::fake_agent;
use floti_host::platform::path_style::{Native as NativePaths, PathSpelling};
use floti_host::server::HostConfig;
use floti_host::session::{BlockedKind, LAUNCH_DIR_ENV};
use floti_host::testkit::{
    PATIENCE, RunningHost, TestClient, TestDirs, eventually, path_without_claude,
};
use floti_protocol::Message;
use floti_protocol::channel::from_payload;
use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{
    SessionActivity, SessionActivityState, SessionStart, SessionsOverview, StartSessionRequest,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const RULES: &str = "allow: command(git status *), read(**)\n\
                     ask: command(git push *)\n\
                     deny: command(rm *), write(.env*)";

/// A launch folder, with a space in its path, holding `rules` in `mode`.
fn launch_folder(dirs: &TestDirs, mode: PermissionMode) -> PathBuf {
    let folder = dirs.folder("launches/launch one");
    let working = dirs.folder("my app");
    let rules = LaunchRules {
        mode,
        folders: SessionFolders::new(
            NativePaths.style(),
            working.to_str().unwrap(),
            Vec::new(),
            dirs.root().to_str().unwrap(),
        )
        .unwrap(),
        rules: RuleSet::parse(RULES).unwrap(),
    };
    std::fs::write(folder.join(RULES_FILE), rules.to_json()).unwrap();
    folder
}

/// What `floti hook <format>` printed and exited with, given `event` on its
/// input and `folder` in `FLOTI_LAUNCH_DIR`.
fn hook(format: &str, folder: Option<&Path>, event: &[u8]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_floti"));
    command
        .args(["hook", format])
        .env("PATH", path_without_claude())
        .env_remove(LAUNCH_DIR_ENV)
        .env_remove("CLAUDE_PID")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(folder) = folder {
        command.env(LAUNCH_DIR_ENV, folder);
    }
    let mut child = command.spawn().expect("run floti hook");
    child.stdin.take().unwrap().write_all(event).unwrap();
    let output = child.wait_with_output().unwrap();
    (
        String::from_utf8(output.stdout).unwrap(),
        output.status.code().expect("it exited"),
    )
}

fn answer(word: &str) -> String {
    format!("{{\"answer\":\"{word}\"}}\n")
}

fn command_event(line: &str) -> Vec<u8> {
    json!({ "event": "tool", "conversation": "c-1",
            "tool": { "kind": "command", "line": line, "shell": "posix" } })
    .to_string()
    .into_bytes()
}

fn leftovers(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

#[test]
fn it_answers_allow_ask_deny_or_nothing_from_the_rules_and_the_mode() {
    use PermissionMode::{Auto, DontAsk, Manual};
    let cases = [
        (Manual, "git status", answer("allow")),
        (Manual, "git push origin main", answer("ask")),
        (Manual, "rm -rf build", answer("deny")),
        (Manual, "make", answer("ask")),
        (DontAsk, "make", answer("deny")),
        (DontAsk, "git push", answer("deny")),
        (Auto, "make", String::new()),
        (Auto, "rm x", answer("deny")),
    ];
    for (mode, line, expected) in cases {
        let dirs = TestDirs::new();
        let folder = launch_folder(&dirs, mode);
        let (printed, code) = hook("floti", Some(&folder), &command_event(line));
        assert_eq!(printed, expected, "{mode:?} {line}");
        assert_eq!(code, 0);
        assert_eq!(read_status(&folder).unwrap().state, HookState::Working);
    }
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, Manual);
    let bookkeeping = br#"{"event":"tool","tool":{"kind":"bookkeeping"}}"#;
    assert_eq!(
        hook("floti", Some(&folder), bookkeeping),
        (String::new(), 0)
    );
}

#[test]
fn it_writes_the_status_at_each_point_whole_with_the_conversation_and_the_agents_process() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let cases = [
        (json!({"event": "start"}), HookState::Idle),
        (json!({"event": "prompt"}), HookState::Working),
        (
            json!({"event": "tool", "tool": {"kind": "read", "path": "a.md"}}),
            HookState::Working,
        ),
        (
            json!({"event": "blocked", "blocked": "permission"}),
            HookState::Blocked(BlockedKind::Permission),
        ),
        (json!({"event": "after-tool"}), HookState::Working),
        (
            json!({"event": "blocked", "blocked": "question"}),
            HookState::Blocked(BlockedKind::Question),
        ),
        (
            json!({"event": "blocked", "blocked": "auth"}),
            HookState::Blocked(BlockedKind::Auth),
        ),
        (json!({"event": "turn-end"}), HookState::Idle),
        (
            json!({"event": "error", "message": "rate limited"}),
            HookState::Error(Some("rate limited".into())),
        ),
    ];
    for (n, (mut event, state)) in cases.into_iter().enumerate() {
        let conversation = format!("c-{n}");
        event["conversation"] = json!(conversation);
        event["pid"] = json!(4068);
        hook("floti", Some(&folder), event.to_string().as_bytes());
        let status = read_status(&folder).expect("a status it wrote");
        assert_eq!(status.state, state, "{event}");
        assert_eq!(
            status.conversation_id.as_deref(),
            Some(conversation.as_str())
        );
        assert_eq!(status.agent_pid, Some(4068));
        assert!(status.at_ms > 1_700_000_000_000, "{status:?}");
        assert!(leftovers(&folder).is_empty(), "{:?}", leftovers(&folder));
    }
    // An event that says nothing about the session leaves the last status.
    hook(
        "floti",
        Some(&folder),
        br#"{"event":"other","conversation":"c-x"}"#,
    );
    let status = read_status(&folder).unwrap();
    assert_eq!(status.state, HookState::Error(Some("rate limited".into())));
}

#[test]
fn it_fails_closed_ask_or_deny_in_dont_ask_and_never_allows() {
    let dirs = TestDirs::new();
    let event = command_event("git status");

    // No launch folder named: no rules, and nowhere to write a status.
    assert_eq!(hook("floti", None, &event), (answer("ask"), 0));

    // A launch folder with no rules in it.
    let empty = dirs.folder("launches/no rules");
    assert_eq!(hook("floti", Some(&empty), &event), (answer("ask"), 0));
    assert_eq!(read_status(&empty).unwrap().state, HookState::Working);

    // Rules that do not parse: deny where the mode they name is Don't ask.
    for (mode, word) in [
        (PermissionMode::BypassPermissions, "ask"),
        (PermissionMode::DontAsk, "deny"),
    ] {
        let folder = launch_folder(&dirs, mode);
        let text = std::fs::read_to_string(folder.join(RULES_FILE)).unwrap();
        std::fs::write(
            folder.join(RULES_FILE),
            text.replace("command(rm *)", "frobnicate(x)"),
        )
        .unwrap();
        assert_eq!(
            hook("floti", Some(&folder), &event),
            (answer(word), 0),
            "{mode:?}"
        );
    }

    // An event it does not understand writes no status.
    for mode in [PermissionMode::BypassPermissions, PermissionMode::DontAsk] {
        let folder = launch_folder(&dirs, mode);
        let _ = std::fs::remove_file(folder.join(STATUS_FILE));
        let word = if mode == PermissionMode::DontAsk {
            "deny"
        } else {
            "ask"
        };
        for event in [
            &b"not an event"[..],
            br#"{"event":"tool"}"#,
            br#"{"event":"launch"}"#,
            b"",
        ] {
            assert_eq!(
                hook("floti", Some(&folder), event),
                (answer(word), 0),
                "{mode:?} {}",
                String::from_utf8_lossy(event)
            );
        }
        assert!(read_status(&folder).is_none());
    }

    // A format it does not have is refused with nothing printed.
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let (printed, code) = hook("no-such-agent", Some(&folder), &event);
    assert_eq!((printed.as_str(), code), ("", 1));
}

#[test]
fn it_reads_and_answers_claude_codes_events_as_claude_code_sent_them() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let pre_tool = |command: &str| {
        json!({
            "session_id": "2490018d-ac55-46bd-8089-267e5f3a8577",
            "cwd": dirs.folder("my app"),
            "permission_mode": "default",
            "hook_event_name": "PreToolUse",
            "tool_name": "Bash",
            "tool_input": { "command": command, "description": "Run it" },
            "tool_use_id": "toolu_013BEHdJRZSBThkvu2kgNirX"
        })
        .to_string()
    };
    for (command, decision) in [
        ("git status", "allow"),
        ("git push", "ask"),
        ("rm -rf x", "deny"),
    ] {
        let (printed, code) = hook("claude-code", Some(&folder), pre_tool(command).as_bytes());
        assert_eq!(code, 0);
        let output: Value = serde_json::from_str(&printed).unwrap();
        assert_eq!(output["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert_eq!(
            output["hookSpecificOutput"]["permissionDecision"], decision,
            "{command}"
        );
    }
    let todo = json!({"session_id": "s", "hook_event_name": "PreToolUse",
                      "tool_name": "TodoWrite", "tool_input": {"todos": []}});
    assert_eq!(
        hook("claude-code", Some(&folder), todo.to_string().as_bytes()),
        (String::new(), 0)
    );
    let blocked = json!({"session_id": "s-2", "hook_event_name": "PermissionRequest",
                         "tool_name": "Bash", "tool_input": {"command": "make"}});
    assert_eq!(
        hook("claude-code", Some(&folder), blocked.to_string().as_bytes()),
        (String::new(), 0)
    );
    let status = read_status(&folder).unwrap();
    assert_eq!(status.state, HookState::Blocked(BlockedKind::Permission));
    assert_eq!(status.conversation_id.as_deref(), Some("s-2"));
    let stop = json!({"session_id": "s-2", "hook_event_name": "Stop", "stop_hook_active": false});
    assert_eq!(
        hook("claude-code", Some(&folder), stop.to_string().as_bytes()),
        (String::new(), 0)
    );
    assert_eq!(read_status(&folder).unwrap().state, HookState::Idle);
}

// A host whose backend's rules the hook decides.

/// The next event or snapshot on `subscription` that `wanted` accepts.
async fn next_on<T: DeserializeOwned + std::fmt::Debug>(
    client: &mut TestClient,
    subscription: u64,
    wanted: impl Fn(&T) -> bool,
) -> T {
    let deadline = std::time::Instant::now() + PATIENCE;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let payload = match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == subscription => event.payload,
            Some(Message::Snapshot(snapshot)) if snapshot.subscription == subscription => {
                snapshot.state
            }
            Some(_) => continue,
            None => panic!("nothing wanted on subscription {subscription}; saw {seen:#?}"),
        };
        let value: T = from_payload(&payload).expect("decode a publication");
        if wanted(&value) {
            return value;
        }
        seen.push(value);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_writes_the_rules_before_the_agent_starts_and_reads_the_hooks_record_as_its_status()
{
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let backend = agent.backend(Vec::<String>::new()).with_hook();
    let host = RunningHost::start(HostConfig {
        run: Default::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(backend) as Arc<dyn AgentBackend>],
        inherited_env: std::env::vars_os()
            .filter(|(name, _)| !name.eq_ignore_ascii_case(LAUNCH_DIR_ENV))
            .collect(),
    });
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_on(8, "session:activity").await;
    let project = dirs.folder("a project");
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            cwd: project.to_str().unwrap().to_owned(),
            cols: 80,
            rows: 24,
            permission_mode: Some(PermissionMode::DontAsk),
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    let id = session.id;

    // The agent was started with its launch folder named, the rules already
    // in it, and no rule on its command line.
    let record = eventually("the agent recording its start", || {
        agent.records().into_iter().next()
    })
    .await;
    let pid = record.pid;
    let folder = PathBuf::from(
        record
            .env
            .get(LAUNCH_DIR_ENV)
            .expect("the launch folder is named to the agent"),
    );
    let rules =
        LaunchRules::from_json(&std::fs::read_to_string(folder.join(RULES_FILE)).unwrap()).unwrap();
    assert_eq!(rules.mode, PermissionMode::DontAsk);
    assert_eq!(rules.folders.working(), project.to_str().unwrap());
    // Nothing the agent is allowed reaches its own launch folder.
    assert_eq!(
        rules.decide(&Action::Write {
            path: folder.join(RULES_FILE).to_str().unwrap().to_owned()
        }),
        Decision::Deny
    );
    let hook_arg = record
        .argv
        .iter()
        .find_map(|arg| arg.strip_prefix("--fake-hook="))
        .expect("the hook was given");
    assert!(hook_arg.ends_with(" hook floti"), "{hook_arg}");
    assert!(
        record
            .argv
            .iter()
            .all(|arg| !arg.contains("dontAsk") && !arg.contains("rules.json")),
        "{:?}",
        record.argv
    );

    // What the hook writes, run as the agent runs it, is the session's
    // status and conversation.
    let blocked = json!({"event": "blocked", "blocked": "permission",
                         "conversation": "c-hooked", "pid": pid});
    hook("floti", Some(&folder), blocked.to_string().as_bytes());
    let states: Vec<SessionActivityState> =
        next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
            states
                .iter()
                .any(|state| state.id == id && state.activity == Some(SessionActivity::Waiting))
        })
        .await;
    let state = states.iter().find(|state| state.id == id).unwrap();
    assert_eq!(state.waiting_for.as_deref(), Some("permission prompt"));
    assert_eq!(state.conversation_id.as_deref(), Some("c-hooked"));
    // The listing the same pass made, as a client subscribing now is given it.
    let overview: SessionsOverview = match client.subscribe_on(9, "sessions:overview").await {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("no snapshot: {other:?}"),
    };
    let listed = overview
        .sessions
        .iter()
        .find(|listed| listed.host_session_id == Some(id))
        .unwrap();
    assert!(listed.registered);
    assert_eq!(listed.conversation_id.as_deref(), Some("c-hooked"));

    let turn_end = json!({"event": "turn-end", "conversation": "c-hooked", "pid": pid});
    hook("floti", Some(&folder), turn_end.to_string().as_bytes());
    next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        states
            .iter()
            .any(|state| state.id == id && state.activity == Some(SessionActivity::Idle))
    })
    .await;

    // A record whose agent has gone says nothing.
    let mut gone = Command::new(env!("CARGO_BIN_EXE_floti"))
        .arg("--version")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let gone_pid = gone.id();
    gone.wait().unwrap();
    let stale = HookStatus {
        state: HookState::Working,
        conversation_id: Some("c-hooked".into()),
        agent_pid: Some(gone_pid),
        at_ms: 1,
    };
    floti_host::agent::launch_folder::write_status(&folder, &stale).unwrap();
    next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        states
            .iter()
            .any(|state| state.id == id && state.activity.is_none())
    })
    .await;

    host.stop(HostStopReason::Stop).await;
}

#[test]
fn a_backend_whose_rules_the_hook_decides_takes_every_rule_floti_reads_and_runs_children_in_dont_ask()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let hooked = agent.backend(Vec::<String>::new()).with_hook();
    let rules = |mode: Option<PermissionMode>, allowed: &[&str], disallowed: &[&str]| ToolRules {
        permission_mode: mode,
        allowed_tools: allowed.iter().map(|rule| (*rule).to_owned()).collect(),
        disallowed_tools: disallowed.iter().map(|rule| (*rule).to_owned()).collect(),
    };
    for mode in [
        None,
        Some(PermissionMode::Manual),
        Some(PermissionMode::DontAsk),
        Some(PermissionMode::BypassPermissions),
    ] {
        hooked
            .check_rules(&rules(
                mode,
                &["Bash(git status:*)", "read(**)"],
                &["write(.env*)", "mcp__floti-agents__agents_stop"],
            ))
            .unwrap_or_else(|err| panic!("{mode:?}: {err}"));
    }
    // Auto is the agent's own judge, which this one has none of.
    let refused = hooked
        .check_rules(&rules(Some(PermissionMode::Auto), &[], &[]))
        .unwrap_err()
        .to_string();
    assert!(refused.contains("fake-agent"), "{refused}");
    let refused = hooked
        .check_rules(&rules(None, &[], &["frobnicate(x)"]))
        .unwrap_err()
        .to_string();
    assert!(refused.contains("frobnicate(x)"), "{refused}");

    // A child that names no mode runs on its rules, refusing the rest.
    assert_eq!(hooked.unattended_mode(), Some(PermissionMode::DontAsk));
    // Without the hook the backend has no mode of its own to run one in.
    assert_eq!(agent.backend(Vec::<String>::new()).unattended_mode(), None);
}
