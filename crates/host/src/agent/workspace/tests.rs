use std::fs;

use floti_protocol::WorkspaceSupport;

use super::*;
use crate::testkit::TestDirs;

fn skill(root: &Path, shape: &str, name: &str, text: &str) {
    let folder = root.join(shape).join("skills").join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("SKILL.md"), text).unwrap();
}

#[test]
fn reads_a_workspace_in_claudes_shape() {
    let dirs = TestDirs::new();
    let root = dirs.folder("workspace");
    fs::write(root.join("CLAUDE.md"), "claude").unwrap();
    skill(&root, ".claude", "think", "think");
    for part in ["commands", "agents", "workflows"] {
        fs::create_dir_all(root.join(".claude").join(part)).unwrap();
    }

    let project = WorkspaceProject::read(&root);
    assert_eq!(project.claude_md, Some(root.join("CLAUDE.md")));
    assert_eq!(project.agents_md, None);
    assert_eq!(
        project.skills,
        Skills::Folder(root.join(".claude").join("skills"))
    );
    // Skills in `.claude/skills` are Claude Code's own, not the portable ones.
    assert_eq!(
        project.parts(),
        vec![
            WorkspacePart::Instructions,
            WorkspacePart::Commands,
            WorkspacePart::Subagents,
            WorkspacePart::Workflows,
            WorkspacePart::ClaudeSkills,
        ]
    );
}

#[test]
fn reads_a_workspace_in_the_shared_shape() {
    let dirs = TestDirs::new();
    let root = dirs.folder("workspace");
    fs::write(root.join("AGENTS.md"), "agents").unwrap();
    skill(&root, ".agents", "plan", "plan");

    let project = WorkspaceProject::read(&root);
    assert_eq!(project.agents_md, Some(root.join("AGENTS.md")));
    assert_eq!(
        project.skills,
        Skills::Folder(root.join(".agents").join("skills"))
    );
    assert_eq!(
        project.parts(),
        vec![WorkspacePart::Instructions, WorkspacePart::Skills]
    );
}

#[test]
fn each_agents_own_folder_is_a_part_of_its_own() {
    let dirs = TestDirs::new();
    let root = dirs.folder("every agent");
    for folder in [".codex", ".pi", ".agents/plugins"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let project = WorkspaceProject::read(&root);
    assert_eq!(project.codex, Some(root.join(".codex")));
    assert_eq!(project.pi, Some(root.join(".pi")));
    assert_eq!(
        project.agents_plugins,
        Some(root.join(".agents").join("plugins"))
    );
    // `.agents` holding only plugins has no portable skills.
    assert_eq!(project.shared_skills, None);
    assert_eq!(
        project.parts(),
        vec![
            WorkspacePart::Codex,
            WorkspacePart::Pi,
            WorkspacePart::AgentsPlugins
        ]
    );
    assert!(project.parts().iter().all(|part| !part.is_portable()));
}

#[test]
fn with_both_shapes_each_skill_is_taken_once_and_claudes_wins() {
    let dirs = TestDirs::new();
    let root = dirs.folder("workspace");
    skill(&root, ".claude", "think", "claude's think");
    skill(&root, ".agents", "think", "shared think");
    skill(&root, ".agents", "plan", "plan");

    let project = WorkspaceProject::read(&root);
    let Skills::Each(each) = &project.skills else {
        panic!("expected each skill by name: {:?}", project.skills);
    };
    assert_eq!(
        each.get("think"),
        Some(&root.join(".claude").join("skills").join("think"))
    );
    assert_eq!(
        each.get("plan"),
        Some(&root.join(".agents").join("skills").join("plan"))
    );
    assert_eq!(project.shadowed_skills, vec!["think".to_owned()]);
}

#[test]
fn an_ancestor_is_judged_by_whole_folders() {
    let dirs = TestDirs::new();
    let acme = dirs.folder("repos/acme");
    let inside = dirs.folder("repos/acme/sub dir");
    let sibling = dirs.folder("repos/acme-ui");
    assert!(is_same_or_ancestor(&acme, &acme));
    assert!(is_same_or_ancestor(&acme, &inside));
    assert!(!is_same_or_ancestor(&acme, &sibling));
    assert!(!is_same_or_ancestor(&inside, &acme));
}

#[test]
fn project_names_are_the_folder_name_made_safe_and_distinct() {
    assert_eq!(project_name(Path::new("/repos/My Repo!")), "my-repo");
    assert_eq!(project_name(Path::new("/repos/---")), "overlay");
    assert_eq!(
        project_names(&[
            PathBuf::from("/a/dev"),
            PathBuf::from("/b/dev"),
            PathBuf::from("/c/dev")
        ]),
        ["dev", "dev-2", "dev-3"]
    );
    // Floti's own skills have a name no project is given.
    assert_eq!(
        project_names(&[PathBuf::from("/a/floti-app"), PathBuf::from("/a/floti")]),
        ["floti-app-2", "floti"]
    );
}

// ---------------------------------------------------------------------------
// The skill index
// ---------------------------------------------------------------------------

#[test]
fn a_skill_is_indexed_by_its_name_and_description_with_the_path_of_its_skill_md() {
    let dirs = TestDirs::new();
    let root = dirs.folder("my workspace");
    skill(
        &root,
        ".agents",
        "plan folder",
        "---\nname: plan\ndescription: >\n  Plan a change\n  before building it.\n---\nSteps.",
    );
    skill(&root, ".agents", "bare", "no front matter");
    fs::create_dir_all(root.join(".agents").join("skills").join("empty")).unwrap();
    // Claude Code's own skills are not in the index.
    skill(&root, ".claude", "think", "---\nname: think\n---\n");

    let entries = WorkspaceProject::read(&root).shared_skill_entries();
    assert_eq!(
        entries,
        vec![
            SkillEntry {
                name: "bare".into(),
                description: None,
                file: root
                    .join(".agents")
                    .join("skills")
                    .join("bare")
                    .join("SKILL.md"),
            },
            SkillEntry {
                name: "plan".into(),
                description: Some("Plan a change before building it.".into()),
                file: root
                    .join(".agents")
                    .join("skills")
                    .join("plan folder")
                    .join("SKILL.md"),
            },
        ]
    );
}

#[test]
fn the_skill_index_lists_the_workspaces_skills_then_the_projects_each_once() {
    let dirs = TestDirs::new();
    let workspace = dirs.folder("workspace");
    let project = dirs.folder("workspace/repos/acme");
    skill(
        &workspace,
        ".agents",
        "plan",
        "---\ndescription: Plan first\n---\n",
    );
    skill(
        &project,
        ".agents",
        "ship",
        "---\ndescription: Ship it\n---\n",
    );

    // The project overlaid as well as run in: its skill is listed once.
    let layer = PortableLayer::read(&[workspace.clone(), project.clone()], &project);
    let index = layer.skill_index().expect("an index");
    let plan = workspace
        .join(".agents")
        .join("skills")
        .join("plan")
        .join("SKILL.md");
    let ship = project
        .join(".agents")
        .join("skills")
        .join("ship")
        .join("SKILL.md");
    assert!(index.starts_with("# Skills\n"), "{index}");
    assert!(
        index.contains(&format!("- `plan`: Plan first ({})", plan.display())),
        "{index}"
    );
    assert_eq!(index.matches("`ship`").count(), 1, "{index}");
    let ship = std::path::absolute(&ship).unwrap();
    assert!(index.contains(&ship.display().to_string()), "{index}");
    assert!(index.find("`plan`") < index.find("`ship`"), "{index}");

    // One alone is introduced in a sentence.
    let layer = PortableLayer::read(&[], &project);
    let alone = layer.skill_index().expect("an index");
    let (said, entry) = alone.split_once("\n\n- `ship`: Ship it (").expect("it");
    assert_eq!(
        said,
        "# Skills\n\nWhen a task matches this description, read the SKILL.md and follow it."
    );
    assert_eq!(entry.lines().count(), 1, "{alone}");

    let none = dirs.folder("no skills");
    assert_eq!(PortableLayer::read(&[], &none).skill_index(), None);
}

// ---------------------------------------------------------------------------
// Instructions
// ---------------------------------------------------------------------------

#[test]
fn an_agent_that_reads_no_instruction_file_itself_is_given_every_one_once() {
    let dirs = TestDirs::new();
    let workspace = dirs.folder("my workspace");
    fs::write(workspace.join("CLAUDE.md"), "# workspace claude\n").unwrap();
    fs::write(workspace.join("AGENTS.md"), "# workspace agents\n").unwrap();
    let project = dirs.folder("my workspace/repos/acme");
    fs::write(project.join("AGENTS.md"), "# project agents\n").unwrap();
    fs::write(project.join("CLAUDE.md"), "# project claude\n").unwrap();

    // The project is also overlaid: its files still arrive once.
    let layer = PortableLayer::read(&[workspace.clone(), project.clone()], &project);
    let text = layer.instructions(&[]).expect("instructions");
    let order: Vec<usize> = [
        "# workspace claude",
        "# workspace agents",
        "# project claude",
        "# project agents",
    ]
    .iter()
    .map(|part| {
        assert_eq!(text.matches(part).count(), 1, "{part} once in {text}");
        text.find(part).unwrap()
    })
    .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
}

#[test]
fn an_agent_is_not_given_a_file_its_own_walk_reads() {
    let dirs = TestDirs::new();
    let workspace = dirs.folder("workspace");
    fs::write(workspace.join("CLAUDE.md"), "# workspace claude\n").unwrap();
    fs::write(workspace.join("AGENTS.md"), "# workspace agents\n").unwrap();
    let project = dirs.folder("workspace/repo");
    fs::write(project.join("CLAUDE.md"), "# project claude\n").unwrap();
    let elsewhere = dirs.folder("elsewhere");
    fs::write(elsewhere.join("AGENTS.md"), "# elsewhere agents\n").unwrap();

    let layer = PortableLayer::read(&[workspace, elsewhere.clone()], &project);
    // An agent that reads AGENTS.md alone, as Codex does: the CLAUDE.md files
    // it would not see are composed, and AGENTS.md above it is not.
    let text = layer.instructions(&["AGENTS.md".into()]).unwrap();
    assert!(text.contains("# workspace claude"), "{text}");
    assert!(text.contains("# project claude"), "{text}");
    assert!(!text.contains("# workspace agents"), "{text}");
    // A project outside its walk is composed whatever it reads.
    assert!(text.contains("# elsewhere agents"), "{text}");
    assert!(
        text.contains(&format!(
            "These apply to work in `{}`, the session's own folder.",
            layer.project.path.display()
        )),
        "{text}"
    );

    // An agent that reads both itself is given only the project outside.
    let text = layer
        .instructions(&["CLAUDE.md".into(), "AGENTS.md".into()])
        .unwrap();
    assert!(
        !text.contains("# workspace") && !text.contains("# project"),
        "{text}"
    );
    assert!(text.contains("# elsewhere agents"), "{text}");
}

#[test]
fn an_agent_that_reads_one_file_of_a_folder_is_given_the_others() {
    let dirs = TestDirs::new();
    let project = dirs.folder("workspace/repo");
    let workspace = project.parent().unwrap().to_path_buf();
    fs::write(workspace.join("CLAUDE.md"), "# workspace claude\n").unwrap();
    fs::write(project.join("AGENTS.md"), "# project agents\n").unwrap();
    fs::write(
        project.join("CLAUDE.md"),
        "@AGENTS.md\n\n# project claude\n",
    )
    .unwrap();
    let reads = ["AGENTS.md".to_owned(), "CLAUDE.md".to_owned()];
    let read = || {
        PortableLayer::read(std::slice::from_ref(&workspace), &project)
            .reading_first_only()
            .instructions(&reads)
    };

    // The workspace's one file, and the project's first, it reads itself.
    let text = read().unwrap();
    assert!(text.contains("# project claude"), "{text}");
    assert!(!text.contains("# workspace claude"), "{text}");
    assert!(!text.contains("# project agents"), "{text}");
    assert!(!text.contains("@AGENTS.md"), "{text}");

    // With an AGENTS.md there too, its CLAUDE.md is the one left over.
    fs::write(workspace.join("AGENTS.md"), "# workspace agents\n").unwrap();
    let text = read().unwrap();
    assert!(text.contains("# workspace claude"), "{text}");
    assert!(!text.contains("# workspace agents"), "{text}");
}

/// Whether `text` holds a `CLAUDE.md` block for the project at `path`.
fn has_claude_md_block(text: &str, path: &Path) -> bool {
    text.contains(&format!("## Project instructions: {}\n", path.display()))
}

#[test]
fn a_claude_md_import_of_agents_md_is_dropped_for_an_agent_that_does_not_read_claude_md() {
    let dirs = TestDirs::new();
    // An ancestor of the start folder, overlaid: CLAUDE.md is only the import.
    let workspace = dirs.folder("my workspace");
    fs::write(workspace.join("CLAUDE.md"), "@AGENTS.md\n").unwrap();
    fs::write(workspace.join("AGENTS.md"), "# workspace agents\n").unwrap();
    // The start folder: the import beside instructions of its own.
    let repo = dirs.folder("my workspace/repos/acme");
    fs::write(
        repo.join("CLAUDE.md"),
        "@AGENTS.md\n\n# repo claude\n@docs/more.md\n",
    )
    .unwrap();
    fs::write(repo.join("AGENTS.md"), "# repo agents\n").unwrap();
    // An overlay outside the walk, the import indented and trailed by spaces.
    let elsewhere = dirs.folder("elsewhere");
    fs::write(elsewhere.join("CLAUDE.md"), "  @AGENTS.md  \r\n\n").unwrap();
    fs::write(elsewhere.join("AGENTS.md"), "# elsewhere agents\n").unwrap();
    // A folder with no AGENTS.md: its import is composed as it is.
    let lone = dirs.folder("lone");
    fs::write(lone.join("CLAUDE.md"), "@AGENTS.md\n").unwrap();

    let layer = PortableLayer::read(&[workspace.clone(), elsewhere.clone(), lone.clone()], &repo);
    let [workspace, repo, elsewhere, lone] =
        [&workspace, &repo, &elsewhere, &lone].map(|folder| WorkspaceProject::read(folder).path);

    // Codex and Antigravity read AGENTS.md alone; an agent may read nothing.
    for reads_itself in [vec!["AGENTS.md".to_owned()], vec![]] {
        let text = layer.instructions(&reads_itself).unwrap();
        assert!(!has_claude_md_block(&text, &workspace), "{text}");
        assert!(!has_claude_md_block(&text, &elsewhere), "{text}");
        assert!(text.contains("# elsewhere agents"), "{text}");
        assert!(has_claude_md_block(&text, &repo), "{text}");
        assert!(text.contains("# repo claude\n@docs/more.md"), "{text}");
        assert!(has_claude_md_block(&text, &lone), "{text}");
        assert_eq!(text.matches("@AGENTS.md").count(), 1, "{text}");
    }

    // Claude Code expands the import itself: what it is given is unchanged.
    let text = layer
        .instructions(&["CLAUDE.md".into(), "AGENTS.md".into()])
        .unwrap();
    assert!(has_claude_md_block(&text, &elsewhere), "{text}");
    assert!(has_claude_md_block(&text, &lone), "{text}");
    assert_eq!(text.matches("@AGENTS.md").count(), 2, "{text}");
}

// ---------------------------------------------------------------------------
// Parts not taken
// ---------------------------------------------------------------------------

#[test]
fn a_backend_that_takes_the_portable_layer_names_every_agents_own_part_not_taken() {
    let dirs = TestDirs::new();
    let workspace = dirs.folder("workspace");
    fs::write(workspace.join("AGENTS.md"), "rules").unwrap();
    skill(&workspace, ".agents", "plan", "plan");
    skill(&workspace, ".claude", "think", "think");
    for folder in [".claude/commands", ".codex", ".pi", ".agents/plugins"] {
        fs::create_dir_all(workspace.join(folder)).unwrap();
    }
    let layer = PortableLayer::read(&[workspace], &dirs.folder("work"));
    let portable = WorkspaceSupport::taking(Vec::<String>::new(), WorkspacePart::PORTABLE);
    assert_eq!(
        layer.not_taken(&portable),
        vec![
            WorkspacePart::Commands,
            WorkspacePart::ClaudeSkills,
            WorkspacePart::Codex,
            WorkspacePart::Pi,
            WorkspacePart::AgentsPlugins,
        ]
    );
}
