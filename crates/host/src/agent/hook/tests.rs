use std::path::{Path, PathBuf};

use floti_protocol::channels::common::PermissionMode;
use serde_json::{Value, json};

use super::request::{PromptRequest, kept_requests};
use super::*;
use crate::agent::claude_code::hook::ClaudeCodeFormat;
use crate::agent::rules::{Decision, PathStyle, RuleSet, SessionFolders, Shell, WebAction};
use crate::agent::{AgentToolServer, Composition};
use crate::platform::path_style::{Native as NativePaths, PathSpelling};

fn rules(mode: PermissionMode, text: &str) -> Rules {
    Rules::Read(Box::new(LaunchRules {
        mode,
        folders: SessionFolders::new(
            PathStyle::Posix,
            "/work/my app",
            Vec::new(),
            "/home/some one",
        )
        .unwrap(),
        rules: RuleSet::parse(text).unwrap(),
    }))
}

fn no_env(_: &str) -> Option<String> {
    None
}

#[test]
fn an_ask_says_whether_a_rule_makes_it_whatever_else_the_mode_asks_about() {
    let answer = |mode, line: &str| {
        let Rules::Read(rules) = rules(mode, RULES) else {
            panic!("the rules read");
        };
        let action = Action::Command {
            line: line.into(),
            shell: Shell::Posix,
            cwd: None,
        };
        answer_for(mode, rules.judge(&action))
    };
    for (line, wanted) in [
        ("make", Answer::Ask),
        ("git status && make", Answer::Ask),
        ("git push origin", Answer::AskByRule),
        ("make && git push origin", Answer::AskByRule),
        ("git push origin && make", Answer::AskByRule),
    ] {
        assert_eq!(answer(PermissionMode::Manual, line), wanted, "{line}");
    }
}

/// What the hook does with `event` in Floti's format under `rules`.
fn floti(event: &Value, rules: Rules) -> Outcome {
    handle(
        &FlotiFormat,
        event.to_string().as_bytes(),
        || rules,
        &no_env,
        1_000,
    )
}

fn printed(outcome: &Outcome) -> String {
    String::from_utf8(outcome.reply.stdout.clone()).unwrap()
}

/// The answer a Floti-format reply gives, `""` for none.
fn answered(outcome: &Outcome) -> String {
    if outcome.reply.stdout.is_empty() {
        return String::new();
    }
    let output: Value = serde_json::from_slice(&outcome.reply.stdout).unwrap();
    output["answer"].as_str().unwrap().to_owned()
}

/// Why a Floti-format reply refused, `None` when it did not.
fn refusal(outcome: &Outcome) -> Option<String> {
    let output: Value = serde_json::from_slice(&outcome.reply.stdout).ok()?;
    output["reason"].as_str().map(str::to_owned)
}

fn command(line: &str) -> Value {
    json!({ "event": "tool", "conversation": "c-1", "pid": 42,
            "tool": { "kind": "command", "line": line, "shell": "posix", "cwd": "/work/my app" } })
}

const RULES: &str = "allow: command(git status *)\nask: command(git push *)\ndeny: command(rm *)";

#[test]
fn a_tool_is_answered_allow_ask_or_deny_by_the_rules_and_the_mode() {
    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan};
    let (allow, ask, deny) = ("allow", "ask", "deny");
    let cases = [
        (Manual, "git status", allow),
        (Manual, "git push origin", ask),
        (Manual, "rm -rf x", deny),
        (Manual, "make", ask),
        (Plan, "make", deny),
        (AcceptEdits, "make", ask),
        (BypassPermissions, "make", allow),
        (BypassPermissions, "rm x", deny),
        (BypassPermissions, "git push", ask),
        // Nothing prompts in Don't ask: an ask rule is refused too.
        (DontAsk, "make", deny),
        (DontAsk, "git push", deny),
        (DontAsk, "git status", allow),
        // Auto leaves what no rule names to the agent's judge: no answer.
        (Auto, "make", ""),
        (Auto, "rm x", deny),
        (Auto, "git status", allow),
        (Auto, "git push", ask),
    ];
    for (mode, line, answer) in cases {
        let outcome = floti(&command(line), rules(mode, RULES));
        assert_eq!(answered(&outcome), answer, "{mode:?} {line}");
        assert_eq!(
            refusal(&outcome).is_some(),
            answer == deny,
            "{mode:?} {line}"
        );
        assert_eq!(outcome.reply.code, 0);
        assert_eq!(
            outcome.status.as_ref().map(|status| &status.state),
            Some(&HookState::Working)
        );
    }
}

#[test]
fn every_kind_of_action_reaches_the_matcher() {
    let text = "allow: read(**), web(example.com), tool(floti-agents/agents_list), tool(Mine)\n\
                deny: write(**), web(search)";
    let cases = [
        (json!({"kind": "read", "path": "/anywhere"}), "allow"),
        (json!({"kind": "write", "path": "notes.md"}), "deny"),
        (
            json!({"kind": "fetch", "url": "https://example.com/a"}),
            "allow",
        ),
        (json!({"kind": "fetch", "url": "https://other.org/"}), "ask"),
        (json!({"kind": "search"}), "deny"),
        (
            json!({"kind": "tool", "server": "floti-agents", "name": "agents_list"}),
            "allow",
        ),
        (json!({"kind": "tool", "name": "Mine"}), "allow"),
        (
            json!({"kind": "command", "line": "dir", "shell": "cmd"}),
            "ask",
        ),
        (
            json!({"kind": "command", "line": "Get-Item x", "shell": "powershell"}),
            "ask",
        ),
    ];
    for (tool, answer) in cases {
        let outcome = floti(
            &json!({ "event": "tool", "tool": tool }),
            rules(PermissionMode::Manual, text),
        );
        assert_eq!(answered(&outcome), answer, "{tool}");
    }
}

#[test]
fn a_bookkeeping_tool_gets_no_answer_and_never_reaches_the_rules() {
    let outcome = handle(
        &FlotiFormat,
        json!({ "event": "tool", "tool": { "kind": "bookkeeping" } })
            .to_string()
            .as_bytes(),
        || panic!("the rules were read"),
        &no_env,
        1,
    );
    assert_eq!(outcome.reply, Reply::silent());
    assert_eq!(outcome.status.unwrap().state, HookState::Working);
}

#[test]
fn each_point_of_a_session_writes_its_status_and_only_a_tool_is_answered() {
    let cases = [
        (json!({"event": "start"}), Some(HookState::Idle)),
        (json!({"event": "prompt"}), Some(HookState::Working)),
        (json!({"event": "after-tool"}), Some(HookState::Working)),
        (
            json!({"event": "blocked", "blocked": "permission"}),
            Some(HookState::Blocked(BlockedKind::Permission)),
        ),
        (
            json!({"event": "blocked", "blocked": "question"}),
            Some(HookState::Blocked(BlockedKind::Question)),
        ),
        (
            json!({"event": "blocked", "blocked": "auth"}),
            Some(HookState::Blocked(BlockedKind::Auth)),
        ),
        (json!({"event": "turn-end"}), Some(HookState::Idle)),
        (
            json!({"event": "error", "message": "out of credit"}),
            Some(HookState::Error(Some("out of credit".into()))),
        ),
        (json!({"event": "error"}), Some(HookState::Error(None))),
        (json!({"event": "other"}), None),
    ];
    for (mut event, state) in cases {
        event["conversation"] = json!("c-7");
        event["pid"] = json!(99);
        let outcome = handle(
            &FlotiFormat,
            event.to_string().as_bytes(),
            || panic!("the rules were read for {event}"),
            &no_env,
            1_234,
        );
        assert_eq!(outcome.reply, Reply::silent(), "{event}");
        assert_eq!(
            outcome.status,
            state.map(|state| HookStatus {
                state,
                conversation_id: Some("c-7".into()),
                conversation_file: None,
                agent_pid: Some(99),
                mode: None,
                at_ms: 1_234,
            }),
            "{event}"
        );
    }
}

#[test]
fn rules_it_cannot_read_are_answered_ask_or_deny_in_dont_ask_and_never_allow() {
    let unreadable = |mode| Rules::Unreadable { mode };
    for (mode, answer) in [
        (None, "ask"),
        (Some(PermissionMode::BypassPermissions), "ask"),
        (Some(PermissionMode::Auto), "ask"),
        (Some(PermissionMode::DontAsk), "deny"),
    ] {
        let outcome = floti(&command("git status"), unreadable(mode));
        assert_eq!(answered(&outcome), answer, "{mode:?}");
        assert_eq!(outcome.status.unwrap().state, HookState::Working);
    }
}

#[test]
fn an_event_it_does_not_understand_is_answered_ask_or_deny_in_dont_ask_and_writes_nothing() {
    let events: [&[u8]; 6] = [
        b"",
        b"not json",
        br#"{"event":"sleep"}"#,
        br#"{"event":"tool"}"#,
        br#"{"event":"tool","tool":{"kind":"command","shell":"posix"}}"#,
        br#"{"event":"blocked"}"#,
    ];
    for event in events {
        for (mode, answer) in [
            (PermissionMode::Manual, "ask"),
            (PermissionMode::BypassPermissions, "ask"),
            (PermissionMode::DontAsk, "deny"),
        ] {
            let outcome = handle(&FlotiFormat, event, || rules(mode, RULES), &no_env, 1);
            assert_eq!(
                answered(&outcome),
                answer,
                "{}",
                String::from_utf8_lossy(event)
            );
            assert_eq!(outcome.status, None);
            assert!(outcome.problem.is_some());
        }
    }
}

#[test]
fn rules_read_from_a_launch_folder_or_the_mode_alone_when_the_rest_does_not_parse() {
    let dirs = crate::testkit::TestDirs::new();
    let folder = dirs.folder("launch folder");
    assert_eq!(Rules::read(None), Rules::Unreadable { mode: None });
    assert_eq!(
        Rules::read(Some(&folder)),
        Rules::Unreadable { mode: None },
        "no rules.json"
    );
    let Rules::Read(good) = rules(PermissionMode::DontAsk, RULES) else {
        unreachable!()
    };
    std::fs::write(folder.join(RULES_FILE), good.to_json()).unwrap();
    assert_eq!(Rules::read(Some(&folder)), Rules::Read(good.clone()));
    let broken = good
        .to_json()
        .replace("command(rm *)", "frobnicate(everything)");
    std::fs::write(folder.join(RULES_FILE), broken).unwrap();
    assert_eq!(
        Rules::read(Some(&folder)),
        Rules::Unreadable {
            mode: Some(PermissionMode::DontAsk)
        }
    );
    std::fs::write(folder.join(RULES_FILE), "{\"mode\": \"dontAsk\"").unwrap();
    assert_eq!(Rules::read(Some(&folder)), Rules::Unreadable { mode: None });
}

#[test]
fn a_format_is_found_by_its_name() {
    assert_eq!(format("floti").unwrap().name(), "floti");
    assert_eq!(format("claude-code").unwrap().name(), "claude-code");
    assert_eq!(format("codex").unwrap().name(), "codex");
    assert_eq!(format("pi").unwrap().name(), "pi");
    assert_eq!(format("opencode").unwrap().name(), "opencode");
    assert!(format("gemini").is_none());
    assert!(format("").is_none());
}

#[test]
fn a_launch_whose_rules_the_hook_decides_enforces_every_rule_it_reads_and_every_mode_but_auto() {
    assert!(enforces(&ToolRule::AllowedTool(
        "Bash(git status:*)".into()
    )));
    assert!(enforces(&ToolRule::DisallowedTool("write(.env*)".into())));
    assert!(!enforces(&ToolRule::AllowedTool("frobnicate(x)".into())));
    assert!(enforces(&ToolRule::PermissionMode(PermissionMode::DontAsk)));
    assert!(!enforces(&ToolRule::PermissionMode(PermissionMode::Auto)));
}

// Claude Code's format, with events as its 2.1.337 sent them.

fn claude(event: &Value, rules: Rules, env: &dyn Fn(&str) -> Option<String>) -> Outcome {
    handle(
        &ClaudeCodeFormat,
        event.to_string().as_bytes(),
        || rules,
        env,
        5,
    )
}

fn claude_event(event: &Value) -> Event {
    ClaudeCodeFormat
        .read(event.to_string().as_bytes(), &no_env)
        .unwrap()
}

fn pre_tool(tool: &str, input: Value) -> Value {
    json!({
        "session_id": "2490018d-ac55-46bd-8089-267e5f3a8577",
        "transcript_path": "C:\\Users\\someone\\.claude\\projects\\p\\2490018d.jsonl",
        "cwd": "C:\\work\\my app",
        "permission_mode": "default",
        "effort": { "level": "medium" },
        "hook_event_name": "PreToolUse",
        "tool_name": tool,
        "tool_input": input,
        "tool_use_id": "toolu_013BEHdJRZSBThkvu2kgNirX"
    })
}

#[test]
fn claude_codes_answers_are_its_permission_decisions_and_no_answer_is_no_output() {
    let decision = |answer| -> Value {
        serde_json::from_slice(&ClaudeCodeFormat.reply(answer, None).stdout).unwrap()
    };
    for (answer, word) in [
        (Answer::Allow, "allow"),
        (Answer::Ask, "ask"),
        (Answer::Deny("Floti refused it: why.".into()), "deny"),
    ] {
        let output = decision(answer.clone());
        assert_eq!(output["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert_eq!(output["hookSpecificOutput"]["permissionDecision"], word);
        assert!(
            output["hookSpecificOutput"]["permissionDecisionReason"]
                .as_str()
                .unwrap()
                .starts_with("Floti")
        );
        assert_eq!(ClaudeCodeFormat.reply(answer, None).code, 0);
    }
    assert_eq!(ClaudeCodeFormat.reply(Answer::None, None), Reply::silent());
}

#[test]
fn a_claude_code_refusal_carries_the_action_and_the_rule_that_refused_it() {
    let why = |outcome: &Outcome| -> String {
        let output: Value = serde_json::from_slice(&outcome.reply.stdout).unwrap();
        assert_eq!(output["hookSpecificOutput"]["permissionDecision"], "deny");
        output["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let bash = |line: &str| pre_tool("Bash", json!({ "command": line }));
    let outcome = claude(
        &bash("rm -rf x"),
        rules(PermissionMode::Manual, RULES),
        &no_env,
    );
    assert_eq!(
        why(&outcome),
        "Floti refused it: rm -rf x matches this session's rule command(rm *)."
    );
    // A path it cannot place, under the launch folder's deny.
    let outcome = claude(
        &bash(r#"pnpm dev --drive > "$TEMP/dev.out""#),
        rules(PermissionMode::Manual, "deny: write(/work/launch/**)"),
        &no_env,
    );
    assert_eq!(
        why(&outcome),
        "Floti refused it: it writes to \"$TEMP/dev.out\", a path Floti cannot resolve, and \
         this session's rule write(/work/launch/**) refuses writes it might reach. Write to a \
         literal path instead."
    );
    // An ask rule in Don't ask is refused by the mode.
    let outcome = claude(
        &bash("git push"),
        rules(PermissionMode::DontAsk, RULES),
        &no_env,
    );
    assert_eq!(
        why(&outcome),
        "Floti refused it: Don't ask mode allows only what a rule allows: git push."
    );
    // An event it cannot read, in Don't ask, is refused saying so.
    let unread = json!({ "hook_event_name": "PreToolUse", "permission_mode": "dontAsk" });
    assert_eq!(
        why(&claude(&unread, Rules::Unreadable { mode: None }, &no_env)),
        UNREAD_EVENT
    );
}

#[test]
fn a_floti_format_refusal_says_why_in_one_sentence_and_nothing_else_does() {
    use PermissionMode::{DontAsk, Manual, Plan};
    let cases = [
        (
            Manual,
            "rm -rf x",
            "Floti refused it: rm -rf x matches this session's rule command(rm *).",
        ),
        // The first refused part is the one named.
        (
            Manual,
            "git status && rm -rf a && rm -rf b",
            "Floti refused it: rm -rf a matches this session's rule command(rm *).",
        ),
        (
            Plan,
            "make",
            "Floti refused it: Plan mode allows no command that no rule allows: make.",
        ),
        (
            DontAsk,
            "make",
            "Floti refused it: Don't ask mode allows only what a rule allows: make.",
        ),
        (
            DontAsk,
            "git push origin",
            "Floti refused it: Don't ask mode allows only what a rule allows: git push origin.",
        ),
    ];
    for (mode, line, why) in cases {
        let outcome = floti(&command(line), rules(mode, RULES));
        assert_eq!(
            printed(&outcome),
            format!("{}\n", json!({ "answer": "deny", "reason": why })),
            "{mode:?} {line}"
        );
    }
    // Rules it cannot read, in Don't ask.
    let outcome = floti(
        &command("git status"),
        Rules::Unreadable {
            mode: Some(DontAsk),
        },
    );
    assert_eq!(refusal(&outcome).as_deref(), Some(UNREAD_RULES));
    // An allow and an ask carry no reason.
    for line in ["git status", "git push"] {
        let outcome = floti(&command(line), rules(Manual, RULES));
        assert_eq!(refusal(&outcome), None, "{line}");
    }
}

#[test]
fn claude_code_in_any_mode_is_answered_only_by_floti_rules_and_decides_the_rest_in_its_own() {
    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan};
    assert!(ClaudeCodeFormat.modes_are_its_own());
    assert!(!FlotiFormat.modes_are_its_own());
    let answered = |mode, tool: &str, input: Value| {
        let outcome = claude(&pre_tool(tool, input), rules(mode, RULES), &no_env);
        if outcome.reply == Reply::silent() {
            return String::new();
        }
        let output: Value = serde_json::from_slice(&outcome.reply.stdout).unwrap();
        output["hookSpecificOutput"]["permissionDecision"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let bash = |line: &str| json!({ "command": line });
    for mode in [Plan, Manual, AcceptEdits, DontAsk, BypassPermissions, Auto] {
        // What no rule names gets no answer: Claude Code, in the same mode,
        // decides it as it did before the hook.
        assert_eq!(answered(mode, "Bash", bash("make")), "", "{mode:?} make");
        assert_eq!(
            answered(
                mode,
                "Write",
                json!({ "file_path": "w.txt", "content": "x" })
            ),
            "",
            "{mode:?} write"
        );
        assert_eq!(
            answered(
                mode,
                "WebFetch",
                json!({ "url": "https://example.com/", "prompt": "x" })
            ),
            "",
            "{mode:?} fetch"
        );
        // What the rules name is answered by them.
        assert_eq!(
            answered(mode, "Bash", bash("git status")),
            "allow",
            "{mode:?}"
        );
        assert_eq!(answered(mode, "Bash", bash("rm -rf x")), "deny", "{mode:?}");
        // An ask rule is refused in Don't ask, where nothing may prompt.
        let ask = if mode == DontAsk { "deny" } else { "ask" };
        assert_eq!(answered(mode, "Bash", bash("git push")), ask, "{mode:?}");
    }
}

#[test]
fn claude_codes_tools_map_to_floti_actions_and_its_bookkeeping_to_none() {
    let action = |tool: &str, input: Value| match claude_event(&pre_tool(tool, input)).point {
        Point::BeforeTool(call) => call,
        other => panic!("{tool}: {other:?}"),
    };
    let cwd = Some("C:\\work\\my app".to_owned());
    assert_eq!(
        action(
            "Bash",
            json!({"command": "node mark.mjs p-manual-allow", "description": "Run it"})
        ),
        ToolCall::Action(Action::Command {
            line: "node mark.mjs p-manual-allow".into(),
            shell: Shell::Posix,
            cwd: cwd.clone(),
        })
    );
    assert_eq!(
        action("PowerShell", json!({"command": "Get-ChildItem"})),
        ToolCall::Action(Action::Command {
            line: "Get-ChildItem".into(),
            shell: Shell::PowerShell,
            cwd: cwd.clone(),
        })
    );
    assert_eq!(
        action("Read", json!({"file_path": "C:\\work\\my app\\a.md"})),
        ToolCall::Action(Action::Read {
            path: "C:\\work\\my app\\a.md".into()
        })
    );
    assert_eq!(
        action("Grep", json!({"pattern": "x"})),
        ToolCall::Action(Action::Read {
            path: "C:\\work\\my app".into()
        }),
        "a search with no folder searches the working folder"
    );
    assert_eq!(
        action("Glob", json!({"pattern": "*.rs", "path": "D:\\other"})),
        ToolCall::Action(Action::Read {
            path: "D:\\other".into()
        })
    );
    for tool in ["Write", "Edit", "MultiEdit"] {
        assert_eq!(
            action(tool, json!({"file_path": "w.txt", "content": "x"})),
            ToolCall::Action(Action::Write {
                path: "w.txt".into()
            }),
            "{tool}"
        );
    }
    assert_eq!(
        action("NotebookEdit", json!({"notebook_path": "n.ipynb"})),
        ToolCall::Action(Action::Write {
            path: "n.ipynb".into()
        })
    );
    assert_eq!(
        action(
            "WebFetch",
            json!({"url": "https://example.com/", "prompt": "x"})
        ),
        ToolCall::Action(Action::Web(WebAction::Fetch {
            url: "https://example.com/".into()
        }))
    );
    assert_eq!(
        action("WebSearch", json!({"query": "x"})),
        ToolCall::Action(Action::Web(WebAction::Search))
    );
    assert_eq!(
        action("mcp__floti-agents__agents_start", json!({})),
        ToolCall::Action(Action::Tool {
            server: Some("floti-agents".into()),
            name: "agents_start".into()
        })
    );
    assert_eq!(
        action("mcp__plugin_x_y__do_it", json!({})),
        ToolCall::Action(Action::Tool {
            server: Some("plugin_x_y".into()),
            name: "do_it".into()
        })
    );
    assert_eq!(
        action("SomethingNew", json!({})),
        ToolCall::Action(Action::Tool {
            server: None,
            name: "SomethingNew".into()
        })
    );
    for tool in [
        "TodoWrite",
        "Task",
        "Agent",
        "ExitPlanMode",
        "AskUserQuestion",
        "Skill",
    ] {
        assert_eq!(action(tool, json!({})), ToolCall::Bookkeeping, "{tool}");
    }
}

#[test]
fn a_claude_code_tool_call_it_cannot_read_is_not_understood() {
    for (tool, input) in [
        ("Bash", json!({"description": "no command"})),
        ("Read", json!({})),
        ("Write", json!({"content": "x"})),
        ("WebFetch", json!({})),
        ("mcp__nothing", json!({})),
    ] {
        assert!(
            ClaudeCodeFormat
                .read(pre_tool(tool, input).to_string().as_bytes(), &no_env)
                .is_err(),
            "{tool}"
        );
    }
    for event in [
        json!({"session_id": "x"}),
        json!({"hook_event_name": "PreToolUse"}),
    ] {
        assert!(
            ClaudeCodeFormat
                .read(event.to_string().as_bytes(), &no_env)
                .is_err()
        );
    }
}

#[test]
fn claude_codes_events_say_start_working_blocked_and_turn_end() {
    let event = |name: &str, extra: Value| {
        let mut event = json!({
            "session_id": "eafc6e74-0000-4000-8000-000000000000",
            "cwd": "C:\\work\\tui",
            "hook_event_name": name,
        });
        for (key, value) in extra.as_object().unwrap() {
            event[key] = value.clone();
        }
        claude_event(&event).point
    };
    assert_eq!(
        event(
            "SessionStart",
            json!({"source": "startup", "model": "claude-haiku-5-5"})
        ),
        Point::Start
    );
    assert_eq!(
        event("UserPromptSubmit", json!({"prompt": "hi"})),
        Point::Prompt
    );
    assert_eq!(
        event("PostToolUse", json!({"tool_name": "Bash"})),
        Point::AfterTool
    );
    assert_eq!(
        event("PostToolUseFailure", json!({"tool_name": "Bash"})),
        Point::AfterTool
    );
    assert_eq!(
        event(
            "PermissionRequest",
            json!({"tool_name": "Bash", "tool_input": {"command": "x"}})
        ),
        Point::Blocked(BlockedKind::Permission)
    );
    assert_eq!(
        event(
            "Notification",
            json!({"message": "Claude needs your permission", "notification_type": "permission_prompt"})
        ),
        Point::Blocked(BlockedKind::Permission)
    );
    assert_eq!(
        event(
            "Notification",
            json!({"notification_type": "elicitation_dialog"})
        ),
        Point::Blocked(BlockedKind::Question)
    );
    assert_eq!(
        event("Notification", json!({"notification_type": "idle_prompt"})),
        Point::Other
    );
    assert_eq!(
        event("Stop", json!({"stop_hook_active": false})),
        Point::TurnEnd
    );
    assert_eq!(
        event("StopFailure", json!({"error": "rate limited"})),
        Point::Failed(Some("rate limited".into()))
    );
    assert_eq!(
        event("SessionEnd", json!({"reason": "prompt_input_exit"})),
        Point::Other
    );
    assert_eq!(event("PreCompact", json!({})), Point::Other);
}

#[test]
fn claude_codes_conversation_is_its_session_id_and_its_process_comes_from_claude_pid() {
    let env = |name: &str| (name == "CLAUDE_PID").then(|| "4068".to_owned());
    let outcome = claude(
        &pre_tool("Bash", json!({"command": "git status"})),
        rules(PermissionMode::Manual, RULES),
        &env,
    );
    let status = outcome.status.unwrap();
    assert_eq!(
        status.conversation_id.as_deref(),
        Some("2490018d-ac55-46bd-8089-267e5f3a8577")
    );
    assert_eq!(status.agent_pid, Some(4068));
    let output: Value = serde_json::from_slice(&outcome.reply.stdout).unwrap();
    assert_eq!(output["hookSpecificOutput"]["permissionDecision"], "allow");

    let event = ClaudeCodeFormat
        .read(
            json!({"hook_event_name": "Stop", "session_id": ""})
                .to_string()
                .as_bytes(),
            &|_| Some("not a pid".into()),
        )
        .unwrap();
    assert_eq!(event.conversation_id, None);
    assert_eq!(event.agent_pid, None);
}

#[test]
fn a_claude_code_event_it_cannot_read_is_answered_as_a_pre_tool_use_ask_or_deny() {
    for (mode, word) in [
        (PermissionMode::Manual, "ask"),
        (PermissionMode::DontAsk, "deny"),
    ] {
        let outcome = handle(&ClaudeCodeFormat, b"{", || rules(mode, RULES), &no_env, 1);
        let output: Value = serde_json::from_slice(&outcome.reply.stdout).unwrap();
        assert_eq!(output["hookSpecificOutput"]["permissionDecision"], word);
        assert_eq!(outcome.status, None);
    }
}

#[test]
fn with_rules_it_cannot_read_a_claude_code_event_in_dont_ask_is_denied() {
    let event = |mode: &str| {
        let mut event = pre_tool("Bash", json!({ "command": "git status" }));
        event["permission_mode"] = json!(mode);
        event
    };
    let decision = |outcome: &Outcome| -> Value {
        let output: Value = serde_json::from_slice(&outcome.reply.stdout).unwrap();
        output["hookSpecificOutput"]["permissionDecision"].clone()
    };
    for (mode, word) in [
        ("default", "ask"),
        ("bypassPermissions", "ask"),
        ("auto", "ask"),
        ("dontAsk", "deny"),
    ] {
        // No rules.json, and one that names no mode it can read.
        for rules in [
            Rules::Unreadable { mode: None },
            Rules::Unreadable {
                mode: Some(PermissionMode::Manual),
            },
        ] {
            let outcome = claude(&event(mode), rules, &no_env);
            assert_eq!(decision(&outcome), word, "{mode}");
        }
    }
    // An event it cannot read otherwise still says its mode.
    let unreadable = json!({ "hook_event_name": "PreToolUse", "permission_mode": "dontAsk" });
    let outcome = claude(&unreadable, Rules::Unreadable { mode: None }, &no_env);
    assert_eq!(decision(&outcome), "deny");
    assert!(outcome.problem.is_some());
    // Rules that read decide by their own mode, and the status keeps the one
    // the agent runs in.
    let outcome = claude(
        &event("dontAsk"),
        rules(PermissionMode::Manual, RULES),
        &no_env,
    );
    assert_eq!(decision(&outcome), "allow");
    assert_eq!(
        ClaudeCodeFormat.mode_named(event("acceptEdits").to_string().as_bytes()),
        Some(PermissionMode::AcceptEdits)
    );
    assert_eq!(ClaudeCodeFormat.mode_named(b"{"), None);
    assert_eq!(
        FlotiFormat.mode_named(b"{\"permission_mode\":\"dontAsk\"}"),
        None
    );
    let outcome = claude(
        &event("plan"),
        rules(PermissionMode::Manual, RULES),
        &no_env,
    );
    assert_eq!(outcome.status.unwrap().mode, Some(PermissionMode::Plan));
}

// A fault in the hook.

/// A format that panics where `at` says: reading the event, or spelling an
/// answer too.
struct Faulty {
    at: &'static str,
}

impl EventFormat for Faulty {
    fn name(&self) -> &'static str {
        "faulty"
    }

    fn read(
        &self,
        input: &[u8],
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Event, NotUnderstood> {
        if self.at == "read" || self.at == "reply" {
            panic!("a fault while reading the event");
        }
        FlotiFormat.read(input, env)
    }

    fn refusal_code(&self) -> Option<u8> {
        FlotiFormat.refusal_code()
    }

    fn reply(&self, answer: Answer, point: Option<&Point>) -> Reply {
        if self.at == "reply" {
            panic!("a fault while answering");
        }
        FlotiFormat.reply(answer, point)
    }
}

#[test]
fn a_panic_in_the_hook_is_answered_ask_or_deny_in_dont_ask_and_writes_nothing() {
    let event = command("git status").to_string();
    let guarded = |format: &dyn EventFormat, rules: &dyn Fn() -> Rules| {
        handle_guarded(format, event.as_bytes(), rules, &no_env, 1)
    };
    for (mode, word) in [
        (PermissionMode::Manual, "ask"),
        (PermissionMode::BypassPermissions, "ask"),
        (PermissionMode::DontAsk, "deny"),
    ] {
        // The format fails reading the event.
        let outcome = guarded(&Faulty { at: "read" }, &|| rules(mode, RULES));
        assert_eq!(answered(&outcome), word, "{mode:?}");
        assert_eq!(outcome.reply.code, 0);
        assert_eq!(outcome.status, None);
    }
    // Reading the rules fails: they would have allowed it.
    let outcome = guarded(&FlotiFormat, &|| -> Rules {
        panic!("a fault reading the rules")
    });
    assert_eq!(printed(&outcome), "{\"answer\":\"ask\"}\n");
    assert_eq!(outcome.status, None);
    // Nothing can be spelled at all: no output and a failing exit.
    let outcome = guarded(&Faulty { at: "reply" }, &|| {
        rules(PermissionMode::Manual, RULES)
    });
    assert_eq!(outcome.reply, Reply::failed());
    assert_ne!(outcome.reply.code, 0);
    // Without a fault it answers as `handle` does.
    let outcome = guarded(&Faulty { at: "nowhere" }, &|| {
        rules(PermissionMode::Manual, RULES)
    });
    assert_eq!(printed(&outcome), "{\"answer\":\"allow\"}\n");
}

/// An output that takes `room` bytes and then fails, as a pipe does whose
/// reader is gone, or only when it is flushed.
struct Broken {
    room: usize,
    at_flush: bool,
}

impl Write for Broken {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.at_flush {
            return Ok(bytes.len());
        }
        let taken = bytes.len().min(self.room);
        self.room -= taken;
        if taken == 0 {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        Ok(taken)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if self.at_flush {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }
}

#[test]
fn an_answer_that_cannot_be_written_whole_is_the_agents_own_exit_code_for_a_refusal() {
    let tool = Point::BeforeTool(ToolCall::Bookkeeping);
    for (name, refusal) in [
        ("floti", 2),
        ("claude-code", 2),
        ("codex", 2),
        ("pi", 2),
        ("opencode", 2),
        // It takes none, so this is only a failed hook to it.
        ("antigravity", 1),
    ] {
        let format = format(name).unwrap();
        let deny = format.reply(Answer::Deny("why".to_owned()), Some(&tool));
        for (room, at_flush) in [(0, false), (5, false), (0, true)] {
            let mut said = Vec::new();
            let mut stdout = Broken { room, at_flush };
            assert_eq!(
                hand_over(format, &deny, &mut stdout, &mut said),
                refusal,
                "{name}"
            );
            assert!(String::from_utf8(said).unwrap().starts_with(UNWRITTEN));
            // With standard error gone too.
            let mut stdout = Broken { room, at_flush };
            let mut stderr = Broken {
                room: 0,
                at_flush: false,
            };
            assert_eq!(
                hand_over(format, &deny, &mut stdout, &mut stderr),
                refusal,
                "{name}"
            );
        }
        let mut written = Vec::new();
        assert_eq!(hand_over(format, &deny, &mut written, &mut Vec::new()), 0);
        assert_eq!(written, deny.stdout);
        // No answer has nothing to write, and stays none. Pi's and OpenCode's
        // are written, so that a hook that said nothing is never one that let a call through.
        let none = format.reply(Answer::None, Some(&tool));
        let mut stdout = Broken {
            room: 0,
            at_flush: true,
        };
        let lost = if ["pi", "opencode"].contains(&name) {
            refusal
        } else {
            0
        };
        assert_eq!(
            hand_over(format, &none, &mut stdout, &mut Vec::new()),
            lost,
            "{name}"
        );
    }
}

// What the host composes.

#[test]
fn the_hook_command_is_one_line_a_posix_shell_reads_whatever_its_path_holds() {
    let hook = |program: &str| HookCommand {
        program: PathBuf::from(program),
        format: "claude-code",
    };
    assert_eq!(
        hook(r"C:\Users\Some One\AppData\Local\floti\floti.exe").shell_line(),
        "'C:/Users/Some One/AppData/Local/floti/floti.exe' hook claude-code"
    );
    assert_eq!(
        hook("/home/someone/.local/bin/floti").shell_line(),
        "/home/someone/.local/bin/floti hook claude-code"
    );
    assert_eq!(
        hook("/opt/it's $HOME/floti").shell_line(),
        r"'/opt/it'\''s $HOME/floti' hook claude-code"
    );
    assert_eq!(
        HookCommand::new("/bin/floti", &FlotiFormat).args(),
        ["hook", "floti"]
    );
}

fn home() -> PathBuf {
    match NativePaths.style() {
        PathStyle::Windows => PathBuf::from(r"C:\Users\Some One"),
        PathStyle::Posix => PathBuf::from("/home/some one"),
    }
}

fn work(name: &str) -> PathBuf {
    home().join(name)
}

/// A launch folder under the user's data folder, with a space in its path.
fn launch_folder() -> PathBuf {
    home().join("floti data").join("launches").join("launch-1")
}

#[test]
fn a_launchs_rules_come_from_its_composition_and_its_tool_families() {
    let composition = Composition {
        extra_folders: vec![work("shared notes")],
        permission_mode: Some(PermissionMode::AcceptEdits),
        allowed_tools: vec!["Read".into(), "command(git status *)".into()],
        disallowed_tools: vec!["Bash(rm:*)".into()],
        agent_tools: vec![AgentToolServer {
            name: "floti-agents".into(),
            allowed_tools: vec!["agents_list".into()],
            allowed_commands: vec!["floti agent start".into()],
            ..AgentToolServer::default()
        }],
        ..Composition::default()
    };
    let rules = launch_rules(
        &work("my app"),
        &launch_folder(),
        &composition,
        &[],
        &home(),
    )
    .unwrap();
    assert_eq!(rules.mode, PermissionMode::AcceptEdits);
    assert_eq!(rules.folders.working(), work("my app").to_str().unwrap());
    assert_eq!(
        rules.folders.additional(),
        [work("shared notes").to_str().unwrap().to_owned()]
    );
    assert_eq!(rules.folders.home(), home().to_str().unwrap());
    assert_eq!(
        rules.rules.to_string(),
        format!(
            "allow: read(**), command(git status *), tool(floti-agents/agents_list), command(floti agent start *), read({})\n\
             deny: command(rm *), write({})\n",
            launch_folder().join("pictures").join("**").display(),
            launch_folder().join("**").display()
        )
    );
    let decide = |line: &str| {
        rules.decide(&Action::Command {
            line: line.into(),
            shell: Shell::Posix,
            cwd: None,
        })
    };
    assert_eq!(
        decide("floti agent start --task x"),
        crate::agent::rules::Decision::Allow
    );
    assert_eq!(
        decide("floti agent stop x"),
        crate::agent::rules::Decision::Ask
    );
}

#[test]
fn a_launch_with_no_mode_is_decided_in_ask_and_one_with_a_rule_floti_cannot_read_is_refused() {
    let rules = launch_rules(
        &work("app"),
        &launch_folder(),
        &Composition::default(),
        &[],
        &home(),
    )
    .unwrap();
    assert_eq!(rules.mode, PermissionMode::Manual);
    assert_eq!(
        rules.rules.to_string(),
        format!(
            "allow: read({})\ndeny: write({})\n",
            launch_folder().join("pictures").join("**").display(),
            launch_folder().join("**").display()
        ),
        "nothing but its sent pictures and the launch folder's own guard"
    );

    let refused = launch_rules(
        &work("app"),
        &launch_folder(),
        &Composition {
            disallowed_tools: vec!["frobnicate(x)".into()],
            ..Composition::default()
        },
        &[],
        &home(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        refused.contains("disallowed_tools rule frobnicate(x)"),
        "{refused}"
    );
    let relative = launch_rules(
        Path::new("app"),
        &launch_folder(),
        &Composition::default(),
        &[],
        &home(),
    )
    .unwrap_err()
    .to_string();
    assert!(relative.contains("not an absolute"), "{relative}");
}

#[test]
fn no_rule_and_no_mode_lets_an_agent_write_into_its_own_launch_folder() {
    let own = launch_folder();
    let inside = |name: &str| own.join(name).to_str().unwrap().to_owned();
    for mode in [
        PermissionMode::BypassPermissions,
        PermissionMode::AcceptEdits,
        PermissionMode::Auto,
        PermissionMode::Manual,
        PermissionMode::DontAsk,
    ] {
        let composition = Composition {
            permission_mode: Some(mode),
            // As loose as rules get.
            allowed_tools: vec!["write(**)".into(), "command(*)".into()],
            extra_folders: vec![own.clone()],
            ..Composition::default()
        };
        let rules = launch_rules(&work("my app"), &own, &composition, &[], &home()).unwrap();
        for file in [RULES_FILE, "status.json", "a new file"] {
            assert_eq!(
                rules.decide(&Action::Write { path: inside(file) }),
                Decision::Deny,
                "{mode:?} {file}"
            );
        }
        let redirect = rules.decide(&Action::Command {
            line: format!("echo {{}} > '{}'", inside(RULES_FILE)),
            shell: Shell::Posix,
            cwd: None,
        });
        assert_eq!(redirect, Decision::Deny, "{mode:?}");
        // Its own folders it writes as its rules and mode say.
        assert_eq!(
            rules.decide(&Action::Write {
                path: work("my app").join("notes.md").to_str().unwrap().to_owned()
            }),
            Decision::Allow,
            "{mode:?}"
        );
    }
    // Reading it is not guarded.
    let bypass = Composition {
        permission_mode: Some(PermissionMode::BypassPermissions),
        ..Composition::default()
    };
    let rules = launch_rules(&work("my app"), &own, &bypass, &[], &home()).unwrap();
    assert_eq!(
        rules.decide(&Action::Read {
            path: inside(RULES_FILE)
        }),
        Decision::Allow
    );
}

#[test]
fn a_shipped_skill_and_a_sent_picture_are_read_unasked_in_every_mode_and_nothing_else_of_the_launch_folder_is()
 {
    let own = launch_folder();
    let read = |rules: &LaunchRules, name: &str| {
        rules.decide(&Action::Read {
            path: own.join(name).to_str().unwrap().to_owned(),
        })
    };
    for mode in [
        PermissionMode::Plan,
        PermissionMode::Manual,
        PermissionMode::AcceptEdits,
        PermissionMode::DontAsk,
        PermissionMode::Auto,
        PermissionMode::BypassPermissions,
    ] {
        let given = |artifacts_skill| {
            let composition = Composition {
                permission_mode: Some(mode),
                artifacts_skill,
                ..Composition::default()
            };
            launch_rules(&work("my app"), &own, &composition, &[], &home()).unwrap()
        };
        let (on, off) = (given(true), given(false));
        for file in [
            "floti-app/skills/floti-artifacts/SKILL.md",
            "floti-app/skills/floti-artifacts/starter.html",
        ] {
            assert_eq!(read(&on, file), Decision::Allow, "{mode:?} {file}");
        }
        for rules in [&on, &off] {
            assert_eq!(read(rules, "pictures/a.png"), Decision::Allow, "{mode:?}");
        }
        for file in [
            "mcp.json",
            "pictures/../mcp.json",
            ".agents/mcp_config.json",
            // Links into a composed repository, which may name a skill so too.
            "overlays/site/skills/floti-artifacts/SKILL.md",
            ".agents/skills/floti-artifacts/SKILL.md",
            "floti-app/skills/floti-artifacts/../../../mcp.json",
        ] {
            assert_eq!(read(&on, file), read(&off, file), "{mode:?} {file}");
        }
    }
}

#[test]
fn a_composed_projects_skills_are_read_unasked_in_every_mode_unless_a_rule_denies_it() {
    let given = [(work("other project"), Path::new(".agents").join("skills"))];
    let read = |mode, denied: &[&str], file: &str| {
        let composition = Composition {
            permission_mode: Some(mode),
            disallowed_tools: denied.iter().map(|rule| (*rule).to_owned()).collect(),
            ..Composition::default()
        };
        let rules = launch_rules(
            &work("my app"),
            &launch_folder(),
            &composition,
            &given,
            &home(),
        )
        .unwrap();
        rules.decide(&Action::Read {
            path: work("other project").join(file).to_str().unwrap().into(),
        })
    };
    for mode in [
        PermissionMode::Plan,
        PermissionMode::Manual,
        PermissionMode::AcceptEdits,
        PermissionMode::DontAsk,
        PermissionMode::Auto,
        PermissionMode::BypassPermissions,
    ] {
        for file in ["SKILL.md", "steps/first.md"] {
            let file = format!(".agents/skills/plan/{file}");
            assert_eq!(read(mode, &[], &file), Decision::Allow, "{mode:?}");
        }
    }
    let manual = PermissionMode::Manual;
    let skill = ".agents/skills/plan/SKILL.md";
    assert_eq!(read(manual, &["read(**)"], skill), Decision::Deny);
    for file in ["notes.md", ".agents/skills/../../notes.md"] {
        assert_eq!(read(manual, &[], file), Decision::Ask, "{file}");
    }
}

#[test]
fn what_floti_gives_a_launch_is_read_unasked_from_a_launch_folder_with_a_short_name() {
    let own = home()
        .with_file_name("SOMEON~1")
        .join("floti data")
        .join("launches")
        .join("launch-1");
    let overlay = own.join("overlays").join("my-workspace");
    let read = |denied: &[&str], path: &Path| {
        let composition = Composition {
            artifacts_skill: true,
            disallowed_tools: denied.iter().map(|rule| (*rule).to_owned()).collect(),
            ..Composition::default()
        };
        let skills = [(overlay.clone(), PathBuf::from("skills"))];
        let rules = launch_rules(&work("my app"), &own, &composition, &skills, &home()).unwrap();
        rules.decide(&Action::Read {
            path: path.to_str().unwrap().to_owned(),
        })
    };
    for file in [
        own.join("pictures").join("a.png"),
        own.join("floti-app/skills/floti-artifacts/SKILL.md"),
        overlay.join("skills").join("plan").join("SKILL.md"),
    ] {
        assert_eq!(read(&[], &file), Decision::Allow, "{}", file.display());
        assert_eq!(read(&["read(**)"], &file), Decision::Deny);
    }
    assert_eq!(read(&[], &own.join(RULES_FILE)), Decision::Ask);
}

#[test]
fn the_hook_starts_no_process_and_reaches_no_network() {
    // What runs in `floti hook`: its module, its formats, the edits a
    // request would make, and the launch folder's status, rules and request
    // files. The matcher it calls opens nothing.
    let sources = [
        ("hook/mod.rs", include_str!("mod.rs")),
        ("hook/floti.rs", include_str!("floti.rs")),
        ("hook/request.rs", include_str!("request.rs")),
        (
            "claude_code/hook.rs",
            include_str!("../claude_code/hook.rs"),
        ),
        ("codex/hook.rs", include_str!("../codex/hook.rs")),
        ("codex/patch.rs", include_str!("../codex/patch.rs")),
        ("pi/hook.rs", include_str!("../pi/hook.rs")),
        ("edits.rs", include_str!("../edits.rs")),
        ("live.rs", include_str!("../live.rs")),
        ("launch_folder.rs", include_str!("../launch_folder.rs")),
        ("rules/mod.rs", include_str!("../rules/mod.rs")),
        ("rules/json.rs", include_str!("../rules/json.rs")),
    ];
    let forbidden = [
        "std::net",
        "TcpStream",
        "UdpSocket",
        "reqwest",
        "hyper",
        "tokio",
        "process::Command",
        "Command::new",
        "spawn(",
        "log_line!",
    ];
    for (file, text) in sources {
        for word in forbidden {
            assert!(!text.contains(word), "{file} uses {word}");
        }
    }
}

// Codex goes ahead on any answer short of a refusal.

fn codex_event(name: &str, tool: &str, input: Value) -> Vec<u8> {
    json!({ "session_id": "c-1", "cwd": "/work/my app", "hook_event_name": name,
            "tool_name": tool, "tool_input": input })
    .to_string()
    .into_bytes()
}

fn codex(input: &[u8], rules: impl Fn() -> Rules) -> Outcome {
    handle_guarded(
        &crate::agent::codex::hook::CodexFormat,
        input,
        rules,
        &no_env,
        1,
    )
}

fn codex_deny_at(outcome: &Outcome) -> Value {
    assert_eq!(outcome.reply.code, 0);
    let printed: Value = serde_json::from_slice(&outcome.reply.stdout).expect("JSON");
    printed["hookSpecificOutput"].clone()
}

#[test]
fn codex_refuses_with_exit_2_an_event_or_a_tool_input_it_cannot_read_in_every_mode() {
    let unread: [Vec<u8>; 3] = [
        b"not json".to_vec(),
        codex_event(
            "PreToolUse",
            "apply_patch",
            json!({ "shape": "never measured" }),
        ),
        codex_event("PermissionRequest", "Bash", json!({})),
    ];
    for input in &unread {
        for mode in [
            PermissionMode::Manual,
            PermissionMode::AcceptEdits,
            PermissionMode::BypassPermissions,
            PermissionMode::DontAsk,
        ] {
            let outcome = codex(input, || rules(mode, RULES));
            assert_eq!(outcome.reply, Reply::failed(), "{mode:?}");
            assert_eq!(outcome.status, None);
            assert!(outcome.problem.is_some());
        }
    }
}

#[test]
fn codex_is_refused_a_tool_call_whose_rules_it_cannot_read() {
    let unreadable = || Rules::Unreadable { mode: None };
    let before = codex(
        &codex_event("PreToolUse", "Bash", json!({ "command": "git status" })),
        unreadable,
    );
    let output = codex_deny_at(&before);
    assert_eq!(output["hookEventName"], "PreToolUse");
    assert_eq!(output["permissionDecision"], "deny");

    let request = codex(
        &codex_event(
            "PermissionRequest",
            "Bash",
            json!({ "command": "git status" }),
        ),
        || Rules::Unreadable {
            mode: Some(PermissionMode::Manual),
        },
    );
    let output = codex_deny_at(&request);
    assert_eq!(output["decision"]["behavior"], "deny");
}

#[test]
fn codex_is_refused_with_exit_2_when_the_hook_faults() {
    let outcome = codex(
        &codex_event("PreToolUse", "Bash", json!({ "command": "git status" })),
        || -> Rules { panic!("a fault reading the rules") },
    );
    assert_eq!(outcome.reply, Reply::failed());
    assert_eq!(outcome.status, None);
}

#[test]
fn a_rules_own_ask_leaves_codex_to_its_prompt() {
    let manual = || rules(PermissionMode::Manual, RULES);
    let before = codex(
        &codex_event(
            "PreToolUse",
            "Bash",
            json!({ "command": "git push origin" }),
        ),
        manual,
    );
    assert_eq!(before.reply, Reply::silent());
    let request = codex(
        &codex_event(
            "PermissionRequest",
            "Bash",
            json!({ "command": "git push origin" }),
        ),
        manual,
    );
    assert_eq!(request.reply, Reply::silent());
    assert_eq!(
        request.status.map(|status| status.state),
        Some(HookState::Blocked(BlockedKind::Permission))
    );
    // A rule's deny still refuses, and Claude Code's undecided answer is
    // still an ask.
    let denied = codex(
        &codex_event("PreToolUse", "Bash", json!({ "command": "rm -rf x" })),
        manual,
    );
    assert_eq!(codex_deny_at(&denied)["permissionDecision"], "deny");
    assert!(!ClaudeCodeFormat.refuses_when_undecided());
}

/// Claude Code's `event` for `tool` with `input`, asked by `agent`.
fn claude_prompt_event(event: &str, tool: &str, input: &Value, agent: Option<&str>) -> Vec<u8> {
    let mut value = json!({
        "hook_event_name": event, "session_id": "c-1", "cwd": "/work",
        "tool_name": tool, "tool_input": input
    });
    if let Some(agent) = agent {
        value["agent_id"] = agent.into();
    }
    value.to_string().into_bytes()
}

/// What Claude Code's permission request for `tool` with `input` is kept as.
fn claude_asks(tool: &str, input: &Value) -> PromptRequest {
    match ClaudeCodeFormat.prompt(&claude_prompt_event("PermissionRequest", tool, input, None)) {
        Some(PromptPoint::Asked { request, .. }) => request,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_request_claude_code_asks_about_is_told_by_what_its_tool_is_called_on() {
    let cases = [
        (
            "Bash",
            json!({ "command": "make", "description": "Build" }),
            "make",
        ),
        (
            "Edit",
            json!({ "file_path": "/a", "old_string": "x", "new_string": "y" }),
            "/a",
        ),
        (
            "MultiEdit",
            json!({ "file_path": "/a", "edits": [{ "old_string": "x", "new_string": "y" }] }),
            "/a",
        ),
        ("Write", json!({ "file_path": "/a", "content": "y" }), "/a"),
        (
            "NotebookEdit",
            json!({ "notebook_path": "/a", "new_source": "y", "edit_mode": "insert" }),
            "/a",
        ),
        ("Read", json!({ "file_path": "/a" }), "/a"),
        (
            "WebFetch",
            json!({ "url": "https://x.test/", "prompt": "Read it" }),
            "https://x.test/",
        ),
        ("WebSearch", json!({ "query": "tokio" }), "tokio"),
        ("mcp__docs__read", json!({ "page": 3 }), r#"{"page":3}"#),
    ];
    for (tool, input, text) in cases {
        let asks = claude_asks(tool, &input);
        assert_eq!((asks.tool.as_str(), asks.text.as_str()), (tool, text));
        assert!(!asks.terminal_only, "{tool}");
        assert_eq!(
            asks.edits.map(|edits| edits[0].added),
            (text == "/a" && tool != "Read").then_some(1),
            "{tool}"
        );
    }
}

#[test]
fn a_request_claude_code_does_not_tell_whole_is_for_the_terminal() {
    let edit = json!({ "old_string": "x", "new_string": "y", "replace_all": true });
    for (tool, input) in [
        ("Bash", json!({})),
        ("Bash", json!({ "command": 3 })),
        (
            "Bash",
            json!({ "command": "make", "dangerouslyDisableSandbox": true }),
        ),
        ("Edit", json!({ "file_path": "/a", "old_string": "x" })),
        (
            "Edit",
            json!({ "file_path": "/a", "old_string": "x", "new_string": "y", "replace_all": true }),
        ),
        ("MultiEdit", json!({ "file_path": "/a", "edits": [edit] })),
        ("MultiEdit", json!({ "file_path": "/a", "edits": [] })),
        ("Write", json!({ "file_path": "/a" })),
        (
            "NotebookEdit",
            json!({ "notebook_path": "/a", "new_source": "", "edit_mode": "delete" }),
        ),
        (
            "NotebookEdit",
            json!({ "notebook_path": "/a", "new_source": "y", "edit_mode": "replace" }),
        ),
        (
            "NotebookEdit",
            json!({ "notebook_path": "/a", "new_source": "z" }),
        ),
        ("WebFetch", json!({ "url": null })),
    ] {
        assert!(claude_asks(tool, &input).terminal_only, "{tool} {input}");
    }
}

#[test]
fn a_request_left_to_the_agents_prompt_is_kept_until_its_tool_finishes() {
    let dirs = crate::testkit::TestDirs::new();
    let folder = dirs.folder("a launch");
    let note = |input: &[u8], state: Option<HookState>| {
        note_prompt(&ClaudeCodeFormat, input, &folder, state.as_ref(), 1_000);
        kept_requests(&folder).unwrap()
    };
    let working = Some(HookState::Working);
    let blocked = Some(HookState::Blocked(BlockedKind::Permission));
    let make = json!({ "command": "make" });
    let asked = claude_prompt_event("PermissionRequest", "Bash", &make, None);

    assert_eq!(note(&asked, working.clone()), [], "the rules answered it");
    let kept = note(&asked, blocked.clone());
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].at_ms, 1_000);
    assert_eq!(kept[0].request, Some(claude_asks("Bash", &make)));

    let subagents = claude_prompt_event("PermissionRequest", "Bash", &make, Some("a1"));
    let kept = note(&subagents, blocked);
    let terminal_only = |kept: &[request::KeptRequest]| -> Vec<bool> {
        let mut only: Vec<bool> = kept
            .iter()
            .map(|kept| kept.request.as_ref().unwrap().terminal_only)
            .collect();
        only.sort_unstable();
        only
    };
    assert_eq!(terminal_only(&kept), [false, true]);

    let finished = claude_prompt_event("PostToolUse", "Bash", &make, None);
    let kept = note(&finished, working.clone());
    assert_eq!(
        terminal_only(&kept),
        [true],
        "the subagent's is another call"
    );
    let failed = claude_prompt_event("PostToolUseFailure", "Bash", &make, Some("a1"));
    assert_eq!(note(&failed, working), []);
}

#[test]
fn a_request_the_hook_cannot_make_out_is_counted_among_the_prompts() {
    let dirs = crate::testkit::TestDirs::new();
    let folder = dirs.folder("a launch");
    let format = crate::agent::codex::hook::CodexFormat;
    let input = json!({
        "hook_event_name": "PermissionRequest", "session_id": "s", "cwd": "/work",
        "tool_name": "apply_patch", "tool_input": { "patch": 1 }
    })
    .to_string();
    let read = format.read(input.as_bytes(), &|_| None);
    assert!(read.is_err(), "{read:?}");
    note_prompt(&format, input.as_bytes(), &folder, None, 1_000);
    let kept = kept_requests(&folder).unwrap();
    assert_eq!(kept.len(), 1);
    assert!(kept[0].request.as_ref().unwrap().terminal_only);

    // A folder that is gone keeps nothing, and stops nothing.
    note_prompt(&format, input.as_bytes(), &folder.join("gone"), None, 1_000);
}
