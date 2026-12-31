//! Agent backends: which agent CLI runs a session, and what Floti can show
//! for it.
//!
//! The protocol does not assume Claude Code. Every session names its backend,
//! and each backend declares the features it supports, the way a client
//! declares what it can draw. A feature a backend does not declare is
//! [`Support::Unknown`]: shown as Unknown, never left out and never guessed.
//! Claude Code is the backend `claude-code`, the first one and not a special
//! case. A backend id this client has never heard of still decodes; the client
//! shows only what that backend declares.

use std::collections::BTreeMap;
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use crate::channels::sessions::EffortLevel;
use crate::version::ProtocolVersion;

/// Names an agent backend, such as `claude-code`.
///
/// Open-ended on purpose: a new backend on the host must not need a new
/// client to decode the sessions it runs.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(transparent)]
pub struct BackendId(String);

impl BackendId {
    /// Claude Code's id.
    pub const CLAUDE_CODE: &'static str = "claude-code";

    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn claude_code() -> Self {
        Self::new(Self::CLAUDE_CODE)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BackendId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Something Floti can do or show for a backend's sessions.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "camelCase")]
pub enum BackendFeature {
    /// Start a session.
    Run,
    /// Say whether a session is busy, idle or waiting, from the agent's own
    /// records.
    Status,
    /// Give a session Floti's agent tools for one launch.
    AgentTools,
    /// Reopen an earlier conversation.
    Resume,
    /// Read the agent's transcripts into history.
    History,
    /// Report usage, labelled with what it measures.
    Usage,
    /// Show and edit the agent's config files.
    Config,
    /// Say whether the agent is signed in, without opening a credential.
    SignInCheck,
}

impl BackendFeature {
    pub const ALL: [BackendFeature; 8] = [
        BackendFeature::Run,
        BackendFeature::Status,
        BackendFeature::AgentTools,
        BackendFeature::Resume,
        BackendFeature::History,
        BackendFeature::Usage,
        BackendFeature::Config,
        BackendFeature::SignInCheck,
    ];
}

/// One backend the host can run, and the features it declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackendDescriptor {
    pub id: BackendId,
    /// What to call it on screen, such as "Claude Code".
    pub name: String,
    /// What it supports. A feature a newer host names and this version does
    /// not know is dropped on decode, so it reads as Unknown here.
    #[serde(deserialize_with = "known_features")]
    #[schemars(with = "Vec<BackendFeature>")]
    pub features: Vec<BackendFeature>,
    /// How it takes a workspace: which instruction files it reads, and which
    /// parts of a workspace reach it and which it has no equivalent for.
    #[serde(default)]
    pub workspace: WorkspaceSupport,
    /// The models a launch can name for it, spelled as the agent's own model
    /// option takes them, in the order a picker lists them. Empty is an agent
    /// with no model to choose, or a host before protocol 4.4: the agent's
    /// own default runs.
    #[serde(default)]
    pub models: Vec<String>,
    /// Who provides each model, by its id, for a picker to group them by.
    /// Empty, and left out, for an agent that does not say: a picker then
    /// takes the part of the id before `/`, where every id has one. Added in
    /// 4.39.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, String>>", optional)]
    pub model_providers: BTreeMap<String, String>,
    /// The user's favorites among `models`, in their order, for a picker to
    /// put first. Empty, and left out, for an agent that keeps none. Added
    /// in 4.39.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub favorite_models: Vec<String>,
    /// The effort levels it takes, its own words, lowest first. Empty is an
    /// agent with no effort setting, or a host before protocol 4.4, and a
    /// launch that names one is refused.
    #[serde(default)]
    pub efforts: Vec<EffortLevel>,
    /// The levels of each model whose levels are not all of `efforts`, in
    /// the agent's order: a model it does not name takes `efforts`. Empty
    /// for an agent whose models all take the same, or a host before
    /// protocol 4.7, which a client before it is never sent.
    #[serde(default)]
    pub model_efforts: BTreeMap<String, Vec<EffortLevel>>,
    /// Whether it has Auto: a mode of its own in which the agent's own judge
    /// decides each action no rule names. Auto is offered only for a backend
    /// that has it. A host before protocol 4.4 sends none, which reads as no.
    #[serde(default)]
    pub auto: bool,
    /// Whether its own sandbox runs actions inside the workspace without
    /// asking in Ask and Accept edits, asking only before it leaves the
    /// sandbox: a launcher says so where such a backend is chosen with one
    /// of those modes. A host before protocol 4.5 sends none, which reads as
    /// no.
    #[serde(default)]
    pub sandbox_runs_workspace_actions: bool,
    /// The command a person types, before a conversation's id, to reopen it
    /// in the agent's own CLI in its folder, such as `claude --resume`:
    /// History's and the restore offer's resume line. None for a backend
    /// that cannot resume, or a host before protocol 4.6, and the line then
    /// names no command.
    #[serde(default)]
    pub resume_command: Option<String>,
    /// Whether it can run on the models of the host's computer
    /// (`localModels:status`), which a launch then names
    /// [`LOCAL_MODEL_PREFIX`](crate::channels::local_models::LOCAL_MODEL_PREFIX)
    /// and the model's id. They are not among `models`. A host before protocol
    /// 4.48 sends none, which reads as no.
    #[serde(default)]
    pub local_models: bool,
    /// Whether its own program has a sign-in for a provider of models, which
    /// `agents:connectProvider` opens in a plain terminal. Left out where it
    /// has none, as by a host before protocol 4.49.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub connects_providers: bool,
}

impl BackendDescriptor {
    /// A backend that takes the folder of a workspace and nothing else in it.
    pub fn new(
        id: BackendId,
        name: impl Into<String>,
        features: impl IntoIterator<Item = BackendFeature>,
    ) -> Self {
        let mut features: Vec<BackendFeature> = features.into_iter().collect();
        features.sort();
        features.dedup();
        Self {
            id,
            name: name.into(),
            features,
            workspace: WorkspaceSupport::default(),
            models: Vec::new(),
            model_providers: BTreeMap::new(),
            favorite_models: Vec::new(),
            efforts: Vec::new(),
            model_efforts: BTreeMap::new(),
            auto: false,
            sandbox_runs_workspace_actions: false,
            resume_command: None,
            local_models: false,
            connects_providers: false,
        }
    }

    /// The same backend, offering `models`, taking `efforts`, and having
    /// Auto as `auto` says.
    pub fn with_choices(
        mut self,
        models: impl IntoIterator<Item = impl Into<String>>,
        efforts: impl IntoIterator<Item = EffortLevel>,
        auto: bool,
    ) -> Self {
        self.models = models.into_iter().map(Into::into).collect();
        self.efforts = efforts.into_iter().collect();
        self.auto = auto;
        self
    }

    /// The same backend, with `providers` who provides each model and
    /// `favorites` the user's favorites among them.
    pub fn with_model_groups(
        mut self,
        providers: impl IntoIterator<Item = (String, String)>,
        favorites: impl IntoIterator<Item = String>,
    ) -> Self {
        self.model_providers = providers.into_iter().collect();
        self.favorite_models = favorites.into_iter().collect();
        self
    }

    /// The same backend, with `model_efforts` the levels of each model whose
    /// levels are not all of its own. A model whose levels are exactly the
    /// backend's is left out, since it takes them by default.
    pub fn with_model_efforts(
        mut self,
        model_efforts: impl IntoIterator<Item = (String, Vec<EffortLevel>)>,
    ) -> Self {
        self.model_efforts = model_efforts
            .into_iter()
            .filter(|(_, levels)| *levels != self.efforts)
            .collect();
        self
    }

    /// The levels `model` takes: its own where the descriptor names them,
    /// the backend's otherwise.
    pub fn efforts_of(&self, model: Option<&str>) -> &[EffortLevel] {
        model
            .and_then(|model| self.model_efforts.get(model.trim()))
            .unwrap_or(&self.efforts)
    }

    /// The same backend, saying whether its sandbox runs actions inside the
    /// workspace unasked in Ask and Accept edits.
    pub fn with_sandbox_runs_workspace_actions(mut self, unasked: bool) -> Self {
        self.sandbox_runs_workspace_actions = unasked;
        self
    }

    /// The same backend, reopened by `command` and a conversation's id.
    pub fn with_resume_command(mut self, command: Option<impl Into<String>>) -> Self {
        self.resume_command = command.map(Into::into);
        self
    }

    /// The same backend, saying whether it runs on the computer's models.
    pub fn with_local_models(mut self, runs: bool) -> Self {
        self.local_models = runs;
        self
    }

    /// The same backend, saying whether a provider can be connected in it.
    pub fn with_connects_providers(mut self, connects: bool) -> Self {
        self.connects_providers = connects;
        self
    }

    /// The same backend, taking a workspace as `workspace` says.
    pub fn with_workspace(mut self, workspace: WorkspaceSupport) -> Self {
        self.workspace = workspace;
        self
    }

    /// This backend as a connection speaking `protocol` is told it: its
    /// workspace support names only the parts that version can read.
    pub fn known_at(&self, protocol: ProtocolVersion) -> Self {
        Self {
            workspace: self.workspace.known_at(protocol),
            ..self.clone()
        }
    }

    pub fn support(&self, feature: BackendFeature) -> Support {
        if self.features.contains(&feature) {
            Support::Declared
        } else {
            Support::Unknown
        }
    }

    /// `value()` when this backend declares `feature`, and Unknown when it
    /// does not, so a caller cannot show a value the backend never claimed.
    pub fn answer<T>(&self, feature: BackendFeature, value: impl FnOnce() -> T) -> Knowable<T> {
        match self.support(feature) {
            Support::Declared => Knowable::Known(value()),
            Support::Unknown => Knowable::Unknown,
        }
    }
}

/// A part of a workspace: what a profile's workspace can give a session besides
/// its folder.
///
/// Two are portable, written to reach every full backend: instructions and
/// the skills in `.agents/skills`. Every other part is one agent's own, kept
/// in that agent's folder and passed to that agent alone.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "camelCase")]
pub enum WorkspacePart {
    /// Project instructions, `CLAUDE.md` and `AGENTS.md`. Portable.
    Instructions,
    /// `SKILL.md` folders in `.agents/skills`, the same in every agent under
    /// the Agent Skills standard. Portable.
    Skills,
    /// Claude Code's slash commands, `.claude/commands`.
    Commands,
    /// Claude Code's subagent definitions, `.claude/agents`.
    Subagents,
    /// Claude Code's workflow scripts, `.claude/workflows`.
    Workflows,
    /// Skills kept in `.claude/skills`, Claude Code's own.
    ClaudeSkills,
    /// Codex's own folder, `.codex`: its prompts and plugins.
    Codex,
    /// Pi's own folder, `.pi`: its extensions, packages and prompt templates.
    Pi,
    /// Antigravity's plugins, `.agents/plugins`.
    AgentsPlugins,
}

impl WorkspacePart {
    pub const ALL: [WorkspacePart; 9] = [
        WorkspacePart::Instructions,
        WorkspacePart::Skills,
        WorkspacePart::Commands,
        WorkspacePart::Subagents,
        WorkspacePart::Workflows,
        WorkspacePart::ClaudeSkills,
        WorkspacePart::Codex,
        WorkspacePart::Pi,
        WorkspacePart::AgentsPlugins,
    ];

    /// The parts written to reach every full backend.
    pub const PORTABLE: [WorkspacePart; 2] = [WorkspacePart::Instructions, WorkspacePart::Skills];

    /// Whether this part reaches every full backend, rather than one agent's
    /// own.
    pub fn is_portable(self) -> bool {
        Self::PORTABLE.contains(&self)
    }

    /// Whether a connection speaking `protocol` can read this part's name.
    ///
    /// `WorkspacePart` takes no unknown name, so a part a client's version
    /// does not have would fail to decode the whole frame carrying it. The
    /// host leaves such parts out of what it sends that client.
    pub fn known_at(self, protocol: ProtocolVersion) -> bool {
        match self {
            WorkspacePart::Instructions
            | WorkspacePart::Skills
            | WorkspacePart::Commands
            | WorkspacePart::Subagents
            | WorkspacePart::Workflows => true,
            WorkspacePart::ClaudeSkills
            | WorkspacePart::Codex
            | WorkspacePart::Pi
            | WorkspacePart::AgentsPlugins => protocol >= ProtocolVersion::new(4, 4),
        }
    }
}

/// How a backend takes a workspace, declared before a launch so a client can
/// say what an agent will and will not get.
///
/// The default is a plain session's: the folder and nothing else, because Floti
/// cannot know where an unknown CLI reads. Every part in [`WorkspacePart::ALL`]
/// is in exactly one of `takes` and `cannot_take`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSupport {
    /// The instruction file names it reads, such as `CLAUDE.md` and
    /// `AGENTS.md`, in the order it reads them.
    pub instruction_files: Vec<String>,
    /// The parts that reach it.
    pub takes: Vec<WorkspacePart>,
    /// The parts it has no equivalent for. A launch names each one of these a
    /// workspace holds.
    pub cannot_take: Vec<WorkspacePart>,
    /// What it keeps in a project, each a path from the project's folder,
    /// a folder's ending in `/`, in the order a project page lists them
    /// (`.claude/`, `CLAUDE.md`, `.claude/settings.json`). One at the
    /// folder's top level marks a folder as a project. Empty for a backend
    /// that keeps nothing there, and from a host before protocol 4.11.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub project_files: Vec<String>,
}

impl WorkspaceSupport {
    /// A backend that takes `takes`, reading `instruction_files`, and has no
    /// equivalent for any other part.
    pub fn taking(
        instruction_files: impl IntoIterator<Item = impl Into<String>>,
        takes: impl IntoIterator<Item = WorkspacePart>,
    ) -> Self {
        let mut takes: Vec<WorkspacePart> = takes.into_iter().collect();
        takes.sort();
        takes.dedup();
        let cannot_take = WorkspacePart::ALL
            .into_iter()
            .filter(|part| !takes.contains(part))
            .collect();
        Self {
            instruction_files: instruction_files.into_iter().map(Into::into).collect(),
            takes,
            cannot_take,
            project_files: Vec::new(),
        }
    }

    /// The same support, keeping `files` in a project: [`Self::project_files`].
    pub fn keeping(mut self, files: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.project_files = files.into_iter().map(Into::into).collect();
        self
    }

    /// The project files that mark a folder as a project: those at its top
    /// level, by name, without a folder's `/`.
    pub fn project_markers(&self) -> impl Iterator<Item = &str> {
        self.project_files.iter().filter_map(|file| {
            let name = file.strip_suffix('/').unwrap_or(file);
            (!name.is_empty() && !name.contains('/')).then_some(name)
        })
    }

    pub fn takes(&self, part: WorkspacePart) -> bool {
        self.takes.contains(&part)
    }

    /// The same support as a connection speaking `protocol` is told it: only
    /// the parts that version can read.
    pub fn known_at(&self, protocol: ProtocolVersion) -> Self {
        let known = |parts: &[WorkspacePart]| {
            parts
                .iter()
                .copied()
                .filter(|part| part.known_at(protocol))
                .collect()
        };
        Self {
            instruction_files: self.instruction_files.clone(),
            takes: known(&self.takes),
            cannot_take: known(&self.cannot_take),
            project_files: self.project_files.clone(),
        }
    }
}

impl Default for WorkspaceSupport {
    fn default() -> Self {
        Self::taking(Vec::<String>::new(), [])
    }
}

/// Whether a backend declares a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum Support {
    Declared,
    /// Not declared, or declared by a backend this client does not know.
    /// Shown as Unknown.
    Unknown,
}

/// A value Floti either has or could not get.
///
/// "Could not look" and "nothing there" are never merged: `Known([])` is an
/// answer, `Unknown` is the absence of one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "state", content = "value", rename_all = "camelCase")]
pub enum Knowable<T> {
    Known(T),
    Unknown,
}

impl<T> Knowable<T> {
    pub fn is_known(&self) -> bool {
        matches!(self, Knowable::Known(_))
    }

    pub fn known(self) -> Option<T> {
        match self {
            Knowable::Known(value) => Some(value),
            Knowable::Unknown => None,
        }
    }
}

/// Every feature with its support for one backend, in [`BackendFeature::ALL`]
/// order. `None` is a backend the host did not describe: every feature is
/// Unknown.
pub fn feature_table(backend: Option<&BackendDescriptor>) -> [(BackendFeature, Support); 8] {
    BackendFeature::ALL.map(|feature| {
        (
            feature,
            backend.map_or(Support::Unknown, |descriptor| descriptor.support(feature)),
        )
    })
}

fn known_features<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<BackendFeature>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    Ok(names
        .into_iter()
        .filter_map(|name| {
            ciborium::Value::Text(name)
                .deserialized::<BackendFeature>()
                .ok()
        })
        .collect())
}
