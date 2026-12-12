//! Codex's config source over a fixture `CODEX_HOME` and project: what is
//! listed and how it is named, that a credential is never listed or opened,
//! the effective view a launch would be given, and where a file goes in a
//! project.

use std::path::Path;

use floti_protocol::channels::workspace::{ConfigFileKind, EffectiveSource, McpScope};

use super::super::{CodexBackend, CodexSettings};
use super::*;
use crate::agent::{AgentBackend, ConfigSource};
use crate::agent_config::EffectiveInput;
use crate::testkit::TestDirs;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn backend(home: &Path) -> CodexBackend {
    CodexBackend::new(CodexSettings {
        program: "floti-no-such-codex".into(),
        config_dir: home.to_path_buf(),
        pass_config_dir: true,
        search_first: Vec::new(),
        path: None,
        ask_within: crate::agent::ask::ASK_WITHIN,
    })
}

/// A `CODEX_HOME` with one of everything Codex keeps there, the working
/// storage beside it, and its credentials.
fn codex_home(dirs: &TestDirs) -> std::path::PathBuf {
    let home = dirs.folder("codex home");
    put(&home.join("AGENTS.md"), "# mine\n");
    put(
        &home.join("config.toml"),
        "model = \"a-model\"\n\
         [tui]\nstatus_line = [\"model\"]\n\
         [mcp_servers.docs]\ncommand = \"docs-server\"\nargs = [\"--stdio\"]\n\
         [mcp_servers.docs.env]\nDOCS_TOKEN = \"do-not-show\"\n\
         [mcp_servers.search]\nurl = \"https://search.example.com/mcp\"\nbearer_token = \"do-not-show\"\n",
    );
    put(
        &home.join("skills/review/SKILL.md"),
        "---\nname: review\ndescription: Reviews a change.\n---\n",
    );
    put(&home.join("skills/review/checklist.md"), "- one\n");
    put(
        &home.join("skills/.system/builtin/SKILL.md"),
        "---\nname: builtin\n---\n",
    );
    put(
        &home.join("prompts/draft.md"),
        "---\ndescription: Drafts a note.\n---\nWrite it.\n",
    );
    put(
        &home.join("agents/reviewer.toml"),
        "name = \"reviewer\"\ndescription = \"Reviews code.\"\ndeveloper_instructions = \"Be thorough.\"\n",
    );
    put(
        &home.join("rules/default.rules"),
        "prefix_rule(pattern = [\"ls\"])\n",
    );
    // Working storage and credentials: never configuration.
    put(&home.join("sessions/2026/12/12/rollout.jsonl"), "{}\n");
    put(&home.join("history.jsonl"), "{}\n");
    put(&home.join("auth.json"), "{\"secret\":true}");
    put(&home.join(".sandbox-secrets/key"), "secret");
    home
}

fn rows(
    files: &[floti_protocol::channels::workspace::ConfigFile],
) -> Vec<(ConfigFileKind, &str, &str)> {
    files
        .iter()
        .map(|file| (file.kind, file.name.as_str(), file.rel_path.as_str()))
        .collect()
}

#[test]
fn the_user_folder_lists_what_codex_keeps_there_named_as_codex_addresses_it() {
    let dirs = TestDirs::new();
    let home = codex_home(&dirs);
    let codex = backend(&home);

    let files = codex.config_files(None).unwrap();
    assert_eq!(
        rows(&files),
        [
            (ConfigFileKind::AgentsMd, "AGENTS.md", "AGENTS.md"),
            (ConfigFileKind::Settings, "config.toml", "config.toml"),
            (ConfigFileKind::Skill, "review", "skills/review/SKILL.md"),
            (ConfigFileKind::Command, "prompts:draft", "prompts/draft.md"),
            (ConfigFileKind::Agent, "reviewer", "agents/reviewer.toml"),
            (ConfigFileKind::Rule, "default", "rules/default.rules"),
            (
                ConfigFileKind::Other,
                "review/checklist.md",
                "skills/review/checklist.md"
            ),
        ]
    );
    let described = |name: &str| {
        files
            .iter()
            .find(|file| file.name == name)
            .and_then(|file| file.description.as_deref())
    };
    assert_eq!(described("review"), Some("Reviews a change."));
    assert_eq!(described("prompts:draft"), Some("Drafts a note."));
    assert_eq!(described("reviewer"), Some("Reviews code."));
    assert!(files.iter().all(|file| !file.binary), "{files:?}");
}

#[test]
fn no_credential_is_listed_and_no_credential_is_opened() {
    let dirs = TestDirs::new();
    let home = codex_home(&dirs);
    let codex = backend(&home);
    let credentials = codex.credential_paths();
    assert!(credentials.contains(&home.join("auth.json")));

    for file in codex.config_files(None).unwrap() {
        let path = Path::new(&file.path);
        assert!(
            !credentials
                .iter()
                .any(|credential| path.starts_with(credential)),
            "{} is a credential",
            file.path
        );
    }

    // A credential inside a place Codex keeps configuration is skipped by
    // name, before its head is read for a description.
    let rule = home.join("rules").join("default.rules");
    let listing = Listing {
        base: &home,
        credentials: std::slice::from_ref(&rule),
    };
    assert_eq!(
        listing.file(&rule, ConfigFileKind::Rule, "default".into()),
        None
    );
}

#[test]
fn a_project_lists_its_agents_md_shared_skills_and_its_own_codex_folder() {
    let dirs = TestDirs::new();
    let home = dirs.folder("empty codex home");
    let project = dirs.folder("my project");
    put(&project.join("AGENTS.md"), "# project\n");
    put(
        &project.join(".agents/skills/plan/SKILL.md"),
        "---\ndescription: Plans.\n---\n",
    );
    put(&project.join(".codex/config.toml"), "model = \"other\"\n");
    put(
        &project.join(".codex/agents/helper.toml"),
        "description = \"Helps.\"\n",
    );
    put(&project.join(".codex/rules/project.rules"), "\n");
    // Claude Code's, not Codex's.
    put(&project.join(".claude/skills/think/SKILL.md"), "---\n---\n");
    put(&project.join("CLAUDE.md"), "# claude\n");

    let files = backend(&home).config_files(Some(&project)).unwrap();
    assert_eq!(
        rows(&files),
        [
            (ConfigFileKind::AgentsMd, "AGENTS.md", "AGENTS.md"),
            (
                ConfigFileKind::Settings,
                "config.toml",
                ".codex/config.toml"
            ),
            (
                ConfigFileKind::Skill,
                "plan",
                ".agents/skills/plan/SKILL.md"
            ),
            (ConfigFileKind::Agent, "helper", ".codex/agents/helper.toml"),
            (
                ConfigFileKind::Rule,
                "project",
                ".codex/rules/project.rules"
            ),
        ]
    );
    for file in &files {
        assert_eq!(Path::new(&file.path), project.join(&file.rel_path));
    }
}

#[test]
fn a_missing_codex_home_lists_nothing_and_says_where_codex_keeps_its_config() {
    let dirs = TestDirs::new();
    let home = dirs.root().join("never made");
    let codex = backend(&home);
    assert!(codex.config_files(None).unwrap().is_empty());
    let config = ConfigSource::agent_config(&codex).unwrap();
    assert_eq!(config.config_dir, home);
    assert_eq!(config.global_config, home.join("config.toml"));
}

#[test]
fn the_effective_view_is_what_a_codex_launch_would_be_given() {
    let dirs = TestDirs::new();
    let home = codex_home(&dirs);
    let project = dirs.folder("my project");
    let overlay = dirs.folder("shared kit");
    put(&project.join("AGENTS.md"), "# project\n");
    put(&project.join(".agents/skills/plan/SKILL.md"), "---\n---\n");
    put(&project.join(".codex/agents/helper.toml"), "\n");
    put(
        &project.join(".codex/config.toml"),
        "model = \"project-model\"\n[mcp_servers.docs]\ncommand = \"project-docs\"\n",
    );
    put(&overlay.join("AGENTS.md"), "# kit\n");
    put(&overlay.join(".agents/skills/lint/SKILL.md"), "---\n---\n");
    let codex = backend(&home);

    let view = codex
        .effective_view(&EffectiveInput {
            cwd: project.clone(),
            overlays: vec![overlay.clone()],
            ..EffectiveInput::default()
        })
        .unwrap();

    let names = |entries: &[floti_protocol::channels::workspace::EffectiveEntry]| {
        entries
            .iter()
            .map(|entry| (entry.invocation.clone(), entry.source))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&view.skills),
        [
            ("lint".to_owned(), EffectiveSource::Overlay),
            ("plan".to_owned(), EffectiveSource::Cwd),
            ("review".to_owned(), EffectiveSource::User),
        ]
    );
    assert_eq!(
        names(&view.commands),
        [("prompts:draft".to_owned(), EffectiveSource::User)]
    );
    assert_eq!(
        names(&view.agents),
        [
            ("helper".to_owned(), EffectiveSource::Cwd),
            ("reviewer".to_owned(), EffectiveSource::User),
        ]
    );
    assert_eq!(view.overlays.len(), 1);
    assert_eq!(view.overlays[0].skills, 1);

    // The project is not trusted, so its server would not load, and it
    // shadows the user's of the same name.
    let servers: Vec<(&str, McpScope, Option<bool>, Option<&str>)> = view
        .mcp_servers
        .iter()
        .map(|server| {
            (
                server.name.as_str(),
                server.scope,
                server.approved,
                server.shadowed_by.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        servers,
        [
            ("docs", McpScope::Project, Some(false), None),
            ("docs", McpScope::User, None, Some("project")),
            ("search", McpScope::User, None, None),
        ]
    );
    let search = &view.mcp_servers[2];
    assert_eq!(search.transport, "http");
    for server in &view.mcp_servers {
        assert!(!server.config.contains("do-not-show"), "{}", server.config);
    }

    let model = view.settings.iter().find(|s| s.key == "model").unwrap();
    assert_eq!(model.value, "\"project-model\"");
    assert_eq!(model.winner, SettingsLayerKind::Project);
    assert!(model.overridden);
    assert!(
        view.settings
            .iter()
            .all(|setting| !setting.key.starts_with("mcp_servers")),
        "{:?}",
        view.settings
    );

    let read: Vec<&str> = view
        .instructions
        .iter()
        .map(|instruction| instruction.origin.as_str())
        .collect();
    assert_eq!(
        read,
        [
            home.display().to_string(),
            project.display().to_string(),
            overlay.display().to_string()
        ]
    );
}

#[test]
fn a_project_the_user_trusted_loads_its_servers() {
    let dirs = TestDirs::new();
    let home = dirs.folder("codex home");
    let project = dirs.folder("trusted project");
    // Written as Codex writes it on Windows, with the long-path prefix.
    let key = if cfg!(windows) {
        format!(r"\\?\{}", project.display())
    } else {
        project.display().to_string()
    };
    put(
        &home.join("config.toml"),
        &format!("[projects.'{key}']\ntrust_level = \"trusted\"\n"),
    );
    put(
        &project.join(".codex/config.toml"),
        "[mcp_servers.local]\ncommand = \"local-server\"\n",
    );

    let view = backend(&home)
        .effective_view(&EffectiveInput {
            cwd: project,
            ..EffectiveInput::default()
        })
        .unwrap();
    assert_eq!(view.mcp_servers.len(), 1);
    assert_eq!(view.mcp_servers[0].approved, Some(true));
    assert!(view.settings.iter().all(|s| !s.key.starts_with("projects")));
}

#[test]
fn a_config_that_is_not_toml_is_a_warning_not_a_failure() {
    let dirs = TestDirs::new();
    let home = dirs.folder("codex home");
    put(&home.join("config.toml"), "model = \n");
    let view = backend(&home)
        .effective_view(&EffectiveInput {
            cwd: dirs.folder("anywhere"),
            ..EffectiveInput::default()
        })
        .unwrap();
    assert!(view.settings_layers[1].error.is_some());
    assert!(
        view.warnings
            .iter()
            .any(|warning| warning.contains("not valid TOML")),
        "{:?}",
        view.warnings
    );
}

#[test]
fn a_file_of_codex_home_goes_where_a_project_keeps_it_for_codex() {
    for (from, to) in [
        ("AGENTS.md", Some("AGENTS.md")),
        ("config.toml", None),
        (
            "skills/review/SKILL.md",
            Some(".agents/skills/review/SKILL.md"),
        ),
        (
            "skills/review/checklist.md",
            Some(".agents/skills/review/checklist.md"),
        ),
        ("agents/reviewer.toml", Some(".codex/agents/reviewer.toml")),
        ("rules/default.rules", Some(".codex/rules/default.rules")),
        ("prompts/draft.md", None),
        ("auth.json", None),
        ("history.jsonl", None),
    ] {
        assert_eq!(in_project(from).as_deref(), to, "{from}");
    }
}

#[test]
fn the_users_own_config_toml_is_kept_out_of_templates_and_says_why() {
    let reason = kept_out("config.toml").expect("config.toml is kept out");
    assert!(reason.contains("secrets"), "{reason}");
    for kept in [
        "AGENTS.md",
        "skills/review/SKILL.md",
        "agents/reviewer.toml",
        "rules/default.rules",
        "skills/config.toml",
    ] {
        assert_eq!(kept_out(kept), None, "{kept}");
    }
}

#[test]
fn the_effective_view_shows_only_allowed_settings_and_never_a_secret() {
    let dirs = TestDirs::new();
    let home = dirs.folder("codex home");
    let project = dirs.folder("project");
    // A secret in every place config.toml can hold one, and in a table
    // Codex might add later.
    let secrets = "model = \"a-model\"\n\
         approval_policy = \"on-request\"\n\
         experimental_secret = \"secret-top-level\"\n\
         [sandbox_workspace_write]\nnetwork_access = true\nwritable_roots = [\"secret-root\"]\n\
         [shell_environment_policy.set]\nAPI_KEY = \"secret-shell-env\"\n\
         [otel.exporter.otlp-http]\nendpoint = \"https://otel.example.com\"\n\
         [otel.exporter.otlp-http.headers]\nAuthorization = \"secret-otel-header\"\n\
         [model_providers.corp]\nbase_url = \"https://llm.example.com\"\nenv_key = \"secret-env-key\"\n\
         [model_providers.corp.http_headers]\nX-Key = \"secret-provider-header\"\n\
         [future_table]\ntoken = \"secret-future\"\n\
         [mcp_servers.docs]\ncommand = \"docs-server\"\nargs = [\"--token\", \"secret-arg\"]\n\
         bearer_token = \"secret-bearer\"\nenv_http_headers = { X = \"secret-env-header\" }\n\
         [mcp_servers.docs.env]\nDOCS_TOKEN = \"secret-mcp-env\"\n\
         [mcp_servers.docs.http_headers]\nAuthorization = \"secret-mcp-header\"\n\
         [mcp_servers.search]\nurl = \"https://search.example.com/mcp\"\n\
         experimental_bearer_token = \"secret-experimental-bearer\"\n";
    put(&home.join("config.toml"), secrets);
    put(&project.join(".codex/config.toml"), secrets);

    let view = backend(&home)
        .effective_view(&EffectiveInput {
            cwd: project,
            ..EffectiveInput::default()
        })
        .unwrap();

    let sent = serde_json::to_string(&view).unwrap();
    assert!(
        !sent.contains("secret-"),
        "a secret reached the view: {sent}"
    );
    let mut keys: Vec<&str> = view.settings.iter().map(|s| s.key.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "approval_policy",
            "model",
            "sandbox_workspace_write.network_access"
        ]
    );
    let servers: Vec<(&str, &str)> = view
        .mcp_servers
        .iter()
        .filter(|server| server.scope == McpScope::User)
        .map(|server| (server.name.as_str(), server.config.as_str()))
        .collect();
    assert_eq!(
        servers,
        [
            ("docs", "{\n  \"command\": \"docs-server\"\n}"),
            (
                "search",
                "{\n  \"url\": \"https://search.example.com/mcp\"\n}"
            ),
        ]
    );
    assert!(view.settings_layers.iter().all(|layer| layer.keys == 3));
}
