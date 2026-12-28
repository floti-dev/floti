//! Pi's config source over a folder of its own and a project: what is listed,
//! that no secret of theirs is carried by a listing, the view or a template,
//! and what a launch would be given.

use std::path::{Path, PathBuf};

use super::*;
use crate::agent::ConfigSource as _;
use crate::agent::pi::PiSettings;
use crate::testkit::TestDirs;

const SECRET: &str = "do-not-show";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Pi over a folder and a project that hold one of everything, with a secret
/// wherever Pi takes one.
fn world(dirs: &TestDirs) -> (PiBackend, PathBuf) {
    let home = dirs.folder("pi agent");
    let project = dirs.folder("my project");
    let mcp = |name: &str| {
        format!(
            r#"{{"mcpServers":{{"{name}":{{"url":"https://{name}.example.com/mcp","headers":{{"Authorization":"{SECRET}"}}}},"both":{{"command":"serve","env":{{"KEY":"{SECRET}"}}}}}}}}"#
        )
    };
    put(&home.join("AGENTS.md"), "# mine\n");
    put(
        &home.join("settings.json"),
        &format!(
            "\u{feff}{{\"theme\":\"dark\",\"compaction\":{{\"enabled\":true}},\"httpProxy\":\"http://me:{SECRET}@proxy\"}}"
        ),
    );
    put(
        &home.join("models.json"),
        &format!(r#"{{"providers":{{"lab":{{"apiKey":"{SECRET}"}}}}}}"#),
    );
    put(&home.join("mcp.json"), &mcp("docs"));
    put(&home.join("auth.json"), SECRET);
    put(&home.join("mcp-auth.json"), SECRET);
    put(
        &home.join("prompts/draft.md"),
        "---\ndescription: Drafts a note.\n---\n",
    );
    put(&home.join("extensions/one/index.ts"), "");
    put(&home.join("extensions/one/node_modules/dep/index.js"), "");
    put(&home.join("sessions/a.jsonl"), "{}");

    put(&project.join("CLAUDE.md"), "# project\n");
    put(&project.join(".pi/settings.json"), r#"{"theme":"light"}"#);
    put(&project.join(".pi/mcp.json"), &mcp("tools"));
    put(&project.join(".pi/SYSTEM.md"), "Be brief.");
    put(&project.join(".pi/themes/ours.json"), "{}");
    put(
        &project.join(".pi/skills/plan/SKILL.md"),
        "---\ndescription: Plans.\n---\n",
    );
    put(&project.join(".agents/skills/review/SKILL.md"), "");
    let settings = PiSettings {
        program: "floti-no-such-pi".into(),
        home: dirs.root().to_path_buf(),
        agent_dir: home,
        node_dir: None,
        env: Vec::new(),
        search_first: Vec::new(),
        path: None,
        ask_within: crate::agent::ask::ASK_WITHIN,
    };
    (PiBackend::new(settings), project)
}

fn rows(files: &[ConfigFile]) -> Vec<(&str, &str)> {
    files
        .iter()
        .map(|file| (file.name.as_str(), file.rel_path.as_str()))
        .collect()
}

#[test]
fn what_pi_reads_of_its_folder_and_a_projects_is_listed_and_no_credential() {
    let dirs = TestDirs::new();
    let (pi, project) = world(&dirs);
    let home = pi.settings().agent_dir.clone();
    let credentials = pi.credential_paths();
    assert_eq!(
        rows(&pi.config_files(None).unwrap()),
        [
            ("AGENTS.md", "AGENTS.md"),
            ("models.json", "models.json"),
            ("settings.json", "settings.json"),
            ("mcp.json", "mcp.json"),
            ("draft", "prompts/draft.md"),
            ("one/index.ts", "extensions/one/index.ts"),
        ]
    );
    let mut files = config_files(&home.join("missing"), Some(&project), &credentials).unwrap();
    assert_eq!(
        rows(&files),
        [
            ("CLAUDE.md", "CLAUDE.md"),
            ("settings.json", ".pi/settings.json"),
            ("mcp.json", ".pi/mcp.json"),
            ("plan", ".pi/skills/plan/SKILL.md"),
            ("review", ".agents/skills/review/SKILL.md"),
            ("ours.json", ".pi/themes/ours.json"),
            ("SYSTEM.md", ".pi/SYSTEM.md"),
        ]
    );
    files.retain(|file| file.name == "plan");
    assert_eq!(files[0].description.as_deref(), Some("Plans."));
}

#[test]
fn the_view_has_what_a_launch_is_given_and_none_of_the_secrets() {
    let dirs = TestDirs::new();
    let (pi, project) = world(&dirs);
    let overlay = dirs.folder("overlay");
    put(&overlay.join(".agents/skills/ship/SKILL.md"), "");
    put(&overlay.join("AGENTS.md"), "# overlay\n");
    let view = pi
        .effective_view(&EffectiveInput {
            cwd: project,
            overlays: vec![overlay],
            ..EffectiveInput::default()
        })
        .unwrap();
    let names = |entries: &[EffectiveEntry]| -> Vec<String> {
        entries.iter().map(|entry| entry.name.clone()).collect()
    };
    assert_eq!(names(&view.skills), ["plan", "review", "ship"]);
    assert_eq!(names(&view.commands), ["draft"]);
    let theme = view.settings.iter().find(|each| each.key == "theme");
    let theme = theme.unwrap();
    assert_eq!(
        (theme.value.as_str(), theme.overridden),
        ("\"light\"", true)
    );
    let servers: Vec<_> = view
        .mcp_servers
        .iter()
        .map(|server| {
            (
                server.name.as_str(),
                server.scope,
                server.shadowed_by.is_some(),
            )
        })
        .collect();
    assert_eq!(
        servers,
        [
            ("both", McpScope::Project, false),
            ("both", McpScope::User, true),
            ("docs", McpScope::User, false),
            ("tools", McpScope::Project, false),
        ]
    );
    let read: Vec<_> = view.instructions.iter().map(|each| each.source).collect();
    assert_eq!(read.first(), Some(&EffectiveSource::User));
    assert_eq!(read.last(), Some(&EffectiveSource::Overlay));
    assert!(view.warnings.is_empty(), "{:?}", view.warnings);
    assert!(!format!("{view:?}").contains(SECRET));
}

#[test]
fn a_file_goes_where_a_project_has_it_and_one_that_can_hold_a_secret_nowhere() {
    for (file, place) in [
        ("AGENTS.md", Some("AGENTS.md")),
        ("APPEND_SYSTEM.md", Some(".pi/APPEND_SYSTEM.md")),
        ("skills/plan/SKILL.md", Some(".agents/skills/plan/SKILL.md")),
        ("extensions/a.ts", Some(".pi/extensions/a.ts")),
        ("sessions/a.jsonl", None),
    ] {
        assert_eq!(in_project(file).as_deref(), place, "{file}");
        assert_eq!(kept_out(file), None, "{file}");
    }
    for file in ["settings.json", "models.json", "mcp.json"] {
        assert!(kept_out(file).is_some(), "{file}");
    }
    assert!(kept_out_of_project(".pi/mcp.json").is_some());
    assert!(kept_out_of_project(".pi/models.json").is_some());
    assert_eq!(kept_out_of_project(".pi/settings.json"), None);
    assert_eq!(kept_out_of_project("mcp.json"), None);
}
