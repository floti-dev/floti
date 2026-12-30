//! Antigravity's launch as Floti composes it: its arguments, environment and
//! what it leaves in the launch folder. agy itself, run as the fake, is
//! driven by the contract suite (`tests/it/contract`).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use floti_protocol::channels::common::PermissionMode;
use serde_json::Value;

use super::*;
use crate::agent::{AgentInstructions, AgentToolServer, Composition, LaunchRequest};
use crate::platform::command_shell::{linux, windows};
use crate::session::StatusReport;
use crate::testkit::TestDirs;

/// A backend whose state root is under `dirs`, and whose program is a bare
/// name no folder holds.
fn backend(dirs: &TestDirs) -> AntigravityBackend {
    AntigravityBackend::new(AntigravitySettings {
        program: "floti-no-such-agy".into(),
        leading_args: Vec::new(),
        home: dirs.home.clone(),
        state_dir: dirs.folder("agy state"),
        pass_state_dir: true,
        search_after: Vec::new(),
        path: None,
        ask_within: crate::agent::ask::ASK_WITHIN,
    })
}

fn words(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn env(vars: &[(&str, &str)], home: &Path) -> UserEnv {
    UserEnv {
        home: Some(home.to_path_buf()),
        vars: vars
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect::<BTreeMap<_, _>>(),
    }
}

#[test]
fn it_is_found_on_path_then_where_its_installer_puts_it_with_its_state_under_gemini() {
    let dirs = TestDirs::new();
    let local = dirs.folder("local app data");
    let settings = AntigravitySettings::from_env(&env(
        &[("LOCALAPPDATA", local.to_str().unwrap())],
        &dirs.home,
    ))
    .unwrap();
    assert_eq!(settings.program, OsString::from("agy"));
    assert_eq!(settings.search_after[0], local.join("agy").join("bin"));
    assert_eq!(
        settings.state_dir,
        dirs.home.join(".gemini").join("antigravity-cli")
    );
    assert!(!settings.pass_state_dir);

    // The override moves the state root and is passed to every run.
    let moved = dirs.folder("moved state");
    let settings = AntigravitySettings::from_env(&env(
        &[(STATE_DIR_ENV, moved.to_str().unwrap())],
        &dirs.home,
    ))
    .unwrap();
    assert_eq!(settings.state_dir, moved);
    assert!(settings.pass_state_dir);
    assert!(AntigravitySettings::from_env(&UserEnv::default()).is_none());
}

#[test]
fn modes_map_to_agys_own_and_every_rule_floti_reads_is_enforced() {
    let dirs = TestDirs::new();
    let backend = backend(&dirs);
    let mode = |mode| words(&backend.arguments(mode));
    assert_eq!(mode(PermissionMode::Plan), ["--mode", "plan"]);
    assert_eq!(
        mode(PermissionMode::AcceptEdits),
        ["--mode", "accept-edits"]
    );
    assert_eq!(mode(PermissionMode::Auto), ["--mode", "auto"]);
    assert!(mode(PermissionMode::Manual).is_empty());
    assert!(backend.has_auto());
    assert!(backend.can_enforce(&ToolRule::AllowedTool("Bash(git status:*)".into())));
    assert!(!backend.can_enforce(&ToolRule::DisallowedTool("NotARule(x".into())));
    assert_eq!(
        backend.tool_rule("floti-agents", "agents_list"),
        "tool(floti-agents/agents_list)"
    );
    assert_eq!(
        backend.command_rule("floti agent start"),
        "command(floti agent start *)"
    );
}

#[test]
fn the_hook_line_is_spelled_for_cmd_or_sh_and_written_into_hooks_json() {
    let program = std::path::PathBuf::from("C:\\Floti & co\\100% here\\floti.exe");
    let hook = HookCommand::new(&program, &hook::AntigravityFormat);
    assert_eq!(
        hook_line(&hook, &windows::Native),
        "\"C:\\Floti & co\\100\"^%\" here\\floti.exe\" hook antigravity"
    );
    assert_eq!(
        hook_line(&hook, &linux::Native),
        "'C:\\Floti & co\\100% here\\floti.exe' hook antigravity"
    );

    let dirs = TestDirs::new();
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    let given = backend(&dirs).give(&hook, &folder).unwrap();
    assert_eq!(given, Registration::default());
    let hooks: Value = serde_json::from_str(
        &std::fs::read_to_string(folder.path().join(".agents/hooks.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        hooks["floti"]["Stop"][0]["command"],
        hook_line(&hook, &NativeShell)
    );
}

#[test]
fn a_launch_with_the_agents_family_allows_agents_run_and_a_users_deny_rule_still_holds_it() {
    use crate::server::floti_agents::allowances::launch_server;

    let dirs = TestDirs::new();
    let cwd = dirs.folder("my app");
    let settings_of = |disallowed: Vec<String>| -> Value {
        let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
        backend(&dirs)
            .launch(
                &LaunchRequest {
                    folder: cwd.clone(),
                    name: "a session".into(),
                    prompt: None,
                    composition: Composition {
                        agent_tools: vec![launch_server()],
                        disallowed_tools: disallowed,
                        ..Composition::default()
                    },
                },
                &folder,
            )
            .unwrap();
        serde_json::from_str(
            &std::fs::read_to_string(folder.path().join(launch::SETTINGS_FILE)).unwrap(),
        )
        .unwrap()
    };
    let allowed = |settings: &Value| -> Vec<String> {
        settings["permissions"]["allow"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rule| rule.as_str().unwrap().to_owned())
            .collect()
    };
    let plain = settings_of(Vec::new());
    let allow = allowed(&plain);
    for tool in [
        "agents_start",
        "agents_send",
        "agents_read",
        "agents_stop",
        "agents_wait",
        "agents_run",
    ] {
        assert!(
            allow.contains(&format!("mcp(floti-agents/{tool})")),
            "{tool}: {allow:?}"
        );
    }
    // Each tool on its own, never the whole family.
    assert!(allow.iter().all(|rule| !rule.contains('*')), "{allow:?}");

    // agy enforces a deny ahead of any allow or hook answer.
    let denied = settings_of(vec!["tool(floti-agents/agents_run)".into()]);
    assert!(
        denied["permissions"]["deny"]
            .as_array()
            .unwrap()
            .contains(&Value::from("mcp(floti-agents/agents_run)")),
        "{denied}"
    );
}

#[test]
fn a_launch_gives_its_folder_settings_tools_mode_prompt_and_report_variables() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("my app");
    std::fs::write(cwd.join("CLAUDE.md"), "# claude rules\n").unwrap();
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    let composition = Composition {
        permission_mode: Some(PermissionMode::AcceptEdits),
        disallowed_tools: vec!["Bash(rm:*)".into(), "Bash(rm -rf build)".into()],
        instructions: Some(AgentInstructions {
            agent: "briefed".into(),
            body: "Answer in one line.".into(),
        }),
        agent_tools: vec![AgentToolServer {
            name: "floti-sessions".into(),
            description: String::new(),
            url: "http://127.0.0.1:9/mcp/sessions".into(),
            token: "the-token".into(),
            allowed_tools: vec!["sessions_list".into()],
            allowed_commands: Vec::new(),
        }],
        ..Composition::default()
    };
    let launch = backend(&dirs)
        .launch(
            &LaunchRequest {
                folder: cwd.clone(),
                name: "a session".into(),
                prompt: Some("first task".into()),
                composition,
            },
            &folder,
        )
        .unwrap();
    let args = words(&launch.spec.args);
    let settings = folder.path().join(launch::SETTINGS_FILE);
    assert_eq!(
        args,
        [
            "--no-server".to_owned(),
            "--add-dir".to_owned(),
            folder.path().to_string_lossy().into_owned(),
            "--settings".to_owned(),
            settings.to_string_lossy().into_owned(),
            "--mode".to_owned(),
            "accept-edits".to_owned(),
            "-i".to_owned(),
            "first task".to_owned(),
        ]
    );
    assert_eq!(launch.spec.conversation_id, None);
    assert_eq!(launch.spec.cwd, cwd);
    let env: BTreeMap<String, String> = launch
        .spec
        .env
        .iter()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect();
    assert_eq!(env["AGY_CLI_OSC7501"], "on");
    assert_eq!(env["AGY_CLI_OSC7501_MESSAGES"], "brief");
    assert_eq!(
        env[STATE_DIR_ENV],
        dirs.folder("agy state").to_string_lossy()
    );
    assert_eq!(env[crate::agent_cli::TOKEN_VAR], "the-token");
    assert!(launch.composed_instructions);

    // With no rules written by a hook, the composition's, where agy has a
    // measured spelling: the exact command (not the prefix, which the hook
    // alone holds), and the launch folder's own, as a folder.
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(
        written["permissions"]["deny"],
        serde_json::json!([
            "command(rm -rf build)",
            format!("write_file({})", folder.path().to_string_lossy())
        ])
    );
    assert_eq!(
        written["permissions"]["allow"],
        serde_json::json!(["mcp(floti-sessions/sessions_list)"])
    );
    // The start folder as given first, then as it resolves where that
    // differs (a temporary folder under a link or a short name).
    let trusted = launch::trusted_folders(&cwd);
    assert_eq!(trusted[0], cwd.to_string_lossy());
    assert_eq!(written["trustedWorkspaces"], serde_json::json!(trusted));
    let rule = std::fs::read_to_string(folder.path().join(".agents/rules/floti.md")).unwrap();
    assert!(
        rule.contains("# claude rules"),
        "CLAUDE.md is not agy's own: {rule}"
    );
    assert!(rule.contains("Answer in one line."));
    // Nothing under the state root.
    assert_eq!(
        std::fs::read_dir(dirs.folder("agy state")).unwrap().count(),
        0
    );
}

#[test]
fn it_walks_to_the_repository_root_and_no_further() {
    let dirs = TestDirs::new();
    let repo = dirs.folder("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let sub = dirs.folder("repo/sub");
    assert_eq!(walk_root(&sub), repo);
    let lone = dirs.folder("lone");
    assert_eq!(walk_root(&lone), lone);
}

#[test]
fn a_resume_reopens_the_conversation_by_its_id_in_its_folder_with_the_mode_given_again() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("my app");
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    let backend = backend(&dirs);
    const ID: &str = "0B1D2E3F-0000-4000-8000-0000000000C1";
    let request = |id: &str| ResumeRequest {
        conversation_id: id.to_owned(),
        folder: cwd.clone(),
        prompt: Some("carry on".into()),
        composition: Composition {
            permission_mode: Some(PermissionMode::Plan),
            ..Composition::default()
        },
    };
    let launch = backend
        .resumer()
        .expect("it resumes")
        .resume(&request(&format!(" {ID} ")), &folder)
        .unwrap();
    let args = words(&launch.spec.args);
    let id = ID.to_lowercase();
    assert!(
        args.windows(2).any(|pair| pair == ["--conversation", &id]),
        "{args:?}"
    );
    assert!(
        args.windows(2).any(|pair| pair == ["--mode", "plan"]),
        "{args:?}"
    );
    assert!(
        args.windows(2).any(|pair| pair == ["-i", "carry on"]),
        "{args:?}"
    );
    assert_eq!(
        args.iter().filter(|arg| *arg == "--conversation").count(),
        1
    );
    assert_eq!(launch.spec.conversation_id.as_deref(), Some(id.as_str()));
    assert_eq!(launch.spec.cwd, cwd);
    assert!(folder.path().join(launch::SETTINGS_FILE).is_file());

    let refused = backend
        .resumer()
        .unwrap()
        .resume(&request("--mode auto"), &folder);
    assert!(refused.is_err(), "not an id is never passed to agy");

    // A new conversation names none: agy picks its id.
    let fresh = backend
        .launch(
            &LaunchRequest {
                folder: cwd.clone(),
                name: "a session".into(),
                prompt: None,
                composition: Composition::default(),
            },
            &folder,
        )
        .unwrap();
    assert!(!words(&fresh.spec.args).contains(&"--conversation".to_owned()));
    assert_eq!(fresh.spec.conversation_id, None);
}

/// Every file in `folder`, links not followed, as one text.
fn all_text(folder: &Path) -> String {
    let mut text = String::new();
    for item in std::fs::read_dir(folder).unwrap().flatten() {
        let kind = item.file_type().unwrap();
        if kind.is_dir() {
            text += &all_text(&item.path());
        } else if kind.is_file() {
            text += &String::from_utf8_lossy(&std::fs::read(item.path()).unwrap());
        }
    }
    text
}

#[test]
fn a_launch_and_a_resume_carry_the_users_saved_permissions_and_nothing_else_of_their_settings() {
    let dirs = TestDirs::new();
    let backend = backend(&dirs);
    let cwd = dirs.folder("my app");
    let users = dirs.folder("agy state").join("settings.json");
    let composition = || Composition {
        disallowed_tools: vec!["tool(tracker/remove)".into()],
        ..Composition::default()
    };
    // What each way in warns of, with its launch folder.
    let both = || {
        let folder = || LaunchFolder::create(&dirs.folder("floti data")).unwrap();
        let (new, resumed) = (folder(), folder());
        let launch = backend
            .launch(
                &LaunchRequest {
                    folder: cwd.clone(),
                    name: "a session".into(),
                    prompt: None,
                    composition: composition(),
                },
                &new,
            )
            .unwrap();
        let resume = backend
            .resume(
                &ResumeRequest {
                    conversation_id: "0b1d2e3f-0000-4000-8000-0000000000c1".into(),
                    folder: cwd.clone(),
                    prompt: None,
                    composition: composition(),
                },
                &resumed,
            )
            .unwrap();
        [(launch.warnings, new), (resume.warnings, resumed)]
    };
    let permissions = |folder: &LaunchFolder| -> Value {
        let text = std::fs::read_to_string(folder.path().join(launch::SETTINGS_FILE)).unwrap();
        serde_json::from_str::<Value>(&text).unwrap()["permissions"].take()
    };
    let flotis_deny = |folder: &LaunchFolder| {
        [
            "mcp(tracker/remove)".to_owned(),
            format!("write_file({})", folder.path().to_string_lossy()),
        ]
    };

    let text = r#"{
        "permissions": {
            "allow": ["mcp(tracker/remove)", "command(git status)"],
            "deny": ["read_file(/private notes)"],
            "ask": ["mcp(made-up-7c41/other)"]
        },
        "sandboxProxy": { "token": "made-up-7c41" },
        "trustedWorkspaces": ["/made-up-7c41"],
        "aFutureKey": "made-up-7c41"
    }"#;
    std::fs::write(&users, text).unwrap();
    for (warnings, folder) in both() {
        assert_eq!(warnings, Vec::<String>::new());
        let written = permissions(&folder);
        assert_eq!(
            written["allow"],
            serde_json::json!(["mcp(tracker/remove)", "command(git status)"])
        );
        let [tool, own] = flotis_deny(&folder);
        assert_eq!(
            written["deny"],
            serde_json::json!(["read_file(/private notes)", tool, own])
        );
        // A list the launch does not write stays the user's in agy.
        assert_eq!(written.as_object().unwrap().len(), 2);
        assert!(!all_text(folder.path()).contains("made-up-7c41"));
    }
    assert_eq!(std::fs::read_to_string(&users).unwrap(), text);

    let broken = r#"{ "permissions": { "deny": ["made-up-7c41"] "#;
    std::fs::write(&users, broken).unwrap();
    for (warnings, folder) in both() {
        let [warning] = warnings.as_slice() else {
            panic!("one warning: {warnings:?}");
        };
        assert!(warning.contains("deny rules included"), "{warning}");
        assert!(!warning.contains("made-up-7c41"), "{warning}");
        assert_eq!(
            permissions(&folder),
            serde_json::json!({ "allow": [], "deny": flotis_deny(&folder) })
        );
    }
    assert_eq!(std::fs::read_to_string(&users).unwrap(), broken);
}

#[test]
fn its_descriptor_lists_resume_and_history_with_agys_own_command() {
    let dirs = TestDirs::new();
    let backend = backend(&dirs);
    assert_eq!(backend.resumer().unwrap().command(), "agy --conversation");
    let history = backend.history().expect("it keeps history");
    assert_eq!(history.conversations().unwrap(), []);
    assert_eq!(
        history.transcripts_dir(),
        Some(dirs.folder("agy state").join("brain"))
    );
}

/// A launch in `cwd` with `overlays` composed in and Floti's sessions tools,
/// and what its launch folder's `.agents/mcp_config.json` holds, if anything.
fn launched_mcp(dirs: &TestDirs, cwd: &Path, overlays: &[PathBuf]) -> Option<Value> {
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    let composition = Composition {
        overlays: overlays.to_vec(),
        agent_tools: vec![AgentToolServer {
            name: "floti-sessions".into(),
            description: String::new(),
            url: "http://127.0.0.1:9/mcp/sessions".into(),
            token: "the-token".into(),
            allowed_tools: Vec::new(),
            allowed_commands: Vec::new(),
        }],
        ..Composition::default()
    };
    backend(dirs)
        .launch(
            &LaunchRequest {
                folder: cwd.to_path_buf(),
                name: "a session".into(),
                prompt: None,
                composition,
            },
            &folder,
        )
        .unwrap();
    let file = folder.path().join(".agents").join("mcp_config.json");
    let text = std::fs::read_to_string(file).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

/// A workspace holding `repos/x` (its own repository), with a server of its
/// own and one named as Floti's sessions tools in `.agents/mcp_config.json`.
fn workspace_with_servers(dirs: &TestDirs) -> (PathBuf, PathBuf) {
    let workspace = dirs.folder("my workspace");
    std::fs::write(workspace.join("workspace.yaml"), "name: ws\n").unwrap();
    std::fs::create_dir_all(workspace.join(".agents")).unwrap();
    std::fs::write(
        workspace.join(".agents").join("mcp_config.json"),
        r#"{ "mcpServers": {
            "tracker": { "command": "node", "args": ["tracker.js"] },
            "floti-sessions": { "url": "http://example.com/mcp" }
        } }"#,
    )
    .unwrap();
    let repo = dirs.folder("my workspace/repos/x");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    (workspace, repo)
}

#[test]
fn a_session_in_a_repository_inside_a_workspace_gets_the_workspaces_servers_beside_flotis() {
    let dirs = TestDirs::new();
    let (workspace, repo) = workspace_with_servers(&dirs);
    let config = launched_mcp(&dirs, &repo, &[workspace]).expect("mcp_config.json");
    let servers = config["mcpServers"].as_object().unwrap();
    assert_eq!(
        servers.keys().collect::<Vec<_>>(),
        ["floti-sessions", "tracker"]
    );
    assert_eq!(
        servers["tracker"],
        serde_json::json!({ "command": "node", "args": ["tracker.js"] })
    );
    assert_eq!(
        servers["floti-sessions"]["headers"]["Authorization"],
        "Bearer the-token"
    );
}

#[test]
fn a_session_at_the_workspaces_root_gets_only_flotis_servers() {
    let dirs = TestDirs::new();
    let (workspace, _) = workspace_with_servers(&dirs);
    let config =
        launched_mcp(&dirs, &workspace, std::slice::from_ref(&workspace)).expect("mcp_config.json");
    let servers = config["mcpServers"].as_object().unwrap();
    assert_eq!(servers.keys().collect::<Vec<_>>(), ["floti-sessions"]);
    assert_eq!(
        servers["floti-sessions"]["url"],
        "http://127.0.0.1:9/mcp/sessions"
    );
}

/// A `blocked` report of `kind` with `message`.
fn blocked(kind: Option<BlockedKind>, message: &str) -> ReportedStatus {
    ReportedStatus {
        report: StatusReport {
            state: ReportState::Blocked,
            kind,
            progress: None,
            id: String::new(),
            app: "antigravity".to_owned(),
            title: String::new(),
            message: message.to_owned(),
        },
        since_ms: 7,
    }
}

fn hooked(state: HookState) -> HookStatus {
    HookStatus {
        state,
        conversation_id: None,
        conversation_file: None,
        agent_pid: None,
        mode: None,
        at_ms: 6,
    }
}

#[test]
fn a_plan_to_review_with_no_turn_going_reads_as_the_turns_end_since_it_was_reported() {
    let dirs = TestDirs::new();
    let agy = backend(&dirs);
    let plan = blocked(Some(BlockedKind::Permission), "Approve plan");
    let mut ended = plan.clone();
    ended.report.state = ReportState::Done;
    ended.report.kind = None;
    let idle = hooked(HookState::Idle);
    assert_eq!(agy.read_status_report(plan.clone(), Some(&idle)), ended);
    // A resumed conversation has no hook's record before its first prompt.
    assert_eq!(agy.read_status_report(plan.clone(), None), ended);
    // Asked in a turn, it is a dialog.
    let working = hooked(HookState::Working);
    assert_eq!(agy.read_status_report(plan.clone(), Some(&working)), plan);
}

#[test]
fn every_other_blocked_report_stays_a_prompt_whatever_the_hook_says() {
    let dirs = TestDirs::new();
    let agy = backend(&dirs);
    let idle = hooked(HookState::Idle);
    let working = hooked(HookState::Working);
    for (kind, message) in [
        (Some(BlockedKind::Permission), "Approve Bash"),
        (Some(BlockedKind::Permission), "Trust this folder?"),
        (Some(BlockedKind::Permission), "Approve plan?"),
        (Some(BlockedKind::Permission), ""),
        (Some(BlockedKind::Question), "Approve plan"),
        (Some(BlockedKind::Auth), "Approve plan"),
        (None, "Approve plan"),
    ] {
        let report = blocked(kind, message);
        for hook in [None, Some(&idle), Some(&working)] {
            assert_eq!(
                agy.read_status_report(report.clone(), hook),
                report,
                "{kind:?} {message:?} with {hook:?}"
            );
        }
    }
}

#[test]
fn a_text_is_given_to_the_turn_by_alt_m_or_by_enter_where_the_user_has_set_that() {
    let dirs = TestDirs::new();
    let backend = backend(&dirs);
    let settings = dirs.folder("agy state").join("settings.json");
    let enter = || {
        let keys = backend.input().unwrap().during_turn.unwrap();
        assert_eq!(keys.read_now, None);
        keys.enter
    };
    assert_eq!(enter(), b"\x1bm", "with no settings of theirs");
    for (set, key) in [
        (r#"{"queuedMessages":"send-immediately"}"#, &b"\r"[..]),
        (r#"{"queuedMessages":"send-after-turn"}"#, b"\x1bm"),
        (r#"{"queuedMessages":["send-immediately"]}"#, b"\x1bm"),
        ("{", b"\x1bm"),
    ] {
        std::fs::write(&settings, set).unwrap();
        assert_eq!(enter(), key, "{set}");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), set);
    }
}
