//! Counts what a project holds in either shape a workspace is written in:
//! Claude's (`CLAUDE.md` and `.claude/`) and the shared one (`AGENTS.md` and
//! `.agents/skills`), the way a launch composes them
//! (`agent::workspace::WorkspaceProject`), and what each agent CLI keeps
//! there, as its backend's workspace support says ([`AgentProjects`]).
//!
//! A *skill* is a folder holding `SKILL.md`, at any depth; *commands* and
//! *agents* are markdown files at any depth, since namespaced commands
//! (`/spec:plan`) live in subfolders. Links are never followed: a junction
//! pointing back up the tree would otherwise recurse forever.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use floti_protocol::channels::workspace::{BackendInventory, ClaudeInventory};
use floti_protocol::{BackendId, WorkspacePart, WorkspaceSupport};

use crate::agent::AgentBackend;

fn exists(path: &Path) -> bool {
    std::fs::metadata(path).is_ok()
}

fn is_directory(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Each entry of `dir` that is a folder or a file, judged without following
/// links (a link is neither); nothing when it cannot be listed.
fn entries(dir: &Path) -> Vec<(std::path::PathBuf, std::fs::FileType)> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    read.filter_map(|entry| {
        let entry = entry.ok()?;
        let kind = entry.file_type().ok()?;
        (!kind.is_symlink()).then(|| (entry.path(), kind))
    })
    .collect()
}

fn count_markdown(dir: &Path) -> u32 {
    entries(dir)
        .into_iter()
        .map(|(path, kind)| {
            if kind.is_dir() {
                count_markdown(&path)
            } else if kind.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().to_lowercase().ends_with(".md"))
            {
                1
            } else {
                0
            }
        })
        .sum()
}

fn count_skills(dir: &Path) -> u32 {
    entries(dir)
        .into_iter()
        .filter(|(_, kind)| kind.is_dir())
        .map(|(path, _)| {
            if exists(&path.join("SKILL.md")) {
                1
            } else {
                count_skills(&path)
            }
        })
        .sum()
}

/// The skills in `skills`, by each folder directly in it: one for a folder
/// holding `SKILL.md`, and the skills under it for one that groups them.
fn skills_by_folder(skills: &Path) -> BTreeMap<String, u32> {
    entries(skills)
        .into_iter()
        .filter(|(_, kind)| kind.is_dir())
        .filter_map(|(path, _)| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            let count = if exists(&path.join("SKILL.md")) {
                1
            } else {
                count_skills(&path)
            };
            Some((name, count))
        })
        .collect()
}

/// The skills a launch composes from `project`: those in `.claude/skills`,
/// then those in `.agents/skills` whose folder `.claude/skills` has no folder
/// of the same name for, since a launch takes Claude's where both have one.
fn count_both_shapes(project: &Path) -> u32 {
    let claude = skills_by_folder(&project.join(".claude").join("skills"));
    let shared = skills_by_folder(&project.join(".agents").join("skills"));
    let shared_only = shared
        .iter()
        .filter(|(name, _)| !claude.contains_key(*name))
        .map(|(_, count)| count);
    claude.values().chain(shared_only).sum()
}

/// The version-control marker every project may have, whichever agent CLI
/// works in it.
const GIT_MARKER: &str = ".git";

/// What each agent CLI the host runs keeps in a project, from its backend's
/// workspace support: the files that mark a folder as a project, and what a
/// project page lists and counts for it. A backend that keeps nothing in a
/// project (a plain command line) is not one of them.
#[derive(Debug, Clone, Default)]
pub struct AgentProjects {
    agents: Vec<(BackendId, WorkspaceSupport)>,
}

impl AgentProjects {
    /// `agents`, in the host's order, leaving out each that keeps nothing in
    /// a project.
    pub fn new(agents: impl IntoIterator<Item = (BackendId, WorkspaceSupport)>) -> Self {
        Self {
            agents: agents
                .into_iter()
                .filter(|(_, support)| !support.project_files.is_empty())
                .collect(),
        }
    }

    /// Claude Code's and Codex's, in that order: a host with both, as a test
    /// reads a project.
    #[cfg(test)]
    pub fn claude_code_and_codex() -> Self {
        use crate::agent::{claude_code, codex};
        Self::new([
            (BackendId::claude_code(), claude_code::workspace_support()),
            (BackendId::new("codex"), codex::workspace_support()),
        ])
    }

    /// The host's backends', in its order.
    pub fn of(backends: &[Arc<dyn AgentBackend>]) -> Self {
        Self::new(
            backends
                .iter()
                .map(|backend| (backend.id().clone(), backend.workspace())),
        )
    }

    /// Whether `path` carries `.git` or any agent's project marker.
    /// Existence only, not kind: a git worktree's `.git` is a file. Nothing
    /// is listed, so a marker that is a link is never walked into.
    pub fn marks_project(&self, path: &Path) -> bool {
        std::iter::once(GIT_MARKER)
            .chain(
                self.agents
                    .iter()
                    .flat_map(|(_, support)| support.project_markers()),
            )
            .any(|marker| exists(&path.join(marker)))
    }

    /// What each agent keeps in `project`, for each that keeps any of its
    /// project files there.
    pub fn read(&self, project: &Path) -> Vec<BackendInventory> {
        self.agents
            .iter()
            .filter_map(|(backend, support)| backend_inventory(project, backend, support))
            .collect()
    }
}

/// Whether `project` holds `file`, a path from its folder, a folder's ending
/// in `/`, as [`read_inventory`] judges `.claude/` and `CLAUDE.md`.
fn holds(project: &Path, file: &str) -> bool {
    match file.strip_suffix('/') {
        Some(folder) => is_directory(&project.join(folder)),
        None => std::fs::metadata(project.join(file)).is_ok_and(|meta| meta.is_file()),
    }
}

/// What `backend` keeps in `project`: its project files there and what a
/// session on it is given from them, or `None` when it keeps none there.
fn backend_inventory(
    project: &Path,
    backend: &BackendId,
    support: &WorkspaceSupport,
) -> Option<BackendInventory> {
    let files: Vec<String> = support
        .project_files
        .iter()
        .filter(|file| holds(project, file))
        .cloned()
        .collect();
    if files.is_empty() {
        return None;
    }
    let claude = project.join(".claude");
    let takes = |part| support.takes(part);
    let skills = if takes(WorkspacePart::ClaudeSkills) && takes(WorkspacePart::Skills) {
        count_both_shapes(project)
    } else if takes(WorkspacePart::ClaudeSkills) {
        count_skills(&claude.join("skills"))
    } else if takes(WorkspacePart::Skills) {
        count_skills(&project.join(".agents").join("skills"))
    } else {
        0
    };
    // A skills folder of the agent's own, such as `.pi/skills/`.
    let own: u32 = files
        .iter()
        .filter_map(|file| file.strip_suffix("/skills/"))
        .map(|folder| count_skills(&project.join(folder).join("skills")))
        .sum();
    Some(BackendInventory {
        backend: backend.clone(),
        files,
        skills: skills + own,
        commands: takes(WorkspacePart::Commands).then(|| count_markdown(&claude.join("commands"))),
        agents: takes(WorkspacePart::Subagents).then(|| count_markdown(&claude.join("agents"))),
    })
}

/// What `project` holds in either shape: its `.claude/`, its skills from
/// `.claude/skills` and `.agents/skills`, and whether it has a `CLAUDE.md`,
/// an `AGENTS.md`, a `.agents/` and a `.mcp.json`. An instructions file or a
/// `.mcp.json` counts with no folder beside it: each alone changes how a
/// session behaves. `agents` says what each agent CLI keeps there.
pub fn read_inventory(project: &Path, agents: &AgentProjects) -> ClaudeInventory {
    let claude = project.join(".claude");
    ClaudeInventory {
        skills: count_both_shapes(project),
        commands: count_markdown(&claude.join("commands")),
        agents: count_markdown(&claude.join("agents")),
        hooks: is_directory(&claude.join("hooks")),
        settings: exists(&claude.join("settings.json"))
            || exists(&claude.join("settings.local.json")),
        claude_md: exists(&project.join("CLAUDE.md")),
        mcp: exists(&project.join(".mcp.json")),
        agents_md: exists(&project.join("AGENTS.md")),
        agents_dir: is_directory(&project.join(".agents")),
        backends: Some(agents.read(project)),
    }
}

/// Whether `project` has a `.claude/` folder.
pub fn has_claude_dir(project: &Path) -> bool {
    is_directory(&project.join(".claude"))
}
