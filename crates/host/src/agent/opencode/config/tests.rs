//! OpenCode's config source over a fixture config folder and project: what is
//! listed and how it is named, that no credential or secret comes out, the
//! effective view a launch would be given, and where a file goes in a
//! project.

use std::path::{Path, PathBuf};

use floti_protocol::channels::workspace::{ConfigFileKind, EffectiveSource, McpScope};

use super::super::{OpenCodeBackend, OpenCodeSettings};
use super::*;
use crate::agent::ConfigSource;
use crate::agent_config::EffectiveInput;
use crate::testkit::TestDirs;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A backend whose folders are under `dir`, and its config folder.
fn backend(dirs: &TestDirs) -> (OpenCodeBackend, PathBuf) {
    let dir = dirs.folder("opencode");
    let settings = OpenCodeSettings::kept_in(&dirs.home, "floti-no-such-opencode".into(), &dir);
    let config_dir = settings.config_dir.clone();
    std::fs::create_dir_all(&config_dir).unwrap();
    (OpenCodeBackend::new(settings), config_dir)
}

fn rows(files: &[ConfigFile]) -> Vec<(ConfigFileKind, &str, &str)> {
    files
        .iter()
        .map(|file| (file.kind, file.name.as_str(), file.rel_path.as_str()))
        .collect()
}

#[test]
fn the_user_folder_lists_what_opencode_reads_there_by_the_names_it_gives() {
    let dirs = TestDirs::new();
    let (opencode, home) = backend(&dirs);
    put(&home.join("AGENTS.md"), "# mine\n");
    put(&home.join("opencode.json"), "{}");
    put(&home.join("cli.json"), "{}");
    put(
        &home.join("agents/team/reviewer.md"),
        "---\ndescription: Reviews code.\n---\n",
    );
    put(
        &home.join("modes/careful.md"),
        "---\nname: Careful one\n---\n",
    );
    put(&home.join("modes/nested/not-read.md"), "x");
    put(
        &home.join("commands/git/draft.md"),
        "---\ndescription: Drafts a note.\n---\n",
    );
    put(
        &home.join("skills/review/SKILL.md"),
        "---\ndescription: Reviews a change.\n---\n",
    );
    put(&home.join("skills/review/checklist.md"), "- one\n");
    put(
        &home.join("skill/quick.md"),
        "---\ndescription: Quick.\n---\n",
    );
    put(&home.join("plugins/notify.ts"), "export default {}");
    put(&home.join("plugins/kit/node_modules/dep.js"), "x");
    // Credentials and what is no configuration.
    put(&home.join("service.json"), "{\"password\":\"secret\"}");
    put(&home.join("auth.json"), "{}");
    put(&home.join("package.json"), "{}");

    let files = opencode.config_files(None).unwrap();
    assert_eq!(
        rows(&files),
        [
            (ConfigFileKind::AgentsMd, "AGENTS.md", "AGENTS.md"),
            (ConfigFileKind::Settings, "cli.json", "cli.json"),
            (ConfigFileKind::Settings, "opencode.json", "opencode.json"),
            (ConfigFileKind::Skill, "quick", "skill/quick.md"),
            (ConfigFileKind::Skill, "review", "skills/review/SKILL.md"),
            (
                ConfigFileKind::Command,
                "git/draft",
                "commands/git/draft.md"
            ),
            (ConfigFileKind::Agent, "Careful one", "modes/careful.md"),
            (
                ConfigFileKind::Agent,
                "team/reviewer",
                "agents/team/reviewer.md"
            ),
            (ConfigFileKind::Other, "notify.ts", "plugins/notify.ts"),
            (
                ConfigFileKind::Other,
                "review/checklist.md",
                "skills/review/checklist.md"
            ),
        ]
    );
    let reviewer = files.iter().find(|file| file.name == "team/reviewer");
    assert_eq!(
        reviewer.and_then(|file| file.description.as_deref()),
        Some("Reviews code.")
    );
}

#[test]
fn a_project_adds_its_instructions_shared_skills_and_its_own_folder() {
    let dirs = TestDirs::new();
    let (opencode, _) = backend(&dirs);
    let repo = dirs.folder("repo");
    put(&repo.join("AGENTS.md"), "# repo\n");
    put(&repo.join("CLAUDE.md"), "# repo\n");
    put(&repo.join("opencode.jsonc"), "{}");
    put(&repo.join(".opencode/commands/ship.md"), "x");
    put(&repo.join(".opencode/agents/build.md"), "x");
    put(&repo.join(".claude/skills/plan/SKILL.md"), "x");
    put(&repo.join(".agents/skills/lint/SKILL.md"), "x");

    let files = opencode.config_files(Some(&repo)).unwrap();
    assert_eq!(
        rows(&files),
        [
            (ConfigFileKind::ClaudeMd, "CLAUDE.md", "CLAUDE.md"),
            (ConfigFileKind::AgentsMd, "AGENTS.md", "AGENTS.md"),
            (ConfigFileKind::Settings, "opencode.jsonc", "opencode.jsonc"),
            (
                ConfigFileKind::Skill,
                "lint",
                ".agents/skills/lint/SKILL.md"
            ),
            (
                ConfigFileKind::Skill,
                "plan",
                ".claude/skills/plan/SKILL.md"
            ),
            (
                ConfigFileKind::Command,
                "ship",
                ".opencode/commands/ship.md"
            ),
            (ConfigFileKind::Agent, "build", ".opencode/agents/build.md"),
        ]
    );
}

#[test]
fn the_view_has_each_scopes_entries_and_no_secret_of_a_config() {
    let dirs = TestDirs::new();
    let (opencode, home) = backend(&dirs);
    let repo = dirs.folder("repo");
    let hub = dirs.folder("hub");
    put(
        &home.join("opencode.json"),
        r#"{
            "model": "provider/users",
            "default_agent": "build",
            "providers": { "p": { "settings": { "apiKey": "do-not-show" } } },
            "mcp": { "servers": {
                "docs": { "type": "local", "command": ["docs-server", "--token", "do-not-show"],
                          "environment": { "T": "do-not-show" } },
                "search": { "type": "remote", "url": "https://search.example.com/mcp",
                            "headers": { "Authorization": "do-not-show" } }
            } }
        }"#,
    );
    // Comments, commas after a last item and the older shape of a server.
    put(
        &repo.join("opencode.jsonc"),
        "{\n  // ours\n  \"model\": \"provider/repos\", /* this one */\n  \
         \"instructions\": [\"docs/rules.md\", \"docs/*.md\",],\n  \
         \"mcp\": { \"docs\": { \"type\": \"local\", \"command\": [\"own-docs\"] }, },\n}\n",
    );
    put(&repo.join("docs/rules.md"), "rules\n");
    put(&home.join("AGENTS.md"), "# mine\n");
    put(&repo.join("AGENTS.md"), "# repo\n");
    put(&home.join("agents/mine.md"), "x");
    put(&repo.join(".opencode/commands/ship.md"), "x");
    put(&hub.join("AGENTS.md"), "# hub\n");
    put(&hub.join(".agents/skills/plan/SKILL.md"), "x");

    let view = opencode
        .effective_view(&EffectiveInput {
            cwd: repo.clone(),
            overlays: vec![hub],
            ..EffectiveInput::default()
        })
        .unwrap();

    let model = view.settings.iter().find(|s| s.key == "model").unwrap();
    assert_eq!(model.value, "\"provider/repos\"");
    assert!(model.overridden);
    let servers: Vec<_> = view
        .mcp_servers
        .iter()
        .map(|s| (s.name.as_str(), s.scope, s.shadowed_by.as_deref()))
        .collect();
    assert_eq!(
        servers,
        [
            ("docs", McpScope::Project, None),
            ("docs", McpScope::User, Some("project")),
            ("search", McpScope::User, None),
        ]
    );
    let sources = |entries: &[floti_protocol::channels::workspace::EffectiveEntry]| {
        entries
            .iter()
            .map(|e| (e.name.clone(), e.source))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        sources(&view.agents),
        [("mine".to_owned(), EffectiveSource::User)]
    );
    assert_eq!(
        sources(&view.commands),
        [("ship".to_owned(), EffectiveSource::Cwd)]
    );
    assert_eq!(
        sources(&view.skills),
        [("plan".to_owned(), EffectiveSource::Overlay)]
    );
    let instructions: Vec<_> = view
        .instructions
        .iter()
        .map(|file| {
            let name = Path::new(&file.path).file_name().unwrap();
            (name.to_string_lossy().into_owned(), file.source)
        })
        .collect();
    assert_eq!(
        instructions,
        [
            ("AGENTS.md".to_owned(), EffectiveSource::User),
            ("AGENTS.md".to_owned(), EffectiveSource::Cwd),
            ("rules.md".to_owned(), EffectiveSource::Cwd),
            ("AGENTS.md".to_owned(), EffectiveSource::Overlay),
        ]
    );
    assert!(view.warnings.is_empty(), "{:?}", view.warnings);
    assert!(!format!("{view:?}").contains("do-not-show"));
}

#[test]
fn a_config_that_does_not_read_is_said_and_claudes_instructions_stand_in() {
    let dirs = TestDirs::new();
    let (opencode, home) = backend(&dirs);
    let repo = dirs.folder("repo");
    put(&home.join("opencode.json"), "{ \"model\": ");
    put(&dirs.home.join(".claude/CLAUDE.md"), "# claude\n");

    let view = opencode
        .effective_view(&EffectiveInput {
            cwd: repo,
            ..EffectiveInput::default()
        })
        .unwrap();
    assert_eq!(view.warnings.len(), 1, "{:?}", view.warnings);
    assert!(view.warnings[0].starts_with("OpenCode cannot read "));
    assert!(
        view.instructions.iter().any(|file| {
            file.source == EffectiveSource::User && file.path.ends_with("CLAUDE.md")
        })
    );
}

#[test]
fn a_file_goes_in_a_project_where_opencode_reads_it_and_no_config_leaves() {
    for (from, to) in [
        ("AGENTS.md", Some("AGENTS.md")),
        (
            "skill/review/SKILL.md",
            Some(".agents/skills/review/SKILL.md"),
        ),
        ("agents/a.md", Some(".opencode/agents/a.md")),
        ("commands/git/b.md", Some(".opencode/commands/git/b.md")),
        ("opencode.json", None),
        ("cli.json", None),
    ] {
        assert_eq!(in_project(from).as_deref(), to, "{from}");
    }
    assert!(kept_out("opencode.jsonc").is_some());
    assert!(kept_out_of_project("opencode.json").is_some());
    assert!(kept_out_of_project(".opencode/opencode.jsonc").is_some());
    assert!(kept_out_of_project("docs/opencode.json").is_none());
    assert!(kept_out_of_project(".opencode/commands/a.md").is_none());
}
