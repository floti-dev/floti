//! `floti hook`, the built binary, against a launch folder: each decision,
//! each status it writes and each way it fails closed, in Floti's own event
//! format, which stands in for an agent's, and in Claude Code's. Then a host
//! whose backend's status the hook reports: the record names the session's
//! conversation, and one whose agent has gone says nothing.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::agent::launch_folder::{
    HookState, HookStatus, STATUS_FILE, read_context, read_status,
};
use floti_host::agent::rules::{LaunchRules, RULES_FILE, RuleSet, SessionFolders};
use floti_host::platform::path_style::{Native as NativePaths, PathSpelling};
use floti_host::server::HostConfig;
use floti_host::session::{BlockedKind, LAUNCH_DIR_ENV};
use floti_host::testkit::{
    OtherAgent, PATIENCE, RunningHost, TestClient, TestDirs, eventually, path_without_agents,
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
        .env("PATH", path_without_agents())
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

/// A Floti-format reply with a refusal's reason taken out, so it compares
/// with [`answer`]; the reason, when there was one, beside it.
fn split_reason((printed, code): (String, i32)) -> ((String, i32), Option<String>) {
    let Ok(mut output) = serde_json::from_str::<Value>(&printed) else {
        return ((printed, code), None);
    };
    let reason = output
        .as_object_mut()
        .and_then(|output| output.remove("reason"))
        .and_then(|reason| reason.as_str().map(str::to_owned));
    ((format!("{output}\n"), code), reason)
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
        let ((printed, code), reason) =
            split_reason(hook("floti", Some(&folder), &command_event(line)));
        assert_eq!(printed, expected, "{mode:?} {line}");
        assert_eq!(code, 0);
        // A refusal says why; nothing else carries a reason.
        assert_eq!(
            reason.is_some(),
            expected == answer("deny"),
            "{mode:?} {line}"
        );
        if (mode, line) == (Manual, "rm -rf build") {
            assert_eq!(
                reason.as_deref(),
                Some("Floti refused it: rm -rf build matches this session's rule command(rm *).")
            );
        }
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
            split_reason(hook("floti", Some(&folder), &event)).0,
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
                split_reason(hook("floti", Some(&folder), event)).0,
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
    let stop = json!({"session_id": "s-2", "hook_event_name": "Stop", "stop_hook_active": false,
                      "model": "claude-opus-5-6",
                      "context_window": {"context_window_size": 1_000_000}});
    assert_eq!(
        hook("claude-code", Some(&folder), stop.to_string().as_bytes()),
        (String::new(), 0)
    );
    assert_eq!(read_status(&folder).unwrap().state, HookState::Idle);
    assert_eq!(
        read_context(&folder).unwrap().window,
        Some(("claude-opus-5-6".to_owned(), 1_000_000))
    );
}

/// A process a test started, ended and reaped when the test lets go of it, so
/// a failed test leaves none running.
struct Running(Child);

impl Running {
    fn end(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }

    fn input(&mut self) -> ChildStdin {
        self.0.stdin.take().unwrap()
    }

    /// What was printed to the end of the output, which comes when every
    /// process holding it has ended: the hook, under a shell too.
    fn printed(&mut self) -> Vec<u8> {
        let mut output = self.0.stdout.take().unwrap();
        in_time("the hook", move || {
            let mut printed = Vec::new();
            output.read_to_end(&mut printed).unwrap();
            printed
        })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // One already ended refuses both.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A process that stands in for an agent and runs until it is ended.
fn agent() -> Running {
    Running(
        Command::new(floti_host::testkit::node())
            .args(["-e", "process.stdin.resume()"])
            .stdin(Stdio::piped())
            .spawn()
            .expect("run node"),
    )
}

/// What `act` answers, which must come within [`PATIENCE`].
fn in_time<T: Send + 'static>(what: &str, act: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(act()));
    answered
        .recv_timeout(PATIENCE)
        .unwrap_or_else(|_| panic!("{what} did not finish"))
}

fn write_in_time(mut input: ChildStdin, bytes: Vec<u8>) -> ChildStdin {
    in_time("writing the hook's input", move || {
        input.write_all(&bytes).unwrap();
        input
    })
}

/// Far more than a pipe holds, so that writing it returns only once the hook
/// is reading, which it does after it has looked up whom to watch.
fn more_than_a_pipe_holds() -> Vec<u8> {
    vec![b' '; 1 << 20]
}

/// `command` given the launch folder and the agent its environment names,
/// with its input and output held by the test.
fn start_for(mut command: Command, folder: &Path, agent: Option<&Running>) -> Running {
    command
        .env("PATH", path_without_agents())
        .env(LAUNCH_DIR_ENV, folder)
        .env_remove("CLAUDE_PID")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    if let Some(agent) = agent {
        command.env("CLAUDE_PID", agent.0.id().to_string());
    }
    Running(command.spawn().expect("run floti hook"))
}

/// `floti hook claude-code` for the agent `agent`, started by the test.
fn hook_of(folder: &Path, agent: &Running) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_floti"));
    command.args(["hook", "claude-code"]);
    start_for(command, folder, Some(agent))
}

/// The system's shell running `floti hook <format>`, as its parent.
fn shell_of_hook(
    dirs: &TestDirs,
    folder: &Path,
    format: &str,
    agent: Option<&Running>,
) -> Running {
    use floti_host::agent::HookCommand;
    use floti_host::agent::antigravity::hook_line;
    use floti_host::platform::command_shell::{CommandShell, Native as NativeShell};
    use floti_host::platform::launcher::{Native as NativeLauncher, ProgramLauncher};

    let format = floti_host::agent::hook::format(format).unwrap();
    let hook = HookCommand::new(env!("CARGO_BIN_EXE_floti"), format);
    // With a command after it, the shell stays as the hook's parent rather
    // than becoming it.
    let line = format!("{} && exit 0", hook_line(&hook, &NativeShell));
    let run = NativeShell.system_run(&dirs.user_env(), &line);
    let mut command = Command::new(&run.program);
    command.args(&run.args);
    NativeLauncher.append_as_written(&mut command, &run.as_written);
    start_for(command, folder, agent)
}

/// Runs a hook that names no agent, ends its shell and returns once it has
/// given its input up. A hook that watched a process which had ended before
/// this call would have given up by then too.
fn give_up_after_the_shell_ends(dirs: &TestDirs, folder: &Path) {
    let mut shell = shell_of_hook(dirs, folder, "floti", None);
    let input = write_in_time(shell.input(), command_event("git status"));
    let input = write_in_time(input, more_than_a_pipe_holds());
    shell.end();
    assert_eq!(shell.printed(), answer("ask").into_bytes());
    drop(input);
}

fn allowed_event(dirs: &TestDirs) -> Vec<u8> {
    json!({ "session_id": "c-1", "cwd": dirs.folder("my app"),
            "hook_event_name": "PreToolUse", "tool_name": "Bash",
            "tool_input": { "command": "git status" } })
    .to_string()
    .into_bytes()
}

fn decision(printed: &[u8]) -> String {
    let output: Value = serde_json::from_slice(printed).unwrap();
    output["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_hook_whose_agent_has_ended_stops_waiting_for_its_input_and_does_not_allow() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let mut agent = agent();
    let mut hook = hook_of(&folder, &agent);
    // A whole event the rules allow, of which the hook cannot know it is
    // whole: the input never ends.
    let input = write_in_time(hook.input(), allowed_event(&dirs));
    let input = write_in_time(input, more_than_a_pipe_holds());
    agent.end();
    assert_eq!(decision(&hook.printed()), "ask");
    assert_eq!(hook.0.wait().unwrap().code(), Some(0));
    assert!(read_status(&folder).is_none());
    drop(input);
}

#[test]
fn a_hook_with_no_agent_named_stops_waiting_for_its_input_when_its_shell_ends() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    give_up_after_the_shell_ends(&dirs, &folder);
}

#[test]
fn while_the_named_agent_runs_the_end_of_the_hooks_shell_does_not_end_its_read() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let agent = agent();
    let mut shell = shell_of_hook(&dirs, &folder, "claude-code", Some(&agent));
    let input = write_in_time(shell.input(), more_than_a_pipe_holds());
    shell.end();
    give_up_after_the_shell_ends(&dirs, &folder);
    drop(write_in_time(input, allowed_event(&dirs)));
    assert_eq!(decision(&shell.printed()), "allow");
}

#[test]
fn a_named_agent_that_had_already_ended_does_not_end_the_read() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let mut agent = agent();
    // Still held, so its id is not another process's yet.
    agent.end();
    let mut hook = hook_of(&folder, &agent);
    let input = write_in_time(hook.input(), more_than_a_pipe_holds());
    give_up_after_the_shell_ends(&dirs, &folder);
    drop(write_in_time(input, allowed_event(&dirs)));
    assert_eq!(decision(&hook.printed()), "allow");
}

/// `floti hook claude-code` given `event`, once `break_pipes` closed what it
/// likes of the child's output.
fn hook_with_broken_pipes(
    folder: &Path,
    event: &[u8],
    break_pipes: impl FnOnce(&mut Child),
) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_floti"))
        .args(["hook", "claude-code"])
        .env("PATH", path_without_agents())
        .env(LAUNCH_DIR_ENV, folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run floti hook");
    // It writes nothing before its input has ended.
    break_pipes(&mut child);
    child.stdin.take().unwrap().write_all(event).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn it_refuses_when_nobody_can_read_its_answer_and_answers_when_nobody_hears_its_problem() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let denied = json!({ "session_id": "c-1", "cwd": dirs.folder("my app"),
                         "hook_event_name": "PreToolUse", "tool_name": "Bash",
                         "tool_input": { "command": "rm -rf build" } });
    let unread = hook_with_broken_pipes(&folder, denied.to_string().as_bytes(), |child| {
        drop(child.stdout.take());
    });
    assert_eq!(unread.status.code(), Some(2));
    let said = String::from_utf8(unread.stderr).unwrap();
    assert!(said.contains("could not write its answer"), "{said}");

    let unheard = hook_with_broken_pipes(&folder, b"no event", |child| {
        drop(child.stderr.take());
    });
    assert_eq!(unheard.status.code(), Some(0));
    let answered: Value = serde_json::from_slice(&unheard.stdout).unwrap();
    assert_eq!(answered["hookSpecificOutput"]["permissionDecision"], "ask");
}

#[test]
fn it_reads_and_answers_codexs_events_as_codex_sent_them() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let cwd = dirs.folder("my app");
    let event = |name: &str, command: &str| {
        json!({
            "session_id": "0190aaaa-0000-7000-8000-000000000002",
            "turn_id": "0190aaaa-0000-7000-8000-0000000000a1",
            "transcript_path": "rollout.jsonl",
            "cwd": cwd,
            "hook_event_name": name,
            "model": "gpt-6-luna",
            "permission_mode": "default",
            "tool_name": "Bash",
            "tool_input": { "command": command },
        })
        .to_string()
    };
    let start = json!({"session_id": "0190aaaa-0000", "cwd": cwd,
                       "hook_event_name": "SessionStart", "source": "startup"});
    assert_eq!(
        hook("codex", Some(&folder), start.to_string().as_bytes()),
        (String::new(), 0)
    );
    let status = read_status(&folder).unwrap();
    assert_eq!(status.state, HookState::Idle);
    assert_eq!(status.conversation_id.as_deref(), Some("0190aaaa-0000"));

    // Before a tool only a refusal is printed: Codex takes no other answer.
    let (printed, code) = hook(
        "codex",
        Some(&folder),
        event("PreToolUse", "rm -rf x").as_bytes(),
    );
    assert_eq!(code, 0);
    let output: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(output["hookSpecificOutput"]["permissionDecision"], "deny");
    for command in ["git status", "git push", "make"] {
        assert_eq!(
            hook(
                "codex",
                Some(&folder),
                event("PreToolUse", command).as_bytes()
            ),
            (String::new(), 0),
            "{command}"
        );
    }

    // At a permission request the rules' allow and deny are printed; what
    // they ask about or do not name is left to Codex's prompt.
    for (command, behavior) in [("git status", "allow"), ("rm -rf x", "deny")] {
        let (printed, code) = hook(
            "codex",
            Some(&folder),
            event("PermissionRequest", command).as_bytes(),
        );
        assert_eq!(code, 0);
        let output: Value = serde_json::from_str(&printed).unwrap();
        assert_eq!(
            output["hookSpecificOutput"]["decision"]["behavior"], behavior,
            "{command}"
        );
        assert_eq!(read_status(&folder).unwrap().state, HookState::Working);
    }
    for command in ["git push", "make"] {
        assert_eq!(
            hook(
                "codex",
                Some(&folder),
                event("PermissionRequest", command).as_bytes()
            ),
            (String::new(), 0),
            "{command}"
        );
        assert_eq!(
            read_status(&folder).unwrap().state,
            HookState::Blocked(BlockedKind::Permission)
        );
    }
    // What it cannot decide it refuses, since Codex goes ahead on anything
    // else: an event it cannot read with exit 2, a tool call whose rules it
    // cannot read with a deny.
    assert_eq!(
        hook("codex", Some(&folder), b"not json"),
        (String::new(), 2),
        "an event it cannot read in Ask"
    );
    let no_rules = dirs.folder("launches/no rules");
    for name in ["PreToolUse", "PermissionRequest"] {
        let (printed, code) = hook(
            "codex",
            Some(&no_rules),
            event(name, "git status").as_bytes(),
        );
        assert_eq!(code, 0);
        let output: Value = serde_json::from_str(&printed).unwrap();
        let refused = &output["hookSpecificOutput"];
        assert!(
            refused["permissionDecision"] == "deny" || refused["decision"]["behavior"] == "deny",
            "{name}: {printed}"
        );
    }
    let (printed, code) = hook("codex", None, event("PreToolUse", "git status").as_bytes());
    assert_eq!(code, 0);
    assert!(
        printed.contains("\"deny\""),
        "with no launch folder: {printed}"
    );
}

/// The hook as a Codex launch gives it, its command line read back from the
/// TOML value, run by the user's kind of shell from a floti whose folder
/// and a launch folder whose path hold spaces, `&`, `'` and parentheses:
/// it runs, and writes its status where the launch folder says.
#[test]
fn codexs_hook_command_line_runs_from_paths_holding_spaces_ampersands_and_quotes() {
    use floti_host::agent::HookCommand;
    use floti_host::agent::codex::{hook::CodexFormat, hook_args};
    use floti_host::platform::command_shell::{CommandShell, Native as NativeShell};
    use floti_host::platform::launcher::{Native as NativeLauncher, ProgramLauncher};

    let dirs = TestDirs::new();
    let odd = dirs.folder("floti & it's (here)");
    let floti = odd.join(Path::new(env!("CARGO_BIN_EXE_floti")).file_name().unwrap());
    if std::fs::hard_link(env!("CARGO_BIN_EXE_floti"), &floti).is_err() {
        std::fs::copy(env!("CARGO_BIN_EXE_floti"), &floti).unwrap();
    }
    let folder = dirs.folder("launches/a & b 'c' (d)");
    std::fs::write(
        folder.join(RULES_FILE),
        std::fs::read(launch_folder(&dirs, PermissionMode::Manual).join(RULES_FILE)).unwrap(),
    )
    .unwrap();

    let args: Vec<String> = hook_args(&HookCommand::new(&floti, &CodexFormat), &NativeShell)
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let value = args[1].split_once('=').unwrap().1;
    let table: toml::Table = format!("v = {value}").parse().unwrap();
    let line = table["v"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_owned();

    let shell = NativeShell.run_line(
        &dirs.user_env(),
        &|name| NativeLauncher.find(std::ffi::OsStr::new(name)),
        &line,
    );
    let mut command = Command::new(&shell.program);
    command
        .args(&shell.args)
        .env("PATH", path_without_agents())
        .env(LAUNCH_DIR_ENV, &folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("run the shell");
    let start = json!({"session_id": "c-odd", "hook_event_name": "SessionStart"});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(start.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{line}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let status = read_status(&folder).expect("the hook wrote its status");
    assert_eq!(status.conversation_id.as_deref(), Some("c-odd"));
    assert_eq!(status.state, HookState::Idle);
}

#[test]
fn it_reads_and_answers_antigravitys_events_as_agy_sent_them() {
    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let cwd = dirs.folder("my app");
    let event = |name: &str, command: &str| {
        json!({
            "conversationId": "0e8a-sub",
            "rootConversationId": "0e8a-root",
            "cwd": cwd,
            "hookEventName": name,
            "lastUserInput": "go",
            "modelName": "gemini-fake-low",
            "stepIdx": 1,
            "toolCall": { "id": "call_1", "name": "run_command",
                          "args": { "CommandLine": command, "WaitMsBeforeAsync": 5000 } },
            "workspacePaths": [cwd],
        })
        .to_string()
    };
    // Its first prompt starts it, naming the root conversation; nothing is
    // printed but before a tool.
    for name in ["SessionStart", "PreInvocation"] {
        assert_eq!(
            hook("antigravity", Some(&folder), event(name, "").as_bytes()),
            (String::new(), 0),
            "{name}"
        );
    }
    let status = read_status(&folder).unwrap();
    assert_eq!(status.state, HookState::Working);
    assert_eq!(status.conversation_id.as_deref(), Some("0e8a-root"));

    // Before a tool every answer is printed in agy's own words.
    for (command, decision) in [
        ("git status", "auto_approve"),
        ("git push origin", "force_ask"),
        ("make", "force_ask"),
        ("rm -rf x", "deny"),
    ] {
        let (printed, code) = hook(
            "antigravity",
            Some(&folder),
            event("PreToolUse", command).as_bytes(),
        );
        assert_eq!(code, 0, "{command}");
        let output: Value = serde_json::from_str(&printed).unwrap();
        assert_eq!(output["decision"], decision, "{command}");
    }
    assert_eq!(
        hook("antigravity", Some(&folder), event("Stop", "").as_bytes()),
        (String::new(), 0)
    );
    assert_eq!(read_status(&folder).unwrap().state, HookState::Idle);

    // What it cannot decide it asks about, never allows, and always with
    // exit 0, since agy reads no answer from any other exit.
    let asked =
        |printed: &str| serde_json::from_str::<Value>(printed).unwrap()["decision"] == "force_ask";
    let (printed, code) = hook("antigravity", Some(&folder), b"not json");
    assert!(
        code == 0 && asked(&printed),
        "an event it cannot read: {printed}"
    );
    let no_rules = dirs.folder("launches/no rules");
    let (printed, code) = hook(
        "antigravity",
        Some(&no_rules),
        event("PreToolUse", "git status").as_bytes(),
    );
    assert!(code == 0 && asked(&printed), "no rules: {printed}");
    let (printed, code) = hook(
        "antigravity",
        None,
        event("PreToolUse", "git status").as_bytes(),
    );
    assert!(code == 0 && asked(&printed), "no launch folder: {printed}");
}

/// The hook as an Antigravity launch writes it in `hooks.json`, run the way
/// agy runs it, by the system's command processor (`cmd.exe /s /c` on
/// Windows, `sh -c` elsewhere), from a floti whose folder and a launch
/// folder whose path hold spaces, `&`, `%`, `^`, `!`, `'` and parentheses:
/// it runs, and writes its status where the launch folder says.
#[test]
fn antigravitys_hook_command_line_runs_through_the_system_shell_from_odd_paths() {
    use floti_host::agent::HookCommand;
    use floti_host::agent::antigravity::{hook::AntigravityFormat, hook_line};
    use floti_host::platform::command_shell::{CommandShell, Native as NativeShell};
    use floti_host::platform::launcher::{Native as NativeLauncher, ProgramLauncher};

    let dirs = TestDirs::new();
    let odd = dirs.folder("floti & 100% ^ it's (here)!");
    let floti = odd.join(Path::new(env!("CARGO_BIN_EXE_floti")).file_name().unwrap());
    if std::fs::hard_link(env!("CARGO_BIN_EXE_floti"), &floti).is_err() {
        std::fs::copy(env!("CARGO_BIN_EXE_floti"), &floti).unwrap();
    }
    let folder = dirs.folder("launches/a & b 'c' (d) 5%");
    std::fs::write(
        folder.join(RULES_FILE),
        std::fs::read(launch_folder(&dirs, PermissionMode::Manual).join(RULES_FILE)).unwrap(),
    )
    .unwrap();

    let line = hook_line(&HookCommand::new(&floti, &AntigravityFormat), &NativeShell);
    let run = NativeShell.system_run(&dirs.user_env(), &line);
    let mut command = Command::new(&run.program);
    command.args(&run.args);
    NativeLauncher.append_as_written(&mut command, &run.as_written);
    command
        .env("PATH", path_without_agents())
        .env(LAUNCH_DIR_ENV, &folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("run the system shell");
    let start = json!({"conversationId": "c-odd", "hookEventName": "SessionStart"});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(start.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{line}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let status = read_status(&folder).expect("the hook wrote its status");
    assert_eq!(status.conversation_id.as_deref(), Some("c-odd"));
}

/// Loads Floti's extension with a Pi that has only its API, starts a session
/// and puts two commands to it, then prints what each came to and what was
/// asked.
const PI_DRIVER: &str = r#"
import { pathToFileURL } from 'node:url'
const { default: floti } = await import(pathToFileURL(process.argv[2]).href)
const handlers = new Map()
floti({ on: (event, handler) => handlers.set(event, handler), registerMcpServer() {}, getCommands: () => [], getAllTools: () => [] })
const asked = []
const ctx = {
  cwd: process.cwd(),
  hasUI: true,
  sessionManager: { getSessionId: () => 'p-1', getSessionFile: () => '/sessions/p-1.jsonl' },
  ui: { confirm: async (title, message) => (asked.push(message), false), notify() {} }
}
const fire = (type, more) => handlers.get(type)({ type, ...more }, ctx)
fire('session_start')
const calls = []
for (const command of ['git status', 'rm -rf build', 'make']) {
  calls.push((await fire('tool_call', { toolName: 'bash', input: { command } })) ?? null)
}
fire('agent_settled')
await fire('session_shutdown')
console.log(JSON.stringify({ calls, asked, pid: process.pid }))
"#;

#[test]
fn flotis_pi_extension_runs_the_hook_from_a_launch_folder_and_does_what_it_answers() {
    use floti_host::agent::hook::HookCommand;
    use floti_host::agent::pi::{extension, hook::PiFormat};

    let dirs = TestDirs::new();
    let folder = launch_folder(&dirs, PermissionMode::Manual);
    let written = extension::write(&folder).unwrap();
    let driver = dirs.root().join("driver.mjs");
    std::fs::write(&driver, PI_DRIVER).unwrap();
    let command = HookCommand::new(env!("CARGO_BIN_EXE_floti"), &PiFormat);
    let output = Command::new(floti_host::testkit::node())
        .arg(&driver)
        .arg(&written)
        .current_dir(dirs.folder("my app"))
        .env(LAUNCH_DIR_ENV, &folder)
        .envs([extension::hook_env(&command)])
        .envs(extension::env(Some(PermissionMode::Manual), false, &[]))
        .output()
        .expect("run node");
    assert!(output.status.success(), "{output:?}");
    let said: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(said["calls"][0], Value::Null);
    assert_eq!(said["calls"][1]["block"], true);
    assert_eq!(
        said["calls"][1]["reason"],
        "Floti refused it: rm -rf build matches this session's rule command(rm *)."
    );
    assert_eq!(said["calls"][2]["block"], true);
    assert_eq!(said["asked"], json!(["make"]));

    let status = read_status(&folder).expect("a status");
    assert_eq!(status.state, HookState::Idle);
    assert_eq!(status.conversation_id.as_deref(), Some("p-1"));
    assert_eq!(
        status.conversation_file.as_deref(),
        Some("/sessions/p-1.jsonl")
    );
    assert_eq!(status.agent_pid.map(u64::from), said["pid"].as_u64());
}

/// A rule names a tool family as Floti does, whatever Pi makes of its name.
#[test]
fn a_rule_for_one_of_flotis_tools_holds_for_the_name_pi_gives_it() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("a launch");
    let rules = floti_host::agent::rules::RuleSet::parse(
        "allow: tool(floti-agents/*)\ndeny: mcp__floti-agents__agents_stop, tool(floti-plugin-my-notes/*)",
    )
    .unwrap();
    let folders = SessionFolders::new(
        NativePaths.style(),
        dirs.folder("my app").to_str().unwrap(),
        Vec::new(),
        dirs.root().to_str().unwrap(),
    )
    .unwrap();
    let rules = LaunchRules {
        mode: PermissionMode::DontAsk,
        folders,
        rules,
    };
    std::fs::write(folder.join(RULES_FILE), rules.to_json()).unwrap();
    for (tool, answered) in [
        ("mcp__floti_agents__agents_list", "allow"),
        ("mcp__floti-agents__agents_list", "allow"),
        ("mcp__floti_agents__agents_stop", "deny"),
        ("mcp__floti_plugin_my_notes__add", "deny"),
        ("mcp__floti_sessions__sessions_list", "deny"),
    ] {
        let event = json!({ "event": "tool_call", "toolName": tool, "input": {} });
        let (printed, _) = hook("pi", Some(&folder), event.to_string().as_bytes());
        let said: Value = serde_json::from_str(&printed).unwrap();
        assert_eq!(said["answer"], answered, "{tool}: {printed}");
    }
}

// A host whose backend's status the hook reports. That the rules are in
// the launch folder before the agent starts, and the status through a
// blocked prompt, are the contract's (`contract`), for every backend.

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
async fn the_hooks_record_names_the_sessions_conversation_in_the_listing_and_a_dead_agents_says_nothing()
 {
    let dirs = TestDirs::new();
    let agent = OtherAgent::new(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(HostConfig {
        run: Default::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(agent.backend()) as Arc<dyn AgentBackend>],
        inherited_env: std::env::vars_os()
            .filter(|(name, _)| !name.eq_ignore_ascii_case(LAUNCH_DIR_ENV))
            .collect(),
    });
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_on(8, "session:activity").await;
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            cwd: dirs.folder("a project").to_str().unwrap().to_owned(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    let id = session.id;

    // The agent ran its hook as it started: the session is idle, from the
    // hook's record.
    next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        states
            .iter()
            .any(|state| state.id == id && state.activity == Some(SessionActivity::Idle))
    })
    .await;
    let record = eventually("the agent recording its start", || {
        agent.records().into_iter().next()
    })
    .await;
    let folder = PathBuf::from(
        record
            .launch_dir
            .expect("the agent is told its launch folder"),
    );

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
    assert_eq!(
        listed.conversation_id.as_deref(),
        Some(record.conversation.as_str())
    );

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
        conversation_id: Some(record.conversation.clone()),
        conversation_file: None,
        agent_pid: Some(gone_pid),
        mode: None,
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
