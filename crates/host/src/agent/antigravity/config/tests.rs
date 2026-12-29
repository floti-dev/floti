//! Antigravity's config source over a fixture state root and project: what
//! is listed and how it is named, that no secret is listed, kept or copied,
//! the effective view a launch would be given, and what a template may take.

use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::{ConfigFileKind, EffectiveSource};

use super::*;
use crate::agent::ConfigSource;
use crate::agent_config::EffectiveInput;
use crate::testkit::{FakeAntigravity, TestDirs};

/// A made-up secret, put everywhere a secret can sit.
const SECRET: &str = "made-up-secret-7c41";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The fake agy's backend, its state root holding the user's settings with
/// a secret in each place one can sit, its key bindings, its credential and
/// the working state agy keeps beside them.
fn agy(dirs: &TestDirs) -> (AntigravityBackend, PathBuf) {
    let install = FakeAntigravity::install(dirs);
    let state = install.state_dir().to_path_buf();
    put(
        &state.join(SETTINGS_FILE),
        &format!(
            r#"{{
  "agentMode": "",
  "showTips": false,
  "sharedServer": "off",
  "agentViewOnStart": {{ "nested": "{SECRET}" }},
  "sandboxProxy": {{ "url": "http://proxy.example.com", "token": "{SECRET}" }},
  "trustedWorkspaces": ["C:/{SECRET}"],
  "permissions": {{ "deny": ["read_file(C:/{SECRET})"] }},
  "aFutureKey": "{SECRET}"
}}"#
        ),
    );
    put(&state.join(KEYBINDINGS_FILE), "[]");
    put(&state.join("antigravity-oauth-token"), SECRET);
    put(&state.join("plugins/notes/auth.json"), SECRET);
    put(&state.join("presence/a1.lock"), "");
    put(&state.join("brain/a1/notes.md"), SECRET);
    (install.backend(), state)
}

/// A repository with agy's files in every folder it reads, an MCP server
/// carrying a secret in its headers, environment and arguments, a plugin's
/// sign-in, and a subfolder to start in.
fn repo(dirs: &TestDirs) -> PathBuf {
    let repo = dirs.folder("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    put(&repo.join("AGENTS.md"), "# repo agents\n");
    put(&repo.join("GEMINI.md"), "# repo gemini\n");
    put(
        &repo.join(".agents/skills/plan/SKILL.md"),
        "---\nname: plan\ndescription: Plans a change.\n---\n",
    );
    put(&repo.join(".agents/skills/plan/steps.md"), "- one\n");
    put(
        &repo.join(".agents/rules/style.md"),
        "---\ntrigger: always_on\ndescription: House style.\n---\nBe brief.\n",
    );
    put(
        &repo.join(".agents/mcp_config.json"),
        &format!(
            r#"{{ "mcpServers": {{
  "docs": {{ "command": "docs-server", "args": ["--token", "{SECRET}"], "env": {{ "DOCS_TOKEN": "{SECRET}" }} }},
  "search": {{ "serverUrl": "https://search.example.com/mcp", "headers": {{ "Authorization": "Bearer {SECRET}" }} }}
}} }}"#
        ),
    );
    put(&repo.join(".agents/hooks.json"), "{}");
    put(&repo.join(".agents/plugins/notes/auth.json"), SECRET);
    put(
        &repo.join("_agents/skills/ship/SKILL.md"),
        "---\nname: ship\ndescription: Ships it.\n---\n",
    );
    put(
        &repo.join(".agent/rules/tests.md"),
        "---\ntrigger: always_on\n---\nTest it.\n",
    );
    put(&repo.join("sub/GEMINI.md"), "# sub\n");
    put(
        &repo.join("sub/.agents/mcp_config.json"),
        r#"{ "mcpServers": { "docs": { "url": "http://127.0.0.1:9/mcp" } } }"#,
    );
    repo
}

#[test]
fn the_state_root_lists_its_settings_and_key_bindings_and_nothing_else() {
    let dirs = TestDirs::new();
    let (backend, state) = agy(&dirs);
    let files = backend.config_files(None).unwrap();
    let listed: Vec<(ConfigFileKind, &str)> = files
        .iter()
        .map(|file| (file.kind, file.rel_path.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            (ConfigFileKind::Settings, "settings.json"),
            (ConfigFileKind::Other, "keybindings.json"),
        ]
    );
    assert_eq!(Path::new(&files[0].path), state.join(SETTINGS_FILE));
}

#[test]
fn a_project_lists_agys_files_in_every_agents_folder_and_never_a_plugins_sign_in() {
    let dirs = TestDirs::new();
    let (backend, _) = agy(&dirs);
    let repo = repo(&dirs);
    let files = backend.config_files(Some(&repo)).unwrap();
    let mut project: Vec<(ConfigFileKind, &str, &str)> = files
        .iter()
        .filter(|file| Path::new(&file.path) == repo.join(&file.rel_path))
        .map(|file| (file.kind, file.name.as_str(), file.rel_path.as_str()))
        .collect();
    project.sort_by(|a, b| a.2.cmp(b.2));
    assert_eq!(
        project,
        [
            (ConfigFileKind::Rule, "tests", ".agent/rules/tests.md"),
            (ConfigFileKind::Hook, "hooks.json", ".agents/hooks.json"),
            (
                ConfigFileKind::Mcp,
                "mcp_config.json",
                ".agents/mcp_config.json"
            ),
            (ConfigFileKind::Rule, "style", ".agents/rules/style.md"),
            (
                ConfigFileKind::Skill,
                "plan",
                ".agents/skills/plan/SKILL.md"
            ),
            (
                ConfigFileKind::Other,
                "plan/steps.md",
                ".agents/skills/plan/steps.md"
            ),
            (ConfigFileKind::AgentsMd, "AGENTS.md", "AGENTS.md"),
            (ConfigFileKind::AgentsMd, "GEMINI.md", "GEMINI.md"),
            (
                ConfigFileKind::Skill,
                "ship",
                "_agents/skills/ship/SKILL.md"
            ),
        ]
    );
    let style = files.iter().find(|file| file.name == "style").unwrap();
    assert_eq!(style.description.as_deref(), Some("House style."));
    assert!(files.iter().all(
        |file| !file.path.to_lowercase().ends_with("auth.json") && !file.path.contains("oauth")
    ));
}

#[test]
fn the_effective_view_shows_only_allowed_settings_and_server_addresses_and_never_a_secret() {
    let dirs = TestDirs::new();
    let (backend, state) = agy(&dirs);
    let repo = repo(&dirs);
    let view = backend
        .effective_view(&EffectiveInput {
            cwd: repo.join("sub"),
            overlays: Vec::new(),
            profile_id: None,
            profile_name: None,
        })
        .unwrap();

    let shown = serde_json::to_string(&view).unwrap();
    assert!(!shown.contains(SECRET), "{shown}");
    assert!(!shown.contains("proxy.example.com"), "{shown}");

    let settings: Vec<(&str, &str)> = view
        .settings
        .iter()
        .map(|setting| (setting.key.as_str(), setting.value.as_str()))
        .collect();
    assert_eq!(
        settings,
        [
            ("agentMode", "\"\""),
            ("sharedServer", "\"off\""),
            ("showTips", "false"),
        ]
    );
    assert_eq!(view.settings_layers.len(), 1);
    assert_eq!(view.settings_layers[0].keys, 3);
    assert_eq!(
        Path::new(&view.settings_layers[0].file),
        state.join(SETTINGS_FILE)
    );

    // The nearest folder's server first, the repository's shadowed by it;
    // each with its address and nothing else.
    let servers: Vec<(&str, &str, Option<&str>)> = view
        .mcp_servers
        .iter()
        .map(|server| {
            (
                server.name.as_str(),
                server.transport.as_str(),
                server.shadowed_by.as_deref(),
            )
        })
        .collect();
    let sub_file = repo
        .join("sub")
        .join(".agents")
        .join(MCP_FILE)
        .display()
        .to_string();
    assert_eq!(
        servers,
        [
            ("docs", "stdio", Some(sub_file.as_str())),
            ("docs", "http", None),
            ("search", "http", None),
        ]
    );
    let search = view
        .mcp_servers
        .iter()
        .find(|server| server.name == "search")
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&search.config).unwrap(),
        serde_json::json!({ "url": "https://search.example.com/mcp" })
    );
}

#[test]
fn the_effective_view_has_the_walks_instructions_outermost_first_and_its_skills() {
    let dirs = TestDirs::new();
    let (backend, _) = agy(&dirs);
    let repo = repo(&dirs);
    let overlay = dirs.folder("overlay");
    put(
        &overlay.join(".agents/skills/review/SKILL.md"),
        "---\nname: review\n---\n",
    );
    put(&overlay.join("AGENTS.md"), "# overlay\n");
    let view = backend
        .effective_view(&EffectiveInput {
            cwd: repo.join("sub"),
            overlays: vec![overlay.clone(), repo.clone()],
            profile_id: None,
            profile_name: None,
        })
        .unwrap();

    let instructions: Vec<(PathBuf, EffectiveSource)> = view
        .instructions
        .iter()
        .map(|file| (PathBuf::from(&file.path), file.source))
        .collect();
    let repo = normalize(&repo);
    let overlay = normalize(&overlay);
    assert_eq!(
        instructions,
        [
            (repo.join("AGENTS.md"), EffectiveSource::Cwd),
            (repo.join("GEMINI.md"), EffectiveSource::Cwd),
            (repo.join("sub").join("GEMINI.md"), EffectiveSource::Cwd),
            (overlay.join("AGENTS.md"), EffectiveSource::Overlay),
        ]
    );

    let skills: Vec<(&str, EffectiveSource)> = view
        .skills
        .iter()
        .map(|skill| (skill.name.as_str(), skill.source))
        .collect();
    assert_eq!(
        skills,
        [
            ("plan", EffectiveSource::Cwd),
            ("review", EffectiveSource::Overlay),
            ("ship", EffectiveSource::Cwd),
        ]
    );
    // The repository is walked to, so it adds nothing as an overlay.
    assert_eq!(view.overlays[1].skills, 0);
    assert!(view.commands.is_empty() && view.agents.is_empty());
}

#[test]
fn neither_the_users_settings_nor_a_projects_mcp_config_goes_into_a_template() {
    let dirs = TestDirs::new();
    let (backend, _) = agy(&dirs);
    assert!(backend.kept_out(SETTINGS_FILE).is_some());
    assert_eq!(backend.in_project(SETTINGS_FILE), None);
    assert_eq!(backend.in_project(KEYBINDINGS_FILE), None);
    for rel in [
        ".agents/mcp_config.json",
        ".agent/mcp_config.json",
        "_agents/MCP_CONFIG.json",
    ] {
        assert!(backend.kept_out_of_project(rel).is_some(), "{rel}");
    }
    for rel in [
        ".agents/hooks.json",
        ".agents/rules/style.md",
        "mcp_config.json",
    ] {
        assert_eq!(backend.kept_out_of_project(rel), None, "{rel}");
    }
}

#[test]
fn a_settings_file_agy_cannot_read_is_a_warning_and_nothing_of_it_is_shown() {
    let dirs = TestDirs::new();
    let (backend, state) = agy(&dirs);
    put(
        &state.join(SETTINGS_FILE),
        &format!("{{ \"sandboxProxy\": \"{SECRET}\", "),
    );
    let view = backend
        .effective_view(&EffectiveInput {
            cwd: dirs.folder("anywhere"),
            overlays: Vec::new(),
            profile_id: None,
            profile_name: None,
        })
        .unwrap();
    assert!(view.settings.is_empty());
    assert!(view.settings_layers[0].error.is_some());
    assert_eq!(view.warnings.len(), 1, "{:?}", view.warnings);
    assert!(!serde_json::to_string(&view).unwrap().contains(SECRET));
}

#[test]
fn its_project_files_are_what_discovery_reads_and_the_shared_ones_are_codexs_too() {
    let kept = super::super::workspace_support().project_files;
    assert_eq!(
        kept,
        ["AGENTS.md", "GEMINI.md", ".agents/", ".agent/", "_agents/"]
    );
    let codex = crate::agent::codex::workspace_support().project_files;
    let shared: Vec<&String> = kept.iter().filter(|file| codex.contains(file)).collect();
    assert_eq!(shared, ["AGENTS.md", ".agents/"]);
}

#[test]
fn saved_permissions_are_the_users_lists_and_an_odd_list_is_none() {
    let dirs = TestDirs::new();
    let state = dirs.folder("agy state");
    let saved = || saved_permissions(&state).map(|saved| (saved.allow, saved.deny));
    let texts = |list: &[&str]| -> Vec<String> { list.iter().map(|&text| text.into()).collect() };
    assert_eq!(saved(), Some((vec![], vec![])), "with no file");
    for (text, allow, deny) in [
        (
            r#"{"permissions":{"allow":["mcp(a/b)"],"deny":["command(x)"],"ask":["mcp(c/d)"]},"showTips":1}"#,
            &["mcp(a/b)"][..],
            &["command(x)"][..],
        ),
        (
            r#"{"permissions":{"deny":["command(x)"]}}"#,
            &[],
            &["command(x)"],
        ),
        (
            r#"{"permissions":{"allow":["mcp(a/b)",7],"deny":["command(x)"]}}"#,
            &[],
            &["command(x)"],
        ),
        (
            r#"{"permissions":{"allow":"mcp(a/b)","deny":null}}"#,
            &[],
            &[],
        ),
        (r#"{"permissions":["mcp(a/b)"]}"#, &[], &[]),
        (r#"{"permissions":null}"#, &[], &[]),
        ("{}", &[], &[]),
    ] {
        put(&state.join(SETTINGS_FILE), text);
        assert_eq!(saved(), Some((texts(allow), texts(deny))), "{text}");
    }
    for text in ["", "{ not json", "\"text\""] {
        put(&state.join(SETTINGS_FILE), text);
        assert_eq!(saved(), None, "{text}");
    }
    std::fs::remove_file(state.join(SETTINGS_FILE)).unwrap();
    std::fs::create_dir(state.join(SETTINGS_FILE)).unwrap();
    assert_eq!(saved(), None, "there, and not a file");
}
