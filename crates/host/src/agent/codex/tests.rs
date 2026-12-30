//! Codex's launch as Floti composes it: its arguments, what they read back
//! as, and what is left on disk. Codex itself, run as the fake, is driven by
//! the contract suite (`tests/it/contract`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use floti_protocol::WorkspacePart;
use floti_protocol::channels::common::PermissionMode;

use super::*;
use crate::agent::workspace::{PortableLayer, launch_instructions};
use crate::agent::{AgentInstructions, AgentToolServer, Composition, LaunchRequest, first_message};
use crate::platform::command_shell::{CommandShell, linux, windows};
use crate::testkit::TestDirs;

/// A backend whose config folder is under `dirs`, and whose program is a
/// bare name no folder holds.
fn backend(dirs: &TestDirs) -> CodexBackend {
    CodexBackend::new(CodexSettings {
        program: "floti-no-such-codex".into(),
        config_dir: dirs.folder("codex home"),
        pass_config_dir: true,
        search_first: Vec::new(),
        path: None,
        ask_within: crate::agent::ask::ASK_WITHIN,
    })
}

fn words(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// Every `-c` override in `args`, read back as Codex reads it: key, value.
fn overrides(args: &[OsString]) -> Vec<(String, toml::Value)> {
    let words = words(args);
    words
        .windows(2)
        .filter(|pair| pair[0] == "-c")
        .map(|pair| {
            let (key, value) = pair[1].split_once('=').expect("key=value");
            let table: toml::Table = format!("v = {value}").parse().expect("a TOML value");
            (key.to_owned(), table["v"].clone())
        })
        .collect()
}

fn value_of(args: &[OsString], key: &str) -> Option<toml::Value> {
    overrides(args)
        .into_iter()
        .find(|(found, _)| found == key)
        .map(|(_, value)| value)
}

fn launch(dirs: &TestDirs, cwd: &Path, composition: Composition) -> crate::Result<Launch> {
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    backend(dirs).launch(
        &LaunchRequest {
            folder: cwd.to_path_buf(),
            name: "a session".into(),
            prompt: Some("first task".into()),
            composition,
        },
        &folder,
    )
}

#[test]
fn the_hook_runs_at_three_events_with_its_command_line_intact_in_either_shell() {
    let program = PathBuf::from("C:/Floti & co/it's \"here\"/floti.exe");
    let hook = HookCommand::new(&program, &hook::CodexFormat);
    let shells: [&dyn CommandShell; 2] = [&windows::Native, &linux::Native];
    for shell in shells {
        let args = hook_args(&hook, shell);
        assert_eq!(
            words(&args).last().map(String::as_str),
            Some("--dangerously-bypass-hook-trust")
        );
        let read = overrides(&args);
        assert_eq!(
            read.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            [
                "hooks.SessionStart",
                "hooks.PreToolUse",
                "hooks.PermissionRequest"
            ]
        );
        for (_, value) in read {
            let handler = &value[0]["hooks"][0];
            assert_eq!(handler["type"].as_str(), Some("command"));
            assert_eq!(handler["timeout"].as_integer(), Some(30));
            assert_eq!(
                handler["command"].as_str(),
                Some(hook.command_line(shell).as_str())
            );
        }
    }
}

#[test]
fn each_tool_family_is_its_url_and_the_token_variable_never_the_token() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("my project");
    let server = |name: &str, tools: &[&str]| AgentToolServer {
        name: name.into(),
        description: String::new(),
        url: format!("http://127.0.0.1:4100/{name}/mcp"),
        token: "secret-token".into(),
        allowed_tools: tools.iter().map(|tool| (*tool).to_owned()).collect(),
        allowed_commands: Vec::new(),
    };
    let found = launch(
        &dirs,
        &cwd,
        Composition {
            agent_tools: vec![
                server("floti-browser", &["browser_snapshot"]),
                server("floti-plugin-trackr", &[]),
            ],
            allowed_tools: vec![
                "tool(floti-plugin-trackr/get)".into(),
                "mcp__floti-plugin-trackr__find".into(),
                "tool(floti-plugin-trackr/*)".into(),
            ],
            ..Composition::default()
        },
    )
    .unwrap();
    let args = &found.spec.args;
    assert!(
        !words(args).iter().any(|word| word.contains("secret-token")),
        "the token is never an argument"
    );
    assert!(
        found
            .spec
            .env
            .contains(&("FLOTI_AGENT_TOKEN".into(), "secret-token".into()))
    );
    assert_eq!(
        value_of(args, "mcp_servers.floti_browser.url").and_then(|v| v.as_str().map(str::to_owned)),
        Some("http://127.0.0.1:4100/floti-browser/mcp".to_owned())
    );
    assert_eq!(
        value_of(args, "mcp_servers.floti_browser.bearer_token_env_var")
            .and_then(|v| v.as_str().map(str::to_owned)),
        Some("FLOTI_AGENT_TOKEN".to_owned())
    );
    let approved: Vec<String> = overrides(args)
        .into_iter()
        .filter(|(key, _)| key.ends_with(".approval_mode"))
        .map(|(key, _)| key)
        .collect();
    assert_eq!(
        approved,
        [
            "mcp_servers.floti_browser.tools.browser_snapshot.approval_mode",
            "mcp_servers.floti_plugin_trackr.tools.find.approval_mode",
            "mcp_servers.floti_plugin_trackr.tools.get.approval_mode",
        ]
    );
}

#[test]
fn a_launch_with_the_agents_family_approves_agents_run_beside_its_siblings_one_by_one() {
    use crate::server::floti_agents::allowances::launch_server;

    let dirs = TestDirs::new();
    let cwd = dirs.folder("my project");
    let found = launch(
        &dirs,
        &cwd,
        Composition {
            agent_tools: vec![launch_server()],
            ..Composition::default()
        },
    )
    .unwrap();
    let approved: Vec<(String, toml::Value)> = overrides(&found.spec.args)
        .into_iter()
        .filter(|(key, _)| key.starts_with("mcp_servers.floti_agents."))
        .filter(|(key, _)| key.ends_with("approval_mode"))
        .collect();
    let keys: Vec<&str> = approved.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "mcp_servers.floti_agents.tools.agents_available.approval_mode",
            "mcp_servers.floti_agents.tools.agents_list.approval_mode",
            "mcp_servers.floti_agents.tools.agents_read.approval_mode",
            "mcp_servers.floti_agents.tools.agents_rename.approval_mode",
            "mcp_servers.floti_agents.tools.agents_run.approval_mode",
            "mcp_servers.floti_agents.tools.agents_send.approval_mode",
            "mcp_servers.floti_agents.tools.agents_start.approval_mode",
            "mcp_servers.floti_agents.tools.agents_stop.approval_mode",
            "mcp_servers.floti_agents.tools.agents_wait.approval_mode",
        ]
    );
    assert!(
        approved
            .iter()
            .all(|(_, value)| value.as_str() == Some("approve")),
        "{approved:?}"
    );
}

#[test]
fn a_family_tool_a_deny_rule_names_is_not_approved_and_the_hook_refuses_it_before_it_runs() {
    use crate::agent::hook::{Rules, handle_guarded, launch_rules};
    use crate::server::floti_agents::allowances::launch_server;

    let dirs = TestDirs::new();
    let cwd = dirs.folder("my project");
    let composition = Composition {
        agent_tools: vec![launch_server()],
        disallowed_tools: vec!["mcp__floti-agents__agents_run".into()],
        ..Composition::default()
    };
    let found = launch(&dirs, &cwd, composition.clone()).unwrap();
    let approved: Vec<String> = overrides(&found.spec.args)
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| key.starts_with("mcp_servers.floti_agents.tools."))
        .collect();
    assert!(
        !approved.iter().any(|key| key.contains("agents_run")),
        "{approved:?}"
    );
    // Its siblings are still approved one by one.
    assert!(
        approved.contains(&"mcp_servers.floti_agents.tools.agents_start.approval_mode".to_owned()),
        "{approved:?}"
    );

    // Codex goes ahead on any PreToolUse answer short of a refusal, so the
    // hook refuses the denied tool there, whatever the mode.
    let rules = launch_rules(&cwd, &dirs.folder("launch"), &composition, &[], dirs.root()).unwrap();
    let event = serde_json::json!({
        "session_id": "c-1",
        "cwd": cwd.to_string_lossy(),
        "hook_event_name": "PreToolUse",
        "tool_name": "mcp__floti_agents__agents_run",
        "tool_input": { "command": ["make"] },
    })
    .to_string();
    let outcome = handle_guarded(
        &super::hook::CodexFormat,
        event.as_bytes(),
        || Rules::Read(Box::new(rules.clone())),
        &|_| None,
        1,
    );
    assert_eq!(outcome.reply.code, 0);
    let printed: serde_json::Value = serde_json::from_slice(&outcome.reply.stdout).expect("JSON");
    assert_eq!(
        printed["hookSpecificOutput"]["permissionDecision"], "deny",
        "{printed}"
    );
}

#[test]
fn a_launch_without_tools_has_no_server_and_no_token() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("my project");
    let found = launch(&dirs, &cwd, Composition::default()).unwrap();
    assert!(
        overrides(&found.spec.args)
            .iter()
            .all(|(key, _)| !key.starts_with("mcp_servers"))
    );
    assert!(
        found
            .spec
            .env
            .iter()
            .all(|(name, _)| name != "FLOTI_AGENT_TOKEN")
    );
    assert_eq!(found.spec.conversation_id, None, "Codex picks its own");
}

#[test]
fn the_mode_is_its_flags_and_the_prompt_comes_last() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("my project");
    let found = launch(
        &dirs,
        &cwd,
        Composition {
            permission_mode: Some(PermissionMode::DontAsk),
            model: Some("gpt-6-luna".into()),
            ..Composition::default()
        },
    )
    .unwrap();
    let words = words(&found.spec.args);
    let tail: Vec<&str> = words
        .iter()
        .rev()
        .take(7)
        .rev()
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        [
            "-s",
            "workspace-write",
            "-a",
            "never",
            "-m",
            "gpt-6-luna",
            "first task"
        ]
    );
}

#[test]
fn what_codex_walks_to_is_left_to_it_and_the_rest_is_developer_instructions() {
    let dirs = TestDirs::new();
    let repo = dirs.folder("my repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join("AGENTS.md"), "REPO-AGENTS").unwrap();
    let cwd = repo.join("sub dir");
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::write(cwd.join("AGENTS.md"), "SUB-AGENTS").unwrap();
    let overlay = dirs.folder("notes & 'docs'");
    std::fs::write(overlay.join("AGENTS.md"), "OVERLAY-AGENTS").unwrap();
    let skill = overlay.join(".agents").join("skills").join("tidy");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: tidy\ndescription: Tidies a folder.\n---\nbody\n",
    )
    .unwrap();

    let found = launch(
        &dirs,
        &cwd,
        Composition {
            overlays: vec![overlay.clone()],
            instructions: Some(AgentInstructions {
                agent: "builder".into(),
                body: "AGENT-BODY".into(),
            }),
            ..Composition::default()
        },
    )
    .unwrap();
    let text = value_of(&found.spec.args, "developer_instructions")
        .and_then(|value| value.as_str().map(str::to_owned))
        .expect("developer instructions");
    assert!(text.contains("OVERLAY-AGENTS"));
    assert!(text.contains("AGENT-BODY"));
    assert!(text.contains("`tidy`: Tidies a folder."), "{text}");
    assert!(!text.contains("REPO-AGENTS"), "Codex reads its own walk");
    assert!(!text.contains("SUB-AGENTS"), "Codex reads its own walk");
    assert!(found.composed_instructions);
    assert!(
        value_of(&found.spec.args, "project_root_markers").is_none(),
        "outside a workspace Codex keeps its own marker"
    );
    assert!(
        std::fs::read_dir(dirs.folder("codex home"))
            .unwrap()
            .next()
            .is_none(),
        "nothing is written in Codex's config folder"
    );
    assert_eq!(
        std::fs::read_dir(&cwd).unwrap().count(),
        1,
        "nothing is written in the repository"
    );
}

#[test]
fn inside_a_workspace_codex_walks_from_the_workspace_by_its_manifest() {
    let dirs = TestDirs::new();
    let workspace = dirs.folder("the workspace");
    std::fs::write(workspace.join("workspace.yaml"), "name: w\n").unwrap();
    let cwd = workspace.join("repos").join("one");
    std::fs::create_dir_all(cwd.join(".git")).unwrap();
    let walk = walk_root(&cwd);
    assert_eq!(walk.marker.as_deref(), Some("workspace.yaml"));
    assert!(crate::agent::workspace::same_folder(&walk.root, &workspace));

    let found = launch(&dirs, &cwd, Composition::default()).unwrap();
    assert_eq!(
        value_of(&found.spec.args, "project_root_markers"),
        Some(toml::Value::Array(vec![toml::Value::String(
            "workspace.yaml".into()
        )]))
    );
}

/// Codex loads a workspace's own `.codex/config.toml` servers itself, from
/// a repository inside it as from its root, once `project_root_markers`
/// names the workspace (measured on 0.178.0), so a launch forwards none of
/// them: its only servers are Floti's families.
#[test]
fn a_workspaces_own_codex_servers_are_left_to_codex_from_a_repository_and_from_the_root() {
    let dirs = TestDirs::new();
    let workspace = dirs.folder("the workspace");
    std::fs::write(workspace.join("workspace.yaml"), "name: w\n").unwrap();
    std::fs::create_dir_all(workspace.join(".codex")).unwrap();
    std::fs::write(
        workspace.join(".codex").join("config.toml"),
        "[mcp_servers.tracker]\ncommand = \"node\"\n",
    )
    .unwrap();
    let repo = workspace.join("repos").join("one");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    for cwd in [&repo, &workspace] {
        let composition = Composition {
            overlays: vec![workspace.clone()],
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
        let found = launch(&dirs, cwd, composition).unwrap();
        let servers: Vec<String> = overrides(&found.spec.args)
            .into_iter()
            .filter_map(|(key, _)| {
                Some(
                    key.strip_prefix("mcp_servers.")?
                        .split('.')
                        .next()?
                        .to_owned(),
                )
            })
            .collect();
        assert!(!servers.is_empty(), "{cwd:?}");
        assert!(
            servers.iter().all(|server| server == "floti_sessions"),
            "{servers:?}"
        );
        assert!(
            value_of(&found.spec.args, "project_root_markers").is_some(),
            "{cwd:?}"
        );
    }
}

#[test]
fn outside_a_repository_codex_walks_its_own_folder_alone() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("loose folder");
    let walk = walk_root(&cwd);
    assert_eq!(
        walk,
        Walk {
            root: cwd,
            marker: None
        }
    );
}

// ---------------------------------------------------------------------------
// The whole command line, as it starts
// ---------------------------------------------------------------------------

/// Two overlays in folders with spaces, quotes and Unicode in their names,
/// each with an AGENTS.md Codex's own walk does not reach.
fn overlays(dirs: &TestDirs) -> Vec<PathBuf> {
    ["notes & 'docs'", "ünïcödé refs"]
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let overlay = dirs.folder(name);
            std::fs::write(
                overlay.join("AGENTS.md"),
                format!("OVERLAY-{at}: «quoted \"rules\"» C:\\Program Files\\x\\ 🚀\n"),
            )
            .unwrap();
            overlay
        })
        .collect()
}

/// A fresh launch or a resume of the fake Codex (an npm shim on Windows, so
/// Node on its script), with `body` as the agent's body.
fn composed(
    backend: &CodexBackend,
    dirs: &TestDirs,
    folder: &LaunchFolder,
    resume: bool,
    body: &str,
) -> Launch {
    let cwd = dirs.folder("my project «x»");
    let composition = Composition {
        overlays: overlays(dirs),
        instructions: Some(AgentInstructions {
            agent: "builder".into(),
            body: body.into(),
        }),
        agent_tools: vec![AgentToolServer {
            name: "floti-browser".into(),
            description: String::new(),
            url: "http://127.0.0.1:4100/floti-browser/mcp".into(),
            token: "secret-token".into(),
            allowed_tools: vec!["browser_snapshot".into()],
            allowed_commands: Vec::new(),
        }],
        allowed_tools: vec!["tool(floti-browser/browser_open)".into()],
        ..Composition::default()
    };
    let prompt = Some("Résumé the \"plan\" in C:\\Program Files\\ 🚀".to_owned());
    if resume {
        backend
            .resume(
                &ResumeRequest {
                    conversation_id: "01a252c7-407f-79d2-bbd6-00df68bca478".into(),
                    folder: cwd,
                    prompt,
                    composition,
                },
                folder,
            )
            .unwrap()
    } else {
        backend
            .launch(
                &LaunchRequest {
                    folder: cwd,
                    name: "a session".into(),
                    prompt,
                    composition,
                },
                folder,
            )
            .unwrap()
    }
}

/// `launch` with the hook's arguments on it, as the host starts it.
fn with_hook(backend: &CodexBackend, mut launch: Launch, folder: &LaunchFolder) -> Launch {
    let floti = PathBuf::from("C:/Floti & co/it's \"here\"/floti.exe");
    let given = backend
        .give(&HookCommand::new(&floti, &hook::CodexFormat), folder)
        .unwrap();
    launch.spec.args.extend(given.args);
    launch
}

/// Fresh and resumed, with Unicode, quoted paths and two overlays, the
/// whole launch fits as it starts, on this OS and under Windows' rules, and
/// every overlay's instructions, the tool approval and the hook are on it.
#[test]
fn a_fresh_or_resumed_launch_with_unicode_quotes_and_overlays_starts_whole() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    let backend = codex.backend();
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    for resume in [false, true] {
        let launch = with_hook(
            &backend,
            composed(&backend, &dirs, &folder, resume, "AGENT \"body\""),
            &folder,
        );
        let rules = [
            launcher::Native.command_line_rules(),
            launcher::command_line::CommandLineRules::WINDOWS,
        ];
        for rules in rules {
            launch
                .check_command_line(&backend, &rules, std::env::vars_os())
                .unwrap_or_else(|refused| panic!("resume {resume}: {refused}"));
        }
        let text = value_of(&launch.spec.args, "developer_instructions")
            .and_then(|value| value.as_str().map(str::to_owned))
            .expect("developer instructions");
        for marker in [
            "OVERLAY-0",
            "OVERLAY-1",
            "«quoted \"rules\"»",
            "🚀",
            "AGENT \"body\"",
        ] {
            assert!(text.contains(marker), "resume {resume}: {marker} in {text}");
        }
        for tool in ["browser_open", "browser_snapshot"] {
            assert_eq!(
                value_of(
                    &launch.spec.args,
                    &format!("mcp_servers.floti_browser.tools.{tool}.approval_mode")
                ),
                Some(toml::Value::String("approve".into())),
                "resume {resume}: {tool}"
            );
        }
        assert!(
            !words(&launch.spec.args)
                .iter()
                .any(|word| word.contains("secret-token")),
            "the token is never on the command line"
        );
        let words = words(&launch.spec.args);
        assert_eq!(
            words.last().map(String::as_str),
            Some("--dangerously-bypass-hook-trust"),
            "resume {resume}"
        );
        assert_eq!(
            words
                .iter()
                .filter(|word| word.starts_with("hooks."))
                .count(),
            HOOK_EVENTS.len()
        );
        if resume {
            assert!(words.iter().any(|word| word == "resume"));
        }
    }
}

/// A launch that fits until the hook's arguments go on is refused as it
/// would start, fresh or resumed, naming the instructions, the overlays
/// they came from and how much shorter it must be. Nothing is dropped from
/// it to make it fit.
#[test]
fn a_launch_the_hook_tips_past_windows_limit_is_refused_naming_what_to_shorten() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    let backend = codex.backend();
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    let rules = launcher::command_line::CommandLineRules::WINDOWS;
    let limit = launcher::command_line::WINDOWS_LINE - 1 - launcher::command_line::WINDOWS_ROOM;
    let length = |launch: &Launch| {
        launcher::command_line::windows_length(&launch.spec.program, &launch.spec.args)
    };
    for resume in [false, true] {
        // Sized so the launch lands halfway into what the hook adds.
        let bare = composed(&backend, &dirs, &folder, resume, "x");
        let hooked = with_hook(&backend, bare.clone(), &folder);
        let hook = length(&hooked) - length(&bare);
        let body = "x".repeat(1 + limit - length(&bare) - hook / 2);
        let bare = composed(&backend, &dirs, &folder, resume, &body);
        assert!(
            length(&bare) <= limit,
            "resume {resume}: fits without the hook"
        );
        bare.check_command_line(&backend, &rules, std::env::vars_os())
            .unwrap();

        let hooked = with_hook(&backend, bare.clone(), &folder);
        let refused = hooked
            .check_command_line(&backend, &rules, std::env::vars_os())
            .unwrap_err()
            .to_string();
        let over = length(&hooked) - limit;
        for part in [
            "Codex cannot start this session",
            "instructions",
            &format!("the projects {}", hooked.overlays.join(", ")),
            &format!("{over} characters too long"),
        ] {
            assert!(
                refused.contains(part),
                "resume {resume}: {part} in {refused}"
            );
        }
        assert_eq!(hooked.overlays.len(), 2, "both overlays are named");
        assert_eq!(
            hooked.spec.args.len(),
            bare.spec.args.len() + 2 * HOOK_EVENTS.len() + 1,
            "nothing was taken off"
        );
    }
}

/// Where one argument has a limit of its own (Linux), instructions past it
/// are refused naming them, though the whole would fit the total.
#[test]
fn instructions_past_what_one_argument_may_hold_are_refused_naming_them() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    let backend = codex.backend();
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    let launch = with_hook(
        &backend,
        composed(&backend, &dirs, &folder, false, &"x".repeat(140_000)),
        &folder,
    );
    let linux = launcher::command_line::CommandLineRules::Unix {
        total: 2 * 1024 * 1024,
        per_string: Some(131_072),
        pointer: 8,
    };
    let refused = launch
        .check_command_line(&backend, &linux, std::iter::empty())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("bytes too long for Codex") && refused.contains("instructions"),
        "{refused}"
    );
}

#[test]
fn an_allow_rule_names_a_familys_tool_one_by_one_or_not_at_all() {
    assert_eq!(named_tool("tool(floti-x/get)", "floti-x"), Some("get"));
    assert_eq!(named_tool("mcp__floti-x__get", "floti-x"), Some("get"));
    assert_eq!(named_tool("tool(floti-x/*)", "floti-x"), None);
    assert_eq!(named_tool("tool(floti-xy/get)", "floti-x"), None);
    assert_eq!(named_tool("read(src/**)", "floti-x"), None);
}

#[test]
fn it_says_what_it_reads_itself_and_where_its_credentials_are() {
    let dirs = TestDirs::new();
    let backend = backend(&dirs);
    let support = backend.workspace();
    assert_eq!(support.instruction_files, ["AGENTS.md"]);
    assert!(support.takes(WorkspacePart::Skills));
    assert!(
        !support.takes(WorkspacePart::Codex),
        "its own folder is not composed"
    );
    let home = dirs.folder("codex home");
    assert_eq!(
        backend.credential_paths(),
        [home.join("auth.json"), home.join(".sandbox-secrets")]
    );
    assert!(backend.sandbox_runs_workspace_actions());
    assert_eq!(backend.status_origin(), StatusOrigin::OwnReports);
    assert_eq!(
        backend.tool_rule("floti-browser", "browser_open"),
        "mcp__floti_browser__browser_open"
    );
}

#[test]
fn the_config_folder_is_codex_home_when_set_and_dot_codex_otherwise() {
    let mut env = UserEnv {
        home: Some(PathBuf::from("/home dir")),
        vars: Default::default(),
    };
    let found = CodexSettings::from_env(&env).unwrap();
    assert_eq!(found.config_dir, Path::new("/home dir").join(".codex"));
    assert!(!found.pass_config_dir);
    let elsewhere = std::env::current_dir().unwrap().join("codex home");
    env.vars
        .insert("CODEX_HOME".into(), elsewhere.clone().into_os_string());
    let found = CodexSettings::from_env(&env).unwrap();
    assert_eq!(found.config_dir, elsewhere);
    assert!(found.pass_config_dir);
}

// ---------------------------------------------------------------------------
// A Codex that does not answer
// ---------------------------------------------------------------------------

/// Polls `check` until it answers, within the shared patience.
fn polled<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = std::time::Instant::now() + crate::testkit::PATIENCE;
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what} within the patience"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether every process `pids` names has ended.
fn all_ended(pids: [u32; 2]) -> bool {
    use crate::platform::process_tree::{Native, ProcessTree};
    pids.iter()
        .all(|pid| Native.is_alive(*pid) == Knowable::Known(false))
}

/// The descriptor a host's welcome lists Codex with is made while a `codex
/// debug models` that never answers is still running: no model yet, and
/// the whole ladder for Codex to decide.
#[test]
fn a_catalog_codex_never_answers_holds_up_no_descriptor() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.hang_on_catalog();
    let backend = codex.backend();
    let descriptor = backend.capabilities();
    assert!(descriptor.models.is_empty(), "{:?}", descriptor.models);
    assert_eq!(descriptor.efforts, models::without_catalog());
    let pids = polled("the hung read's pids", || codex.hung_pids());
    assert!(
        !all_ended(pids),
        "the descriptor was made while Codex still ran"
    );
    // Ended here, so nothing outlives the test.
    use crate::platform::process_tree::{Ending, Native, ProcessTree};
    Native.end_tree(pids[0], Ending::Forced).unwrap();
    polled("the hung read ended", || all_ended(pids).then_some(()));
}

/// A launch waits for the catalog no longer than the ask's bound, and the
/// whole tree of a Codex that did not answer is ended, the process holding
/// its output with it. A Codex a loaded machine had not started by the bound
/// never hung, so it is asked again with twice the time until one has.
#[test]
fn a_catalog_codex_never_answers_is_given_up_at_the_bound_with_its_whole_tree_ended() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.hang_on_catalog();
    let mut within = Duration::from_secs(1);
    let (backend, pids) = polled("a read that hung before its bound", || {
        let mut settings = codex.settings();
        settings.ask_within = within;
        within *= 2;
        let backend = CodexBackend::new(settings);
        assert_eq!(backend.catalog(), None);
        codex.hung_pids().map(|pids| (backend, pids))
    });
    polled("the hung read's tree ended", || {
        all_ended(pids).then_some(())
    });
    // The effort refusal waits on the same read, and refuses nothing it
    // cannot know.
    assert_eq!(
        backend.effort_refused(Some("gpt-6-luna"), &EffortLevel::new("max")),
        None
    );
}

/// A catalog read that went unanswered is asked again once its retry is
/// due, and kept once Codex answers. A retried read can go unanswered too,
/// as one does when a loaded machine is slow to start Codex within the
/// bound; it is asked again in turn, until one answers.
#[test]
fn a_catalog_read_that_went_unanswered_is_asked_again() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    let executable = codex.program().as_os_str().to_owned();
    let env = vec![(
        OsString::from("CODEX_HOME"),
        codex.home().as_os_str().to_owned(),
    )];
    let identity = || FileIdentity::of(codex.program());
    let catalogs = catalogs::Catalogs::new(Duration::from_secs(1), Duration::ZERO);
    codex.hang_on_catalog();
    for read in ["the first read", "the read asked again"] {
        codex.forget_hung_pids();
        assert_eq!(
            catalogs.read(&executable, identity(), env.clone()),
            None,
            "{read}"
        );
        // A Codex ended at the bound before it got as far as hanging wrote
        // no pids; one that did has its whole tree ended.
        if let Some(pids) = codex.hung_pids() {
            polled("the hung read's tree ended", || {
                all_ended(pids).then_some(())
            });
        }
    }
    codex.answer_catalog();
    let read = polled("the catalog, asked again", || {
        catalogs.read(&executable, identity(), env.clone())
    });
    assert_eq!(read.listed(), ["gpt-6-luna", "gpt-5.6-luna"]);
}

// ---------------------------------------------------------------------------
// A Codex updated in place
// ---------------------------------------------------------------------------

/// A catalog with the one listed model `slug`, as `codex debug models`
/// prints it.
fn catalog_listing(slug: &str) -> serde_json::Value {
    serde_json::json!({ "models": [{
        "slug": slug,
        "visibility": "list",
        "priority": 1,
        "supported_reasoning_levels": [{ "effort": "low" }, { "effort": "high" }]
    }] })
}

/// An update in place keeps the executable's path and rewrites the file it
/// runs. While that file is unchanged the kept catalog is served and nothing
/// is run, whatever Codex would print now; once it changes, Codex is asked
/// its version again and the new version's catalog is read.
#[test]
fn a_catalog_is_read_again_only_when_the_file_codex_runs_changes() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    let executable = codex.program().as_os_str().to_owned();
    let identity = || FileIdentity::of(codex.program());
    let env = vec![(
        OsString::from("CODEX_HOME"),
        codex.home().as_os_str().to_owned(),
    )];
    let catalogs = catalogs::Catalogs::new(crate::agent::ask::ASK_WITHIN, Duration::ZERO);
    codex.report_version("0.177.2");
    codex.use_catalog(&catalog_listing("gpt-6.2"));
    let read = catalogs
        .read(&executable, identity(), env.clone())
        .expect("a catalog");
    assert_eq!(read.listed(), ["gpt-6.2"]);

    // The file is unchanged: no version is asked and the catalog stands,
    // though Codex would now report another version and catalog.
    codex.report_version("0.177.3");
    codex.use_catalog(&catalog_listing("gpt-6.3-astra"));
    let kept = catalogs
        .read(&executable, identity(), env.clone())
        .expect("a catalog");
    assert_eq!(kept.listed(), ["gpt-6.2"]);

    codex.update_in_place("0.177.3");
    let updated = catalogs
        .read(&executable, identity(), env.clone())
        .expect("a catalog");
    assert_eq!(updated.listed(), ["gpt-6.3-astra"]);

    // Written again at the same version (a reinstall): the version is asked,
    // it is the same, and the catalog read for it stands.
    codex.use_catalog(&catalog_listing("gpt-6.3-again"));
    codex.update_in_place("0.177.3");
    let reinstalled = catalogs
        .read(&executable, identity(), env)
        .expect("a catalog");
    assert_eq!(reinstalled.listed(), ["gpt-6.3-astra"]);
}

/// Opening the launcher asks the backend's choices ahead and waits for any
/// in flight: with Codex's file unchanged nothing is in flight and the kept
/// models are offered at once; after an update in place the next opening
/// offers the new version's, with no host restart.
#[test]
fn the_choices_are_read_again_after_an_update_in_place_and_not_before() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.report_version("0.177.2");
    codex.use_catalog(&catalog_listing("gpt-6.2"));
    let backend = codex.backend();
    let open_launcher = || {
        backend.read_choices_ahead();
        backend.choices_read_within(crate::testkit::PATIENCE);
        backend.capabilities().models
    };
    assert_eq!(open_launcher(), ["gpt-6.2"]);

    // Had anything run, it would have found 0.177.3, stopped serving the
    // kept catalog and held on reading the new one: the opening would wait
    // it out and offer no model. A read started is in flight before its
    // thread runs, so the wait cannot miss it.
    codex.report_version("0.177.3");
    codex.use_catalog(&catalog_listing("gpt-6.3-astra"));
    codex.hold_catalog();
    assert_eq!(open_launcher(), ["gpt-6.2"]);
    assert!(!codex.catalog_held(), "nothing was run");
    codex.release_catalog();

    codex.update_in_place("0.177.3");
    assert_eq!(open_launcher(), ["gpt-6.3-astra"]);
}

/// A version the host learns elsewhere (setup and the status checks ask
/// `codex --version` once the file it runs has changed) drops a catalog kept
/// for another at once: it is not served while the new one is read, and the
/// next descriptor lists the new version's models without a host restart.
#[test]
fn a_catalog_read_for_an_older_version_is_never_served_once_a_newer_one_is_reported() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.report_version("0.177.2");
    codex.use_catalog(&catalog_listing("gpt-6.2"));
    let backend = codex.backend();
    backend.read_choices_ahead();
    backend.choices_read_within(crate::testkit::PATIENCE);
    assert_eq!(backend.capabilities().models, ["gpt-6.2"]);

    codex.use_catalog(&catalog_listing("gpt-6.3-astra"));
    codex.update_in_place("0.177.3");
    assert_eq!(backend.version(None).as_deref(), Some("codex-cli 0.177.3"));
    let executable = backend
        .executable_found()
        .expect("the fake")
        .into_os_string();
    assert_eq!(backend.catalogs.known(&executable), None);

    backend.read_choices_ahead();
    backend.choices_read_within(crate::testkit::PATIENCE);
    assert_eq!(backend.capabilities().models, ["gpt-6.3-astra"]);
}

/// What a launch warns, what setup and doctor say of Codex, and the models
/// the launcher offers, for one backend as it is now.
struct Seen {
    launch_warnings: Vec<String>,
    setup_semver: Option<String>,
    setup_tested: bool,
    doctor: crate::this_computer::Finding,
    models: Vec<String>,
}

fn seen(backend: &CodexBackend, cwd: &Path, folder: &LaunchFolder) -> Seen {
    // The launch first, so its version is not one setup or doctor has just
    // asked for it.
    let launch_warnings = backend
        .launch(
            &LaunchRequest {
                folder: cwd.to_path_buf(),
                name: "a session".into(),
                prompt: None,
                composition: Composition::default(),
            },
            folder,
        )
        .expect("a launch")
        .warnings;
    backend.read_choices_ahead();
    backend.choices_read_within(crate::testkit::PATIENCE);
    let models = backend.capabilities().models;
    let status = crate::workspace::setup::backend_status(backend, None).expect("a status");
    let doctor = crate::this_computer::agent(
        "Codex",
        backend,
        Some(TESTED_VERSIONS),
        ShellFamily::PowerShell,
    );
    Seen {
        launch_warnings,
        setup_semver: status.semver,
        setup_tested: status.tested,
        doctor,
        models,
    }
}

/// Codex updated past the tested range in place, then downgraded below it,
/// keeping its path: each time the launch carries no version warning, while
/// setup and doctor name the version it runs now, and the launcher offers its catalog, with the
/// same backend and no host restart.
#[test]
fn an_update_or_downgrade_in_place_reaches_launches_setup_doctor_and_models_together() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.report_version("0.177.2");
    codex.use_catalog(&catalog_listing("gpt-6.2"));
    let backend = codex.backend();
    let cwd = dirs.folder("my project");
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();

    let tested = seen(&backend, &cwd, &folder);
    assert!(
        !tested.launch_warnings.iter().any(|w| w.contains("0.177")),
        "{:?}",
        tested.launch_warnings
    );
    assert_eq!(tested.setup_semver.as_deref(), Some("0.177.2"));
    assert!(tested.setup_tested);
    assert_eq!(tested.doctor, crate::this_computer::Finding::Fine);
    assert_eq!(tested.models, ["gpt-6.2"]);

    for (version, model, word) in [
        ("0.181.0", "gpt-6.4", "newer"),
        ("0.173.0", "gpt-6.1", "older"),
    ] {
        codex.use_catalog(&catalog_listing(model));
        codex.update_in_place(version);
        let now = seen(&backend, &cwd, &folder);
        assert!(
            !now.launch_warnings.iter().any(|w| w.contains(version)),
            "{version}: {:?}",
            now.launch_warnings
        );
        assert_eq!(now.setup_semver.as_deref(), Some(version));
        assert!(!now.setup_tested, "{version}");
        assert!(
            matches!(&now.doctor, crate::this_computer::Finding::Problem { problem, .. }
                if problem.contains(version) && problem.contains(word)),
            "{version}: {:?}",
            now.doctor
        );
        assert_eq!(now.models, [model], "{version}");
    }
}

/// While the file Codex runs is unchanged, the version a launch checks is
/// the one it was told, and nothing is run to ask again: a Codex that would
/// now say another version, or not answer at all, is not asked.
#[test]
fn the_version_a_launch_checks_is_kept_while_the_file_codex_runs_is_unchanged() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.report_version("0.177.2");
    let backend = codex.backend();
    assert_eq!(
        backend.version_check(),
        VersionCheck::Tested(Version(0, 177, 2))
    );

    codex.report_version("0.181.0");
    codex.hang_on_version();
    assert_eq!(
        backend.version_check(),
        VersionCheck::Tested(Version(0, 177, 2)),
        "asked again with the file unchanged"
    );
    codex.answer_version();
}

/// A Codex that does not say its version within the bound is Unknown, and
/// a launch goes ahead with no version warning; nothing of it is kept, so
/// the next launch asks again and finds the version once Codex answers. One a
/// loaded machine is slow to start is Unknown too, and asked again in turn.
#[test]
fn a_version_codex_did_not_say_in_time_is_asked_again() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.report_version("0.181.0");
    codex.hang_on_version();
    let mut settings = codex.settings();
    settings.ask_within = Duration::from_secs(1);
    let backend = CodexBackend::new(settings);
    assert_eq!(backend.version_check(), VersionCheck::Unknown);

    codex.answer_version();
    let found = polled("the version, asked again", || {
        Some(backend.version_check()).filter(|check| *check != VersionCheck::Unknown)
    });
    assert!(
        matches!(
            found,
            VersionCheck::Untested { version, .. } if version == Version(0, 181, 0)
        ),
        "{found:?}"
    );
}

/// A chosen executable that has gone is not asked, and a launch does not
/// run the one setup finds in its place: the version and catalog follow the
/// executable availability names.
#[test]
fn a_chosen_codex_that_has_gone_is_not_replaced_by_the_one_found() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    let backend = codex.backend();
    let gone = dirs.folder("removed").join("codex.cmd");
    backend.use_executable(Some(gone.clone()));
    assert_eq!(backend.executable_found(), None);
    assert_eq!(backend.version_check(), VersionCheck::Unknown);
    assert_eq!(backend.executable_now(), gone.into_os_string());

    backend.use_executable(None);
    assert_eq!(backend.executable_found().as_deref(), Some(codex.program()));
}

// ---------------------------------------------------------------------------
// Codex's own effort levels
// ---------------------------------------------------------------------------

/// A catalog whose models take Codex's levels past max: `ultra` on one,
/// `persistent` too on another, and a narrow one.
fn catalog_past_max() -> serde_json::Value {
    let model = |slug: &str, priority: u32, efforts: &[&str]| {
        serde_json::json!({
            "slug": slug,
            "visibility": "list",
            "priority": priority,
            "supported_reasoning_levels": efforts
                .iter()
                .map(|effort| serde_json::json!({ "effort": effort }))
                .collect::<Vec<_>>(),
        })
    };
    serde_json::json!({ "models": [
        model("gpt-6.2-astra", 1, &["low", "medium", "high", "xhigh", "max", "ultra"]),
        model("gpt-6.3-astra", 2, &["low", "medium", "high", "xhigh", "max", "ultra", "persistent"]),
        model("gpt-6.3-mini", 3, &["low", "medium"]),
    ] })
}

fn words_of(levels: &[EffortLevel]) -> Vec<&str> {
    levels.iter().map(EffortLevel::as_str).collect()
}

/// The descriptor offers Codex's own words, and each model's own levels:
/// low..ultra on one, persistent too on another.
#[test]
fn codexs_descriptor_offers_each_models_own_levels_past_max() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.use_catalog(&catalog_past_max());
    let backend = codex.backend();
    backend.read_choices_ahead();
    backend.choices_read_within(crate::testkit::PATIENCE);
    let descriptor = backend.capabilities();
    assert_eq!(
        words_of(&descriptor.efforts),
        [
            "low",
            "medium",
            "high",
            "xhigh",
            "max",
            "ultra",
            "persistent"
        ]
    );
    assert_eq!(
        words_of(descriptor.efforts_of(Some("gpt-6.2-astra"))),
        ["low", "medium", "high", "xhigh", "max", "ultra"]
    );
    assert_eq!(
        words_of(descriptor.efforts_of(Some("gpt-6.3-astra"))),
        [
            "low",
            "medium",
            "high",
            "xhigh",
            "max",
            "ultra",
            "persistent"
        ]
    );
    assert_eq!(
        words_of(descriptor.efforts_of(Some("gpt-6.3-mini"))),
        ["low", "medium"]
    );
}

/// Ultra reaches Codex as `model_reasoning_effort`; a level the model lacks
/// is refused naming both.
#[test]
fn a_level_past_max_launches_codex_with_it_and_one_the_model_lacks_is_refused() {
    let dirs = TestDirs::new();
    let codex = crate::testkit::FakeCodex::install(&dirs);
    codex.use_catalog(&catalog_past_max());
    let backend = codex.backend();
    let cwd = dirs.folder("my project");
    let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
    let launch_with = |model: &str, effort: &str| {
        backend.launch(
            &LaunchRequest {
                folder: cwd.clone(),
                name: "a session".into(),
                prompt: None,
                composition: Composition {
                    model: Some(model.into()),
                    effort: Some(EffortLevel::new(effort)),
                    ..Composition::default()
                },
            },
            &folder,
        )
    };
    let launched = launch_with("gpt-6.3-astra", "ultra").unwrap();
    assert_eq!(
        value_of(&launched.spec.args, "model_reasoning_effort"),
        Some(toml::Value::String("ultra".into()))
    );
    let refused = launch_with("gpt-6.3-mini", "ultra")
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("gpt-6.3-mini")
            && refused.contains("ultra")
            && refused.contains("low, medium"),
        "{refused}"
    );
}

#[test]
fn its_instructions_name_no_floti_command_that_its_sandbox_would_refuse() {
    let dirs = TestDirs::new();
    let backend = backend(&dirs);
    let text = backend
        .floti_instructions(&first_message::plain_session())
        .expect("Floti's sections");
    assert!(!text.contains("`floti "), "{text}");
}

#[test]
fn what_floti_adds_to_a_plain_session_is_within_its_budget() {
    let dirs = TestDirs::new();
    let backend = backend(&dirs);
    let layer = PortableLayer {
        shipped: vec![first_message::skill_entry()],
        ..PortableLayer::read(&[], &dirs.folder("my project"))
    };
    let text = launch_instructions(&backend, &layer, &first_message::plain_session())
        .expect("instructions");
    assert!(text.starts_with("# Skills\n"), "{text}");
    // 700 tokens of 4.1 characters. Beside the sections Codex shows a line of its own for each server.
    let servers = first_message::servers(|name, line| format!("- mcp__{name}: {line}"));
    first_message::within(2_870, &[&text, &servers]);
}

#[test]
fn enter_during_a_turn_steers_it() {
    let input = backend(&TestDirs::new()).input().unwrap();
    let keys = input.during_turn.expect("it takes a text then");
    assert_eq!((keys.enter, keys.read_now), (b"\r".to_vec(), None));
}
