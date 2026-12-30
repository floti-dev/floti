use super::*;
use crate::agent::shipped_skills::ShippedSkills;
use crate::agent::workspace::SkillEntry;
use crate::platform::links::is_link;
use crate::testkit::TestDirs;

fn server(name: &str) -> AgentToolServer {
    AgentToolServer {
        name: name.into(),
        description: String::new(),
        url: format!("http://127.0.0.1:9/mcp/{name}"),
        token: "a-session-token".into(),
        allowed_tools: Vec::new(),
        allowed_commands: Vec::new(),
    }
}

#[test]
fn hooks_run_floti_at_each_event_with_pre_tool_use_matching_every_tool() {
    let hooks = hooks_json("floti hook antigravity", &super::super::HOOK_EVENTS);
    let floti = &hooks["floti"];
    for event in ["SessionStart", "PreInvocation", "Stop"] {
        assert_eq!(floti[event][0]["type"], "command", "{event}");
        assert_eq!(floti[event][0]["command"], "floti hook antigravity");
        assert_eq!(floti[event][0]["timeout"], HOOK_TIMEOUT_SECS);
    }
    assert_eq!(floti["PreToolUse"][0]["matcher"], "*");
    assert_eq!(
        floti["PreToolUse"][0]["hooks"][0]["command"],
        "floti hook antigravity"
    );
}

#[test]
fn each_family_carries_the_token_in_its_header() {
    let config = mcp_config(&[server("floti-browser"), server("floti-agents")]);
    let browser = &config["mcpServers"]["floti-browser"];
    assert_eq!(browser["url"], "http://127.0.0.1:9/mcp/floti-browser");
    assert_eq!(
        browser["headers"]["Authorization"],
        "Bearer a-session-token"
    );
    assert!(config["mcpServers"]["floti-agents"].is_object());
}

/// An absolute folder on this OS, written as a rule writes it.
fn folder(name: &str) -> String {
    std::env::temp_dir()
        .join(name)
        .to_string_lossy()
        .into_owned()
}

#[test]
fn only_the_spellings_agy_was_measured_to_hold_reach_its_settings() {
    let spelled = |effect: Effect, text: &str| agy_rule(effect, &Rule::parse(text).unwrap());
    let secret = folder("secret");
    let sep = std::path::MAIN_SEPARATOR;
    // Measured: an exact command line, an absolute file or folder (a
    // folder's `**` dropped, since the folder covers all under it), and one
    // tool, denied; one tool allowed.
    for (effect, rule, written) in [
        (
            Effect::Deny,
            "command(rm -rf build)".to_owned(),
            "command(rm -rf build)".to_owned(),
        ),
        (
            Effect::Deny,
            "Bash(make)".to_owned(),
            "command(make)".to_owned(),
        ),
        (
            Effect::Deny,
            format!("read({secret})"),
            format!("read_file({secret})"),
        ),
        (
            Effect::Deny,
            format!("read({secret}{sep}**)"),
            format!("read_file({secret})"),
        ),
        (
            Effect::Deny,
            format!("write({secret}/**)"),
            format!("write_file({secret})"),
        ),
        (
            Effect::Deny,
            "tool(floti-browser/browser_tabs)".to_owned(),
            "mcp(floti-browser/browser_tabs)".to_owned(),
        ),
        (
            Effect::Allow,
            "tool(floti-browser/browser_tabs)".to_owned(),
            "mcp(floti-browser/browser_tabs)".to_owned(),
        ),
        (
            Effect::Allow,
            "mcp__floti-agents__agents_start".to_owned(),
            "mcp(floti-agents/agents_start)".to_owned(),
        ),
    ] {
        assert_eq!(spelled(effect, &rule), Some(written), "{effect:?} {rule}");
    }
    // agy accepts these and they match nothing, or it has no spelling: the
    // hook alone decides them.
    for (effect, rule) in [
        (Effect::Deny, "command(rm *)".to_owned()),
        (Effect::Deny, "Bash(git push:*)".to_owned()),
        (Effect::Allow, "command(git status)".to_owned()),
        (Effect::Deny, "read(.env*)".to_owned()),
        (Effect::Deny, "read(notes.txt)".to_owned()),
        (Effect::Deny, format!("read({secret}{sep}*.txt)")),
        (Effect::Deny, "write(**/x)".to_owned()),
        (Effect::Allow, format!("write({secret})")),
        (Effect::Deny, "web(*.example.com)".to_owned()),
        (Effect::Deny, "web(fetch)".to_owned()),
        (Effect::Deny, "web(search)".to_owned()),
        (Effect::Allow, "tool(floti-browser/*)".to_owned()),
        (Effect::Deny, "tool(Read)".to_owned()),
    ] {
        assert_eq!(spelled(effect, &rule), None, "{effect:?} {rule}");
    }
}

/// A project reached through a link (a junction on Windows) is trusted
/// both as the host was given it and as the folder it resolves to, plainly
/// spelled; one that is no link is trusted once.
#[test]
fn a_folder_reached_through_a_link_is_trusted_as_given_and_as_it_resolves() {
    let dirs = TestDirs::new();
    let real = dirs.folder("real projects/my app");
    let linked = dirs.root().join("linked projects");
    Links
        .link_folder(&dirs.root().join("real projects"), &linked)
        .unwrap();
    let through = linked.join("my app");
    let resolved = plain(&std::fs::canonicalize(&real).unwrap())
        .to_string_lossy()
        .into_owned();
    assert!(!resolved.starts_with(r"\\?\"), "{resolved}");

    let trusted = trusted_folders(&through);
    assert_eq!(
        trusted,
        [through.to_string_lossy().into_owned(), resolved.clone()]
    );
    let written = settings(
        &through,
        PermissionMode::Manual,
        &RuleSet::default(),
        &SavedPermissions::default(),
    );
    assert_eq!(written["trustedWorkspaces"], json!(trusted));

    // A folder already spelled as it resolves is trusted once.
    assert_eq!(
        trusted_folders(Path::new(&resolved)),
        std::slice::from_ref(&resolved)
    );
    Links.unlink_folder(&linked).unwrap();
}

#[test]
fn settings_trust_the_folder_hold_the_measured_rules_and_keep_screens_off() {
    let rules = RuleSet::parse(&format!(
        "allow: command(git status *), tool(floti-sessions/sessions_list)\n\
             deny: command(rm -rf build), command(rm *), write({}/**), web(search)",
        folder("launch")
    ))
    .unwrap();
    let cwd = Path::new("/work/my app");
    let none = SavedPermissions::default();
    let manual = settings(cwd, PermissionMode::Manual, &rules, &none);
    assert_eq!(manual["trustedWorkspaces"], json!(["/work/my app"]));
    assert_eq!(manual["agentMode"], "");
    assert_eq!(
        manual["permissions"]["deny"],
        json!([
            "command(rm -rf build)",
            format!("write_file({})", folder("launch"))
        ])
    );
    assert_eq!(
        manual["permissions"]["allow"],
        json!(["mcp(floti-sessions/sessions_list)"])
    );
    for off in ["agentViewOnStart", "showFeedbackSurvey", "showTips"] {
        assert_eq!(manual[off], false, "{off}");
    }
    // A mode agy names on its command line is not set again here.
    for mode in [
        PermissionMode::Plan,
        PermissionMode::AcceptEdits,
        PermissionMode::Auto,
    ] {
        assert!(
            settings(cwd, mode, &rules, &none)
                .get("agentMode")
                .is_none()
        );
    }
    for mode in [PermissionMode::DontAsk, PermissionMode::BypassPermissions] {
        assert_eq!(settings(cwd, mode, &rules, &none)["agentMode"], "");
    }
}

#[test]
fn the_users_saved_rules_come_first_as_spelled_none_twice_and_a_launchs_deny_stands() {
    let rules = RuleSet::parse(
        "allow: tool(floti-sessions/sessions_list), tool(floti-sessions/profiles)\n\
             deny: tool(tracker/remove), command(rm -rf build)",
    )
    .unwrap();
    let texts = |list: &[&str]| list.iter().map(|text| (*text).to_owned()).collect();
    let saved = SavedPermissions {
        allow: texts(&[
            "command(git  status)",
            "mcp(tracker/remove)",
            "mcp(floti-sessions/sessions_list)",
            "a future kind [x",
            "command(git  status)",
        ]),
        deny: texts(&["command(rm -rf build)", "mcp(floti-sessions/profiles)"]),
    };
    let written = settings(
        Path::new("/work/my app"),
        PermissionMode::Auto,
        &rules,
        &saved,
    );
    assert_eq!(
        written["permissions"],
        json!({
            "allow": [
                "command(git  status)",
                "mcp(tracker/remove)",
                "mcp(floti-sessions/sessions_list)",
                "a future kind [x",
                "mcp(floti-sessions/profiles)",
            ],
            "deny": [
                "command(rm -rf build)",
                "mcp(floti-sessions/profiles)",
                "mcp(tracker/remove)",
            ],
        })
    );
}

#[test]
fn the_command_line_names_no_server_the_folder_its_settings_the_mode_and_the_prompt() {
    let text = |args: Vec<OsString>| -> Vec<String> {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    };
    let folder = Path::new("/launch one");
    let file = folder.join(SETTINGS_FILE);
    assert_eq!(
        text(argv(folder, &file, PermissionMode::Plan, Some("Do it."))),
        [
            "--no-server",
            "--add-dir",
            "/launch one",
            "--settings",
            &file.to_string_lossy(),
            "--mode",
            "plan",
            "-i",
            "Do it."
        ]
    );
    assert_eq!(
        text(argv(folder, &file, PermissionMode::Manual, None)).len(),
        5
    );
}

#[test]
fn long_instructions_are_cut_into_rule_files_under_agys_cap_on_line_ends() {
    let line = format!("{}\n", "x".repeat(99));
    let instructions = line.repeat(500);
    let files = rule_files(&instructions);
    assert_eq!(files.len(), 3);
    for file in &files {
        assert!(file.starts_with("---\ntrigger: always_on\n---\n\n"));
        assert!(file.len() < 24_000);
    }
    let body: String = files
        .iter()
        .map(|file| file.trim_start_matches("---\ntrigger: always_on\n---\n\n"))
        .collect();
    assert_eq!(body, instructions);
    assert!(rule_files("").is_empty());
    assert_eq!(rule_file_name(0), "floti.md");
    assert_eq!(rule_file_name(1), "floti-2.md");
}

#[test]
fn a_launch_writes_tools_owner_only_rules_linked_skills_and_settings() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("launches/launch one");
    let overlay = dirs.folder("shared tools");
    let skill = overlay.join(".agents").join("skills").join("plan");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: plan\ndescription: Plan first.\n---\n",
    )
    .unwrap();
    let cwd = dirs.folder("my app");
    let layer = PortableLayer::read(std::slice::from_ref(&overlay), &cwd).walked_from(cwd.clone());
    let rules = RuleSet::parse("deny: command(rm -rf build)").unwrap();
    let written = write(
        &folder,
        &Contents {
            cwd: &cwd,
            mode: PermissionMode::Manual,
            rules: &rules,
            saved: &SavedPermissions::default(),
            servers: &[server("floti-sessions")],
            instructions: Some("# Agent: briefed\n\nAnswer in one line.\n"),
            layer: &layer,
        },
    )
    .unwrap();
    assert_eq!(written.settings, folder.join(SETTINGS_FILE));
    assert!(PrivateNative.owner_only(&written.settings).unwrap());
    let settings: Value =
        serde_json::from_str(&std::fs::read_to_string(&written.settings).unwrap()).unwrap();
    assert_eq!(
        settings["permissions"]["deny"],
        json!(["command(rm -rf build)"])
    );

    let mcp = folder.join(".agents").join("mcp_config.json");
    assert!(PrivateNative.owner_only(&mcp).unwrap());
    assert!(
        std::fs::read_to_string(&mcp)
            .unwrap()
            .contains("Bearer a-session-token")
    );

    let rule = std::fs::read_to_string(folder.join(".agents/rules/floti.md")).unwrap();
    assert!(rule.starts_with("---\ntrigger: always_on\n---"));
    assert!(rule.contains("Answer in one line."));

    let linked = folder.join(".agents").join("skills").join("plan");
    assert!(is_link(&linked));
    assert!(linked.join("SKILL.md").is_file());
}

#[test]
fn a_shipped_skill_is_linked_unless_a_project_has_one_by_its_name() {
    let dirs = TestDirs::new();
    let cwd = dirs.folder("my app");
    let skill = |folder: PathBuf| {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("SKILL.md"), "---\nname: floti-artifacts\n---\n").unwrap();
        SkillEntry::read("floti-artifacts".to_owned(), &folder).unwrap()
    };
    let shipped = ShippedSkills {
        plugin: dirs.folder("floti-app"),
        skills: vec![skill(
            dirs.folder("floti-app").join("skills/floti-artifacts"),
        )],
    };
    let overlay = dirs.folder("shared tools");
    skill(overlay.join(".agents/skills/floti-artifacts"));

    let resolved = |path: &Path| std::fs::canonicalize(path).unwrap();
    let linked = |name: &str, overlays: &[PathBuf]| {
        let layer = PortableLayer::read(overlays, &cwd)
            .walked_from(cwd.clone())
            .with_shipped(Some(&shipped));
        let folder = dirs.folder(name);
        let links = link_skills(&folder, &layer).unwrap();
        // Each link is answered once, whoever's skill it leads to.
        assert_eq!(
            links,
            [Path::new(".agents").join("skills").join("floti-artifacts")]
        );
        resolved(&folder.join(&links[0]))
    };
    assert_eq!(
        linked("launches/one", &[]),
        resolved(&dirs.root().join("floti-app/skills/floti-artifacts"))
    );
    assert_eq!(
        linked("launches/two", std::slice::from_ref(&overlay)),
        resolved(&overlay.join(".agents/skills/floti-artifacts"))
    );
}

/// Writes `text` as `project`'s `.agents/mcp_config.json`.
fn workspace_mcp(project: &Path, text: &str) {
    let agents = project.join(".agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(agents.join("mcp_config.json"), text).unwrap();
}

#[test]
fn a_workspaces_servers_go_beside_flotis_as_written_and_flotis_win_a_name() {
    let workspace = json!({
        "tracker": { "command": "node", "args": ["tracker.js"], "env": { "LEVEL": "1" } },
        "floti-agents": { "url": "http://example.com/not-floti" },
    });
    let Value::Object(workspace) = workspace else {
        unreachable!()
    };
    let config = with_workspace_servers(&[server("floti-agents")], workspace);
    let servers = &config["mcpServers"];
    assert_eq!(
        servers["tracker"],
        json!({ "command": "node", "args": ["tracker.js"], "env": { "LEVEL": "1" } })
    );
    assert_eq!(
        servers["floti-agents"]["url"],
        "http://127.0.0.1:9/mcp/floti-agents"
    );
    assert_eq!(servers.as_object().unwrap().len(), 2);
}

#[test]
fn only_projects_agys_walk_stops_short_of_give_servers_and_a_bad_file_gives_none() {
    let dirs = TestDirs::new();
    let workspace = dirs.folder("my workspace");
    workspace_mcp(
        &workspace,
        r#"{ "mcpServers": { "tracker": { "command": "node" } } }"#,
    );
    let repo = dirs.folder("my workspace/repos/x");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    workspace_mcp(
        &repo,
        r#"{ "mcpServers": { "repo-own": { "command": "node" } } }"#,
    );
    let broken = dirs.folder("broken");
    workspace_mcp(&broken, "{ not json");
    let listless = dirs.folder("listless");
    workspace_mcp(&listless, r#"{ "mcpServers": ["tracker"] }"#);

    let overlays = [workspace.clone(), broken, listless];
    let layer = PortableLayer::read(&overlays, &repo).walked_from(repo.clone());
    let servers = unwalked_servers(&layer);
    // The repository's own file is agy's to read; the workspace's is not.
    assert_eq!(servers.keys().collect::<Vec<_>>(), ["tracker"]);

    let at_root = PortableLayer::read(&overlays[..1], &workspace).walked_from(workspace.clone());
    assert!(unwalked_servers(&at_root).is_empty());
}
