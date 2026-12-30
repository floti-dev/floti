//! Reading a workspace project, and the portable layer every full backend is
//! given from it.
//!
//! A workspace holds two kinds of thing. The portable layer is instructions
//! (`CLAUDE.md` and `AGENTS.md`) and skills (`.agents/skills`), written once
//! to reach every full backend. Everything else is one agent's own and lives
//! in that agent's folder: Claude Code's `.claude` (its skills, commands,
//! subagents and workflows), Codex's `.codex`, Pi's `.pi` and Antigravity's
//! `.agents/plugins`. An adapter passes its own agent's folder to that agent
//! alone, untouched, and a launch on any other backend names it as not taken.
//!
//! Each adapter says how it takes the portable layer
//! ([`super::AgentBackend::portable`]): skills as a folder its agent is
//! pointed at, or as the skill index composed into its instructions. The
//! instructions are composed here, the same for every backend
//! ([`launch_instructions`]): the workspace's and the project's instruction
//! files the agent does not read itself, each once, then the skill index for
//! an agent that takes skills as text, then the Floti agent's body, then
//! Floti's own guide.
//!
//! Skills are the same `SKILL.md` folders in every agent under the Agent
//! Skills standard; where one name is a skill in both `.claude/skills` and
//! `.agents/skills`, Claude Code is given the one in `.claude/skills` and the
//! launch says so, unless both are the same real folder (a link between the
//! two shapes), which is one skill.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use floti_protocol::{WorkspacePart, WorkspaceSupport};

use super::shipped_skills::{self, ShippedSkills};
use super::{AgentBackend, AgentInstructions, Composition, Delivery, guidance};
use crate::workspace::render::frontmatter::{frontmatter_string, parse_note_frontmatter};

/// What one workspace project holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceProject {
    pub path: PathBuf,
    pub claude_md: Option<PathBuf>,
    pub agents_md: Option<PathBuf>,
    /// Its skills as Claude Code is given them: both folders, the one in
    /// `.claude/skills` winning a name both have.
    pub skills: Skills,
    /// `.agents/skills`, the portable skills.
    pub shared_skills: Option<PathBuf>,
    /// `.claude/skills`, Claude Code's own.
    pub claude_skills: Option<PathBuf>,
    /// `.claude/commands`.
    pub commands: Option<PathBuf>,
    /// `.claude/agents`.
    pub subagents: Option<PathBuf>,
    /// `.claude/workflows`.
    pub workflows: Option<PathBuf>,
    /// `.codex`, Codex's own.
    pub codex: Option<PathBuf>,
    /// `.pi`, Pi's own.
    pub pi: Option<PathBuf>,
    /// `.agents/plugins`, Antigravity's own.
    pub agents_plugins: Option<PathBuf>,
    /// Skill names in both `.claude/skills` and `.agents/skills` as two
    /// different folders; the one in `.claude/skills` is used.
    pub shadowed_skills: Vec<String>,
}

/// Where a project's skills come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skills {
    None,
    /// One skills folder, linked as it is.
    Folder(PathBuf),
    /// Skills from both shapes, each skill folder by its name.
    Each(BTreeMap<String, PathBuf>),
}

/// One skill in the skill index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillEntry {
    /// Its name: its `SKILL.md`'s `name`, or its folder's.
    pub name: String,
    /// What it is for, from its `SKILL.md`'s `description`.
    pub description: Option<String>,
    /// Its `SKILL.md`.
    pub file: PathBuf,
}

impl SkillEntry {
    /// The skill in `folder`, called `name` unless its `SKILL.md` says
    /// otherwise; `None` where there is no `SKILL.md` to read.
    pub fn read(name: String, folder: &Path) -> Option<Self> {
        let file = folder.join("SKILL.md");
        let text = std::fs::read_to_string(&file).ok()?;
        let front = parse_note_frontmatter(&text);
        let field = |key: &str| {
            frontmatter_string(front.data.as_ref(), key)
                .map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|value| !value.is_empty())
        };
        Some(Self {
            name: field("name").unwrap_or(name),
            description: field("description"),
            file,
        })
    }
}

impl WorkspaceProject {
    /// Reads the project at `path`. A part that is not there is `None`.
    pub fn read(path: &Path) -> Self {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let file = |name: &str| Some(path.join(name)).filter(|file| file.is_file());
        let dir = |parts: &[&str]| {
            let dir = parts.iter().fold(path.clone(), |dir, part| dir.join(part));
            dir.is_dir().then_some(dir)
        };
        let claude_skills = dir(&[".claude", "skills"]);
        let shared_skills = dir(&[".agents", "skills"]);
        let (skills, shadowed_skills) =
            merged_skills(claude_skills.as_deref(), shared_skills.as_deref());
        Self {
            claude_md: file("CLAUDE.md"),
            agents_md: file("AGENTS.md"),
            skills,
            shared_skills,
            claude_skills,
            commands: dir(&[".claude", "commands"]),
            subagents: dir(&[".claude", "agents"]),
            workflows: dir(&[".claude", "workflows"]),
            codex: dir(&[".codex"]),
            pi: dir(&[".pi"]),
            agents_plugins: dir(&[".agents", "plugins"]),
            shadowed_skills,
            path,
        }
    }

    /// The parts this project holds.
    pub fn parts(&self) -> Vec<WorkspacePart> {
        [
            (
                WorkspacePart::Instructions,
                self.claude_md.is_some() || self.agents_md.is_some(),
            ),
            (WorkspacePart::Skills, self.shared_skills.is_some()),
            (WorkspacePart::Commands, self.commands.is_some()),
            (WorkspacePart::Subagents, self.subagents.is_some()),
            (WorkspacePart::Workflows, self.workflows.is_some()),
            (WorkspacePart::ClaudeSkills, self.claude_skills.is_some()),
            (WorkspacePart::Codex, self.codex.is_some()),
            (WorkspacePart::Pi, self.pi.is_some()),
            (WorkspacePart::AgentsPlugins, self.agents_plugins.is_some()),
        ]
        .into_iter()
        .filter_map(|(part, held)| held.then_some(part))
        .collect()
    }

    /// Its instruction files, `CLAUDE.md` first.
    pub fn instruction_files(&self) -> impl Iterator<Item = &PathBuf> {
        self.claude_md.iter().chain(&self.agents_md)
    }

    /// The skills of its `.agents/skills` that an agent loading its
    /// `.claude/skills` by name does not already have: every one but those
    /// `.claude/skills` has a skill of the same name for. This is what of a
    /// session's own folder Claude Code is not given by its own walk.
    pub fn shared_skills_beside_claude(&self) -> Skills {
        let Some(shared) = &self.shared_skills else {
            return Skills::None;
        };
        let Some(claude) = &self.claude_skills else {
            return Skills::Folder(shared.clone());
        };
        let own = skill_folders(claude);
        let each: BTreeMap<String, PathBuf> = skill_folders(shared)
            .into_iter()
            .filter(|(name, _)| !own.contains_key(name))
            .collect();
        if each.is_empty() {
            Skills::None
        } else {
            Skills::Each(each)
        }
    }

    /// Each skill in `.agents/skills` with a `SKILL.md`, by folder name.
    pub fn shared_skill_entries(&self) -> Vec<SkillEntry> {
        let Some(skills) = &self.shared_skills else {
            return Vec::new();
        };
        skill_folders(skills)
            .into_iter()
            .filter_map(|(name, folder)| SkillEntry::read(name, &folder))
            .collect()
    }
}

/// Claude Code's view of a project's skills: one folder as it is, or both
/// folders by skill name with `.claude/skills` winning, and the names it won
/// over a different folder. A name whose two entries are one real folder
/// wins over nothing.
fn merged_skills(claude: Option<&Path>, shared: Option<&Path>) -> (Skills, Vec<String>) {
    match (claude, shared) {
        (None, None) => (Skills::None, Vec::new()),
        (Some(only), None) | (None, Some(only)) => (Skills::Folder(only.to_path_buf()), Vec::new()),
        (Some(claude), Some(shared)) => {
            let mut each = skill_folders(shared);
            let mut shadowed = Vec::new();
            for (name, folder) in skill_folders(claude) {
                if let Some(other) = each.get(&name)
                    && !same_folder(other, &folder)
                {
                    shadowed.push(name.clone());
                }
                each.insert(name, folder);
            }
            (Skills::Each(each), shadowed)
        }
    }
}

/// Each skill folder directly in `skills`, by name.
pub(crate) fn skill_folders(skills: &Path) -> BTreeMap<String, PathBuf> {
    let Ok(entries) = std::fs::read_dir(skills) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect()
}

/// Whether `dir` is `path` or a folder above it: whether an agent started in
/// `path` walks through `dir` looking for instruction files. By whole
/// components, so `repos/acme` is no ancestor of `repos/acme-ui`.
pub fn is_same_or_ancestor(dir: &Path, path: &Path) -> bool {
    normal(path).starts_with(normal(dir))
}

/// Whether `a` and `b` are the same real folder, through any link.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    normal(a) == normal(b)
}

fn normal(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// The name a launch gives a project: its folder's name, lowercased and
/// reduced to what a namespace can use, or `overlay` when nothing is left.
pub fn project_name(project: &Path) -> String {
    let base = project
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut clean = String::new();
    for c in base.chars() {
        let keep = c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-');
        let c = if keep { c } else { '-' };
        if c == '-' && clean.ends_with('-') {
            continue;
        }
        clean.push(c);
    }
    let clean = clean.trim_matches(|c| matches!(c, '-' | '.' | '_'));
    if clean.is_empty() {
        "overlay".to_owned()
    } else {
        clean.to_owned()
    }
}

/// Names for one launch's projects, made distinct: two projects can share a
/// folder name, and an agent may namespace what each gives by its name. None
/// is given the name Floti's own skills go under
/// ([`shipped_skills::PLUGIN`]).
pub fn project_names(projects: &[PathBuf]) -> Vec<String> {
    let mut taken = HashSet::from([shipped_skills::PLUGIN.to_owned()]);
    projects
        .iter()
        .map(|project| {
            let base = project_name(project);
            let mut name = base.clone();
            let mut n = 2;
            while !taken.insert(name.clone()) {
                name = format!("{base}-{n}");
                n += 1;
            }
            name
        })
        .collect()
}

/// A workspace project composed into a launch, under the name the launch
/// gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerProject {
    pub name: String,
    pub project: WorkspaceProject,
}

/// The `.agents/skills` of each project in `overlays` that has one: the
/// project, and the folder's path inside it.
pub fn shared_skill_folders(overlays: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    skill_folders_in(overlays, |project| project.shared_skills.as_ref())
}

/// The skills folder `of` finds in each project in `overlays`, as
/// [`shared_skill_folders`] answers them.
pub fn skill_folders_in(
    overlays: &[PathBuf],
    of: impl Fn(&WorkspaceProject) -> Option<&PathBuf>,
) -> Vec<(PathBuf, PathBuf)> {
    overlays
        .iter()
        .filter_map(|path| {
            let project = WorkspaceProject::read(path);
            let inside = of(&project)?.strip_prefix(&project.path).ok()?.to_owned();
            Some((project.path, inside))
        })
        .collect()
}

/// The portable layer of one launch: the workspace projects composed in, and
/// the project the session runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortableLayer {
    pub overlays: Vec<LayerProject>,
    /// The session's own folder, read as a project.
    pub project: WorkspaceProject,
    /// The highest folder the agent walks to from its working folder, or
    /// `None` for an agent that walks to the top of the drive.
    pub walk_root: Option<PathBuf>,
    /// The skills Floti ships into the launch, which no agent walks to.
    pub shipped: Vec<SkillEntry>,
    /// The agent reads one instruction file of a folder, the first there of
    /// those it reads, rather than each of them.
    pub reads_first_only: bool,
}

impl PortableLayer {
    /// The layer of `overlays`, named as [`project_names`] names them, for a
    /// session in `cwd`.
    pub fn read(overlays: &[PathBuf], cwd: &Path) -> Self {
        Self::new(
            project_names(overlays)
                .into_iter()
                .zip(overlays)
                .map(|(name, path)| LayerProject {
                    name,
                    project: WorkspaceProject::read(path),
                })
                .collect(),
            cwd,
        )
    }

    pub fn new(overlays: Vec<LayerProject>, cwd: &Path) -> Self {
        Self {
            overlays,
            project: WorkspaceProject::read(cwd),
            walk_root: None,
            shipped: Vec::new(),
            reads_first_only: false,
        }
    }

    /// The same layer, for an agent that reads only the first there of a
    /// folder's instruction files: the others are composed.
    pub fn reading_first_only(mut self) -> Self {
        self.reads_first_only = true;
        self
    }

    /// The same layer with the skills Floti ships into the launch, after
    /// every other.
    pub fn with_shipped(mut self, shipped: Option<&ShippedSkills>) -> Self {
        self.shipped = shipped.map_or_else(Vec::new, |shipped| shipped.skills.clone());
        self
    }

    /// The same layer, for an agent that walks from its working folder up
    /// to `root` and no further: a project above it is not read by the agent,
    /// so its files are composed.
    pub fn walked_from(mut self, root: PathBuf) -> Self {
        self.walk_root = Some(root);
        self
    }

    /// Whether the agent's own walk from its working folder reaches the
    /// folder `project`: it is the working folder or above it, and not above
    /// the walk's root.
    pub fn walks_to(&self, project: &Path) -> bool {
        is_same_or_ancestor(project, &self.project.path)
            && self
                .walk_root
                .as_deref()
                .is_none_or(|root| is_same_or_ancestor(root, project))
    }

    /// The projects of the layer the agent's own walk does not reach
    /// ([`Self::walks_to`]), the overlays first: a workspace above the
    /// repository the session runs in, or a project elsewhere. A session
    /// started at a workspace's root walks to it, so it is not among them.
    pub fn unwalked_projects(&self) -> impl Iterator<Item = &WorkspaceProject> {
        self.overlays
            .iter()
            .map(|overlay| &overlay.project)
            .chain(std::iter::once(&self.project))
            .filter(|project| !self.walks_to(&project.path))
    }

    /// Every instruction file of the layer the agent does not read itself,
    /// each once, composed into one text; `None` when there is none.
    ///
    /// The agent reads the files named in `reads_itself` from its working
    /// folder up: a project that is the working folder or above it gives
    /// those through the agent's own walk, so composing them would give the
    /// session the same instructions twice. Every other file is composed:
    /// the overlays' first, then the session's own folder's.
    ///
    /// A `CLAUDE.md` line that is exactly `@AGENTS.md` is Claude Code's
    /// import of the same folder's `AGENTS.md`, which only an agent that
    /// reads `CLAUDE.md` itself expands. For any other agent, in a folder
    /// that has an `AGENTS.md`, that line is dropped (the `AGENTS.md` reaches
    /// the agent on its own, walked or composed), and a `CLAUDE.md` left
    /// with nothing else is not composed.
    ///
    /// An agent that reads only the first of a folder's files
    /// ([`Self::reading_first_only`]) is given the others, and expands no
    /// import: it reads a `CLAUDE.md` only where there is no `AGENTS.md`.
    pub fn instructions(&self, reads_itself: &[String]) -> Option<String> {
        let expands_claude_imports =
            !self.reads_first_only && reads_itself.iter().any(|read| read == CLAUDE_MD);
        let sources = self
            .overlays
            .iter()
            .map(|overlay| (&overlay.project, Some(overlay.name.as_str())))
            .chain(std::iter::once((&self.project, None)));
        let mut seen = HashSet::new();
        let mut blocks = Vec::new();
        let mut any_agents_md = false;
        for (project, overlay) in sources {
            let walked = self.walks_to(&project.path);
            let read: Vec<PathBuf> = reads_itself
                .iter()
                .map(|name| project.path.join(name))
                .filter(|file| walked && project.instruction_files().any(|own| own == file))
                .take(if self.reads_first_only { 1 } else { usize::MAX })
                .collect();
            for file in project.instruction_files() {
                if read.contains(file) || !seen.insert(normal(file)) {
                    continue;
                }
                let Ok(mut content) = std::fs::read_to_string(file) else {
                    continue;
                };
                let is_agents_md = project.agents_md.as_ref() == Some(file);
                if !is_agents_md && project.agents_md.is_some() && !expands_claude_imports {
                    content = without_agents_md_import(&content);
                    if content.trim().is_empty() {
                        continue;
                    }
                }
                let path = project.path.display();
                any_agents_md |= is_agents_md;
                let heading = if is_agents_md {
                    format!("## Project instructions: {path} (AGENTS.md)")
                } else {
                    format!("## Project instructions: {path}")
                };
                let whose = match overlay {
                    Some(name) => format!("composed into this session as the `{name}` overlay"),
                    None => "the session's own folder".to_owned(),
                };
                blocks.push(format!(
                    "{heading}\n\nThese apply to work in `{path}`, {whose}.\n\n{}",
                    content.trim()
                ));
            }
        }
        if blocks.is_empty() {
            return None;
        }
        let files = if any_agents_md {
            "instruction files"
        } else {
            "CLAUDE.md files"
        };
        Some(format!(
            "# Composed project instructions\n\nThe following {files} belong to projects composed into this session. Each block says which project it governs.\n\n{}\n",
            blocks.join("\n\n---\n\n")
        ))
    }

    /// Every portable skill of the layer, each `SKILL.md` once: the overlays'
    /// first, then the session's own folder's, then Floti's own.
    pub fn skills(&self) -> Vec<SkillEntry> {
        let mut seen = HashSet::new();
        self.overlays
            .iter()
            .map(|overlay| &overlay.project)
            .chain(std::iter::once(&self.project))
            .flat_map(WorkspaceProject::shared_skill_entries)
            .chain(self.shipped.iter().cloned())
            .filter(|skill| seen.insert(normal(&skill.file)))
            .collect()
    }

    /// The skill index, for an agent that takes skills as text: each skill's
    /// name, what it is for and the path of its `SKILL.md`. `None` with no
    /// skills.
    pub fn skill_index(&self) -> Option<String> {
        index_of(self.skills())
    }

    /// The skill index of every skill the agent's own walk does not reach:
    /// those of the projects it does not walk to ([`Self::walks_to`]) and
    /// Floti's own.
    pub fn unwalked_skill_index(&self) -> Option<String> {
        let mut seen = HashSet::new();
        let skills = self
            .unwalked_projects()
            .flat_map(WorkspaceProject::shared_skill_entries)
            .chain(self.shipped.iter().cloned())
            .filter(|skill| seen.insert(normal(&skill.file)))
            .collect();
        index_of(skills)
    }

    /// The parts of the workspace's overlays that a backend taking a
    /// workspace as `support` says it has no equivalent for, each named once.
    pub fn not_taken(&self, support: &WorkspaceSupport) -> Vec<WorkspacePart> {
        let projects: Vec<&WorkspaceProject> = self
            .overlays
            .iter()
            .map(|overlay| &overlay.project)
            .collect();
        parts_not_taken_in(support, projects)
    }
}

const CLAUDE_MD: &str = "CLAUDE.md";

/// `content` without the lines that are exactly `@AGENTS.md`, surrounding
/// whitespace ignored: Claude Code's import of the folder's `AGENTS.md`.
fn without_agents_md_import(content: &str) -> String {
    content
        .lines()
        .filter(|line| line.trim() != "@AGENTS.md")
        .collect::<Vec<_>>()
        .join("\n")
}

/// The skill index of `skills`, or `None` with none. One skill alone, as a
/// session has with only Floti's own, is introduced in a sentence.
fn index_of(skills: Vec<SkillEntry>) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let lines: Vec<String> = skills
        .iter()
        .map(|skill| match &skill.description {
            Some(description) => format!(
                "- `{}`: {description} ({})",
                skill.name,
                skill.file.display()
            ),
            None => format!("- `{}` ({})", skill.name, skill.file.display()),
        })
        .collect();
    let how = if skills.len() == 1 {
        "When a task matches this description, read the SKILL.md and follow it."
    } else {
        "Each skill below is a folder whose SKILL.md says how to do one kind of task. When a task matches a skill's description, read its SKILL.md and follow it; files it names are in its folder."
    };
    Some(format!("# Skills\n\n{how}\n\n{}\n", lines.join("\n")))
}

/// The parts `projects` hold that a backend taking a workspace as `support`
/// says it has no equivalent for, each named once.
pub fn parts_not_taken_in<'a>(
    support: &WorkspaceSupport,
    projects: impl IntoIterator<Item = &'a WorkspaceProject>,
) -> Vec<WorkspacePart> {
    let mut not_taken: Vec<WorkspacePart> = projects
        .into_iter()
        .flat_map(WorkspaceProject::parts)
        .filter(|part| !support.takes(*part))
        .collect();
    not_taken.sort();
    not_taken.dedup();
    not_taken
}

/// `base` (the instructions composed so far, when there are any) with a
/// headed section for an agent's body after them. An agent with no body adds
/// nothing, and an agent with a body makes instructions where there were none.
pub fn with_agent_section(
    base: Option<String>,
    agent: Option<&AgentInstructions>,
) -> Option<String> {
    let Some(agent) = agent.filter(|agent| !agent.body.trim().is_empty()) else {
        return base;
    };
    let section = format!("# Agent: {}\n\n{}\n", agent.agent, agent.body.trim());
    Some(match base {
        Some(base) => format!("{}\n\n{section}", base.trim_end()),
        None => section,
    })
}

/// The instructions a launch on `backend` is given, in this order: the
/// workspace's and the project's instruction files it does not read itself,
/// each once; the skill index, when it takes skills as text; the Floti
/// agent's body; then Floti's own sections. `None` when there is nothing, and
/// for a backend that takes no portable part.
pub fn launch_instructions<B: AgentBackend + ?Sized>(
    backend: &B,
    layer: &PortableLayer,
    composition: &Composition,
) -> Option<String> {
    let delivery = backend.portable()?;
    let project = layer.instructions(&backend.workspace().instruction_files);
    let skills = match delivery.skills {
        Delivery::Text => layer.skill_index(),
        Delivery::Walked => layer.unwalked_skill_index(),
        Delivery::Folder => None,
    };
    let workspace = guidance::append(project, skills);
    guidance::append(
        with_agent_section(workspace, composition.instructions.as_ref()),
        backend.floti_instructions(composition),
    )
}

#[cfg(test)]
mod tests;
