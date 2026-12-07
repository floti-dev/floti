//! A workspace project as a plugin folder `--plugin-dir` accepts.
//!
//! A plugin is a folder with a manifest and convention folders beside it,
//! which is what a `.claude/` folder almost is. So each overlay is a folder in
//! the launch's own folder holding a generated manifest and links into the
//! real thing:
//!
//! ```text
//! <launch>/overlays/acme/
//! ├── .claude-plugin/plugin.json      generated
//! ├── skills/     ──link──▶  acme/.claude/skills (or acme/.agents/skills)
//! ├── commands/   ──link──▶  acme/.claude/commands
//! ├── agents/     ──link──▶  acme/.claude/agents
//! └── workflows/  ──link──▶  acme/.claude/workflows
//! ```
//!
//! A workspace with skills in both shapes gets a real `skills/` folder holding
//! a link per skill, `.claude`'s winning a name both have.
//!
//! Claude Code reads the session's own folder's `.claude` itself, but not its
//! `.agents/skills`, so those get a plugin folder of their own holding only
//! skills: each one not also in `.claude/skills`, which Claude Code already
//! loads by that name. `hooks/` is never
//! composed: a hook's commands are written against its own repository's
//! folder, and an overlay's session runs somewhere else. A link that cannot be
//! made (a filesystem without links) falls back to a copy.

use std::path::{Path, PathBuf};

use crate::agent::LaunchFolder;
use crate::agent::workspace::{
    LayerProject, Skills, WorkspaceProject, is_same_or_ancestor, project_names, skill_folders,
};
use crate::platform::links::{FolderLinks, Native as Links};
use crate::{Error, Result};

/// The folder in a launch folder that holds its overlays.
const OVERLAYS_DIR: &str = "overlays";

/// One overlay built for a launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Overlay {
    /// The plugin name its skills are namespaced under.
    pub name: String,
    pub project: WorkspaceProject,
    /// The plugin folder passed with `--plugin-dir`.
    pub dir: PathBuf,
}

/// What a launch composes as plugin folders.
pub(super) struct Built {
    /// One per workspace project, in the order given.
    pub overlays: Vec<Overlay>,
    /// The session's own folder's `.agents/skills`, when it has any Claude
    /// Code does not already load and is not one of the overlays.
    pub project_skills: Option<Overlay>,
}

impl Built {
    /// Every plugin folder, the overlays' first.
    pub fn all(&self) -> impl Iterator<Item = &Overlay> {
        self.overlays.iter().chain(&self.project_skills)
    }

    /// The overlays as the portable layer names them.
    pub fn layer_projects(&self) -> Vec<LayerProject> {
        self.overlays
            .iter()
            .map(|overlay| LayerProject {
                name: overlay.name.clone(),
                project: overlay.project.clone(),
            })
            .collect()
    }
}

/// Builds an overlay for each project in `folder`, and one for the skills of
/// the session's own folder `cwd`, with the warnings worth saying.
pub(super) fn build_overlays(
    projects: &[PathBuf],
    cwd: &Path,
    folder: &LaunchFolder,
    warnings: &mut Vec<String>,
) -> Result<Built> {
    // The session's own folder is named last, so it never takes a name an
    // overlay had before it was composed.
    let mut named = projects.to_vec();
    named.push(cwd.to_path_buf());
    let mut names = project_names(&named);
    let project_name = names.pop().expect("the session's own folder is named");
    let mut overlays = Vec::new();
    for (project, name) in projects.iter().zip(names) {
        let project = WorkspaceProject::read(project);
        if project.parts().is_empty() {
            warnings.push(format!(
                "{} has no .claude/ or .agents/ directory and no CLAUDE.md or AGENTS.md to compose.",
                project.path.display()
            ));
        }
        for skill in &project.shadowed_skills {
            warnings.push(shadowed(skill, &project.path));
        }
        let dir = folder.path().join(OVERLAYS_DIR).join(&name);
        build_one(&project, &name, &dir)?;
        overlays.push(Overlay { name, project, dir });
    }
    let overlaid = overlays
        .iter()
        .any(|overlay| same_folder(&overlay.project.path, cwd));
    let project_skills = if overlaid {
        None
    } else {
        build_project_skills(cwd, &project_name, folder, warnings)?
    };
    Ok(Built {
        overlays,
        project_skills,
    })
}

fn same_folder(a: &Path, b: &Path) -> bool {
    is_same_or_ancestor(a, b) && is_same_or_ancestor(b, a)
}

fn shadowed(skill: &str, project: &Path) -> String {
    format!(
        "The skill {skill} is in both .claude/skills and .agents/skills of {}; the one in .claude/skills is used.",
        project.display()
    )
}

/// A plugin folder holding the skills of `cwd`'s `.agents/skills` that Claude
/// Code does not load itself: every one, unless `.claude/skills` has a skill
/// of the same name. `None` when no skill is left.
fn build_project_skills(
    cwd: &Path,
    name: &str,
    folder: &LaunchFolder,
    warnings: &mut Vec<String>,
) -> Result<Option<Overlay>> {
    let read = WorkspaceProject::read(cwd);
    let Some(shared) = read.shared_skills.clone() else {
        return Ok(None);
    };
    let skills = match &read.claude_skills {
        None => Skills::Folder(shared),
        Some(claude) => {
            let own = skill_folders(claude);
            let mut each = skill_folders(&shared);
            each.retain(|skill, _| {
                let loaded = own.contains_key(skill);
                if loaded {
                    warnings.push(shadowed(skill, &read.path));
                }
                !loaded
            });
            if each.is_empty() {
                return Ok(None);
            }
            Skills::Each(each)
        }
    };
    // Only the skills: Claude Code reads the folder's instructions and its
    // `.claude` itself.
    let project = WorkspaceProject {
        claude_md: None,
        agents_md: None,
        skills,
        commands: None,
        subagents: None,
        workflows: None,
        shadowed_skills: Vec::new(),
        ..read
    };
    let dir = folder.path().join(OVERLAYS_DIR).join(name);
    build_one(&project, name, &dir)?;
    Ok(Some(Overlay {
        name: name.to_owned(),
        project,
        dir,
    }))
}

fn build_one(project: &WorkspaceProject, name: &str, dir: &Path) -> Result<()> {
    let manifest_dir = dir.join(".claude-plugin");
    std::fs::create_dir_all(&manifest_dir)
        .map_err(|source| Error::path("create an overlay", &manifest_dir, source))?;
    let manifest = serde_json::json!({
        "name": name,
        "version": "0.0.0",
        "description": format!("Floti overlay for {}", project.path.display()),
    });
    let manifest_file = manifest_dir.join("plugin.json");
    std::fs::write(
        &manifest_file,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).expect("json")
        ),
    )
    .map_err(|source| Error::path("write", &manifest_file, source))?;

    match &project.skills {
        Skills::None => {}
        Skills::Folder(skills) => link(skills, &dir.join("skills"))?,
        Skills::Each(each) => {
            let skills = dir.join("skills");
            std::fs::create_dir_all(&skills)
                .map_err(|source| Error::path("create", &skills, source))?;
            for (skill, source) in each {
                link(source, &skills.join(skill))?;
            }
        }
    }
    for (target, part) in [
        (&project.commands, "commands"),
        (&project.subagents, "agents"),
        (&project.workflows, "workflows"),
    ] {
        if let Some(target) = target {
            link(target, &dir.join(part))?;
        }
    }
    Ok(())
}

/// Links `link` to `target`, or copies `target` there where no link can be
/// made.
fn link(target: &Path, link: &Path) -> Result<()> {
    if Links.link_folder(target, link).is_ok() {
        return Ok(());
    }
    copy_folder(target, link)
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(|source| Error::path("create", to, source))?;
    let entries = std::fs::read_dir(from).map_err(|source| Error::path("list", from, source))?;
    for entry in entries.flatten() {
        let source = entry.path();
        let destination = to.join(entry.file_name());
        if source.is_dir() {
            copy_folder(&source, &destination)?;
        } else {
            std::fs::copy(&source, &destination)
                .map_err(|err| Error::path("copy", &source, err))?;
        }
    }
    Ok(())
}
