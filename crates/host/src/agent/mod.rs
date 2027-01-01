//! Agent backends: every agent CLI the host runs, behind one trait.
//!
//! A backend says how to launch its agent, and each thing Floti can show for
//! it beyond running is an optional part: resume, status, agent tools,
//! history, config files, commands and the sign-in check. What a backend
//! declares ([`AgentBackend::capabilities`]) is derived from which parts it
//! has, so a declaration and an answer cannot disagree, and asking a backend
//! for a part it lacks answers Unknown ([`BackendAnswers`]), never an empty
//! list or a zero.
//!
//! A backend composes a [`Launch`] and never spawns anything: the session
//! module runs its [`LaunchSpec`] in a pty, so every backend gets the same
//! environment, process-tree handling and screen. What a launch needs on disk
//! (agent tool registration, settings, composed instructions, overlays) goes
//! in a [`LaunchFolder`] under Floti's data folder, never into the agent's own
//! config, and is removed when the session ends.
//!
//! Every backend lists the credential paths it must never open
//! ([`AgentBackend::credential_paths`]); nothing in the host opens them.
//!
//! What the agents feature needs from an agent is asked here too, and the
//! agents feature names no agent: [`AgentBackend::tool_support`] says whether
//! the agent moves a long tool call to the background, supports MCP tasks and
//! has MCP tools at all; an agent's [`ToolRules`] are written once and each
//! adapter translates them or refuses the first it cannot enforce
//! ([`AgentBackend::check_rules`]); and the shell commands a launch allows up
//! front are rendered by the adapter beside the allowed tools
//! ([`AgentTools::command_rule`]). The keys that give an agent a turn (paste,
//! submit, stop and the pause between) are the adapter's too
//! ([`AgentBackend::input`], [`AgentInput`]).
//!
//! A backend whose rules Floti decides has a hook binding
//! ([`AgentBackend::hook`], [`HookBinding`]): how `floti hook` is given for
//! one launch, and the agent's event format, whose tool map says which of
//! its tools is which kind of action and which are its own bookkeeping. The
//! host writes such a launch's rules into its launch folder before the agent
//! starts and names the folder in `FLOTI_LAUNCH_DIR`. Each backend names
//! where its status comes from ([`AgentBackend::status_origin`]): its own
//! records, the hook's record in the launch folder, the OSC 7501 reports its
//! program writes with the hook's record naming its conversation, or only
//! those reports.

pub mod antigravity;
pub mod ask;
pub mod availability;
pub mod catalogs;
pub mod claude_code;
pub mod codex;
pub mod commands;
pub(crate) mod config_listing;
pub mod edits;
#[cfg(test)]
pub(crate) mod first_message;
pub mod guidance;
pub mod hook;
pub mod input;
pub mod kept_version;
pub mod launch_folder;
pub mod live;
pub mod local;
pub mod lock_registry;
pub mod opencode;
pub mod orders;
pub mod pi;
pub mod pictures;
mod plain;
pub mod rules;
pub mod shipped_skills;
pub mod transcript;
pub mod workspace;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::{
    BackgroundSession, EffortLevel, PiOptions, SessionActivity,
};
use floti_protocol::channels::workspace::ConfigFile;
use floti_protocol::{
    BackendDescriptor, BackendFeature, BackendId, Knowable, WorkspacePart, WorkspaceSupport,
};

use crate::history::reading::{Listed, ReadOn, Reading};
use crate::platform::command_shell::ShellFamily;
use crate::platform::launcher::command_line::{CommandLineRules, Overrun};
use crate::session::ReportedStatus;
use crate::{Error, Result};

pub use antigravity::AntigravityBackend;
pub use claude_code::ClaudeCodeBackend;
pub use codex::CodexBackend;
pub use hook::{EventFormat, HookCommand};
pub use input::{AgentInput, Chord, DuringTurn, PictureInput, PromptKeys};
pub use launch_folder::{HookStatus, LaunchFolder, sweep_launch_folders};
pub use opencode::OpenCodeBackend;
pub use pi::PiBackend;
pub use plain::PlainCommandBackend;

/// One agent CLI the host can run.
pub trait AgentBackend: Send + Sync {
    /// The backend's id, such as `claude-code`.
    fn id(&self) -> &BackendId;

    /// What to call it on screen, such as "Claude Code".
    fn name(&self) -> &str;

    /// What to run for a new session. Files the launch needs go in `folder`.
    fn launch(&self, request: &LaunchRequest, folder: &LaunchFolder) -> Result<Launch>;

    /// Reopening an earlier conversation, in the folder history recorded.
    fn resumer(&self) -> Option<&dyn Resumer> {
        None
    }

    /// Whether a session is busy, idle or waiting, from the agent's own
    /// records.
    fn status(&self) -> Option<&dyn StatusSource> {
        None
    }

    /// Every live session the agent's own records list on this machine,
    /// whoever started it: what the outside list, the tree and
    /// `sessions_list` show beside the host's own sessions. The default is
    /// the [`StatusSource`]'s registry; `None` for a backend that keeps no
    /// such records. A backend whose records list its sessions but say
    /// nothing of what they are doing has a registry and no status source.
    fn registry(&self) -> Option<Knowable<Vec<LiveRecord>>> {
        self.status().map(StatusSource::registry)
    }

    /// Where the session's status comes from. The default is the agent's
    /// own records when it has a [`StatusSource`], and otherwise only the
    /// OSC 7501 reports its program writes.
    fn status_origin(&self) -> StatusOrigin {
        if self.status().is_some() {
            StatusOrigin::Records
        } else {
            StatusOrigin::Reports
        }
    }

    /// What `report`, the last one a session's program wrote (OSC 7501),
    /// says of the session, given what `floti hook` last wrote for it. The
    /// default is the report as sent. An agent that reports a rest in another
    /// state's words reads it here as what it is; every reader of a session's
    /// status in the host takes the reading, and the report itself is kept as
    /// the program sent it.
    fn read_status_report(
        &self,
        report: ReportedStatus,
        _hook: Option<&HookStatus>,
    ) -> ReportedStatus {
        report
    }

    /// Whether a session launched in `folder`, its launch folder, takes its
    /// first message, for an agent that Floti's rules reach only once
    /// something of Floti's runs in it. The host types nothing before that,
    /// and ends a session that does not get there. The default, for one whose
    /// rules hold from its start, is that it does.
    fn readiness(&self, _folder: &Path) -> Readiness {
        Readiness::Ready
    }

    /// How `floti hook` is given to the agent for one launch, for an agent
    /// whose rules Floti decides; `None`, the default, for one whose rules
    /// its own flags carry.
    fn hook(&self) -> Option<&dyn HookBinding> {
        None
    }

    /// Floti's agent tools, given for one launch.
    fn agent_tools(&self) -> Option<&dyn AgentTools> {
        None
    }

    /// How Floti's permission choice maps to the agent's own flags.
    fn permissions(&self) -> Option<&dyn Permissions> {
        None
    }

    /// Whether the agent has Remote Control: a session it can be reached in
    /// from another device, under a name. A launch of an agent without it is
    /// given no name for one and runs as it would otherwise.
    fn remote_control(&self) -> bool {
        false
    }

    /// The agent's transcripts, read only.
    fn history(&self) -> Option<&dyn HistorySource> {
        None
    }

    /// The agent's conversations, readable while it writes them. `None`, the
    /// default, for one whose records Floti does not read: its sessions'
    /// conversations are not known, which is never told as empty.
    fn live_conversations(&self) -> Option<&dyn live::LiveConversations> {
        None
    }

    /// The agent's config files. A credential file among them is listed
    /// from its directory entry and never opened.
    fn config(&self) -> Option<&dyn ConfigSource> {
        None
    }

    /// The commands the agent takes behind a `/`. `None`, the default, for
    /// one that takes none Floti knows of.
    fn commands(&self) -> Option<&dyn commands::AgentCommands> {
        None
    }

    /// Whether the agent is signed in, decided without opening a credential.
    fn sign_in(&self) -> Option<&dyn SignInCheck> {
        None
    }

    /// The command a person runs once to finish the agent's own first-run
    /// setup, while it is not finished: until then the agent stops on a
    /// screen of its own that nobody at a child's terminal answers. `None`,
    /// the default, when it is finished or the agent has none. Read from the
    /// agent's own state, without running it, before its sign-in is asked.
    fn unfinished_setup(&self) -> Option<&'static str> {
        None
    }

    /// The version of the agent's program, where it is older than any Floti can
    /// run: a session is refused with [`TooOld::sentence`]. `None`, the
    /// default, for one that can run, one that is not there and an agent whose
    /// every version runs. Without `ask` it goes by what the program said
    /// before, and nothing is run.
    fn too_old(&self, ask: bool) -> Option<TooOld> {
        let _ = ask;
        None
    }

    /// The sessions the agent runs in the background, which its own CLI
    /// shows in a terminal and stops; `None`, the default, for an agent that
    /// has none.
    fn background(&self) -> Option<&dyn BackgroundSessions> {
        None
    }

    /// Pi, where this is it: what its page and its tools set up
    /// ([`pi::setup`]).
    fn as_pi(&self) -> Option<&PiBackend> {
        None
    }

    /// The agent's executable as setup sees it: where the host finds it, the
    /// version it reports, and one the user chose instead.
    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        None
    }

    /// Every path holding one of the agent's credentials. Nothing in the host
    /// opens these; a backend's readers skip them by name.
    fn credential_paths(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    /// The versions this backend was built against. Outside them a launch
    /// warns and still runs.
    fn tested_range(&self) -> Option<TestedVersions> {
        None
    }

    /// How it takes a workspace. A plain session's answer, the default, is the
    /// folder and nothing else.
    fn workspace(&self) -> WorkspaceSupport {
        WorkspaceSupport::default()
    }

    /// The keys a parent presses to give this agent a turn: the paste markers,
    /// the submit key, the stop key and the pause between a paste and the
    /// submit. An agent that takes turns declares them, and nothing outside
    /// its adapter names its keys. The default is a plain command line's
    /// answer: none, so a plain shell or command takes no turns.
    fn input(&self) -> Option<AgentInput> {
        None
    }

    /// What its agent does with a tool call, as this adapter declares it.
    /// The default is a plain command line's answer: it moves no call to the
    /// background and supports no MCP tasks, and it has MCP tools only when
    /// it takes agent tools.
    fn tool_support(&self) -> ToolSupport {
        ToolSupport {
            backgrounds_long_calls: false,
            keeps_long_calls: false,
            background_command_wakes: false,
            mcp_tasks: false,
            mcp_tools: self.agent_tools().is_some(),
        }
    }

    /// The sentence of Floti's `floti agent` guide on waiting, which is the
    /// one thing about waiting that differs by agent. Every agent that can is
    /// told to wait in the background, which a person talking to it does not
    /// end: one woken by a finished background command that also answers its
    /// tool calls as tasks is told to wait either way, one with no tasks to
    /// wait in a background command, one that keeps a long call open that the
    /// wait holds up its turn, and any other that the wait answers at once and
    /// to call it again.
    fn waiting_guidance(&self) -> &'static str {
        let support = self.tool_support();
        if support.keeps_long_calls {
            guidance::HOLDS_THE_TURN
        } else if !support.background_command_wakes {
            guidance::ANSWERS_AT_ONCE
        } else if support.mcp_tasks {
            guidance::WAITS_IN_A_TASK
        } else {
            guidance::WAKES_ON_BACKGROUND_COMMAND
        }
    }

    /// The sentence of Floti's `floti agent` guide on a way of the agent's own
    /// to message a child, beside Floti's queue, or `None` when it has none,
    /// the default.
    fn messaging_guidance(&self) -> Option<&'static str> {
        None
    }

    /// Whether a `floti` command the agent runs in its shell reaches the host,
    /// which listens on loopback. An agent whose shell is in a sandbox that
    /// refuses it says no, and Floti's instructions then name only the tools.
    fn shell_reaches_host(&self) -> bool {
        true
    }

    /// How the agent calls a tool of an MCP server, as a sentence for Floti's
    /// instructions, or `None` for an agent whose tools are simply called, the
    /// default. The instructions then say what each server is for as well,
    /// which such an agent is not shown.
    fn tool_call_guidance(&self) -> Option<&'static str> {
        None
    }

    /// The instructions Floti adds on its own for `composition`: what a child
    /// is told about its parent, the ask to title itself, the rules for
    /// Floti's tools and the guide to agents, or `None` when it adds none. An adapter that takes instructions composes this beside
    /// the agent's body.
    fn floti_instructions(&self, composition: &Composition) -> Option<String> {
        guidance::floti_sections(
            composition,
            &guidance::AgentWords {
                waiting: self.waiting_guidance(),
                messaging: self.messaging_guidance(),
                shell_reaches_host: self.shell_reaches_host(),
                tool_call: self.tool_call_guidance(),
            },
        )
    }

    /// Whether the agent can enforce each of `rules`, and if it cannot, a
    /// refusal naming the first rule it cannot and this backend. Nothing is
    /// launched either way. An agent with no way to take a rule enforces
    /// none of them, so the default refuses any rule at all.
    ///
    /// Where `floti hook` decides the agent's rules, it enforces every rule
    /// Floti's grammar reads and every mode but Auto, which it takes only
    /// where the agent has a judge of its own ([`Self::has_auto`]): the hook
    /// then leaves every action no rule names to that judge. Elsewhere the
    /// agent's own flags must carry each rule ([`Permissions::can_enforce`]).
    ///
    /// # Errors
    ///
    /// [`Error::Backend`] naming the rule, such as
    /// `other-agent cannot enforce the disallowed_tools rule Bash(rm:*)`.
    fn check_rules(&self, rules: &ToolRules) -> Result<()> {
        let auto = ToolRule::PermissionMode(PermissionMode::Auto);
        for rule in rules.rules() {
            let enforced = match self.hook() {
                Some(_) => hook::enforces(&rule) || rule == auto && self.has_auto(),
                None => self
                    .permissions()
                    .is_some_and(|permissions| permissions.can_enforce(&rule)),
            };
            if !enforced {
                return Err(Error::backend(self.id(), format!("enforce the {rule}")));
            }
        }
        Ok(())
    }

    /// The mode an agent's child runs in when neither its agent nor its
    /// profile names one, since a child has nobody to answer its prompts:
    /// auto, where the agent has a mode that judges each action in place of
    /// a person; else Don't ask, where `floti hook` decides its rules, so the
    /// child runs on its agent's rules and what they do not allow is refused
    /// rather than left on a prompt; else `None`, the agent's own default.
    fn unattended_mode(&self) -> Option<PermissionMode> {
        if self.has_auto() {
            Some(PermissionMode::Auto)
        } else if self.hook().is_some() {
            Some(PermissionMode::DontAsk)
        } else {
            None
        }
    }

    /// The models a launch can name, spelled as the agent's own model option
    /// takes them, in the order a picker lists them. The default is none: an
    /// agent with no model to choose runs its own.
    fn models(&self) -> Vec<String> {
        Vec::new()
    }

    /// The effort levels the agent takes, its own words as its effort option
    /// spells them, lowest first. The default is none: an agent with no
    /// effort setting.
    fn efforts(&self) -> Vec<EffortLevel> {
        Vec::new()
    }

    /// The effort levels `model` takes, lowest first: by default every level
    /// the agent takes. An agent whose models differ in their levels says
    /// each model's, and refuses a launch that gives a model one it lacks.
    fn efforts_of(&self, model: &str) -> Vec<EffortLevel> {
        let _ = model;
        self.efforts()
    }

    /// The levels a start that names no model is judged against: by default
    /// [`AgentBackend::efforts`]. An agent whose levels are still being read
    /// waits for the read within its bound, as a launch does, so a level is
    /// never refused only because the first read has not answered yet.
    fn efforts_for_start(&self) -> Vec<EffortLevel> {
        self.efforts()
    }

    /// The levels of each listed model whose levels differ from
    /// [`AgentBackend::efforts`], for a picker to narrow to the chosen
    /// model's. None by default: every model takes the agent's levels.
    fn model_efforts(&self) -> Vec<(String, Vec<EffortLevel>)> {
        Vec::new()
    }

    /// Who provides each listed model, for a picker to group them by. None
    /// by default: a picker then goes by the part of the id before `/`.
    fn model_providers(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// The user's favorites among [`AgentBackend::models`], in their order,
    /// from the agent's own settings, for a picker to put first. None by
    /// default.
    fn favorite_models(&self) -> Vec<String> {
        Vec::new()
    }

    /// Starts reading, off the caller's thread, what [`AgentBackend::models`]
    /// and [`AgentBackend::efforts`] come from where the agent has to be
    /// asked for it; until it has been read they answer without it. Nothing
    /// by default: an agent whose choices are fixed asks nothing.
    fn read_choices_ahead(&self) {}

    /// Whether that is read as the host starts, as by default, or only once a
    /// client looks at what there is to choose: for an agent whose every run
    /// does something of its own.
    fn reads_choices_at_start(&self) -> bool {
        true
    }

    /// Has `told` called whenever a read of the agent's choices ends with
    /// others than were offered until then. The default reads none.
    fn tell_choices_read(&self, _told: ChoicesRead) {}

    /// Waits up to `within` for a read [`AgentBackend::read_choices_ahead`]
    /// started to settle. Nothing to wait for by default.
    fn choices_read_within(&self, within: std::time::Duration) {
        let _ = within;
    }

    /// Whether it can run on the models of this computer: a launch that names
    /// one ([`LOCAL_MODEL_PREFIX`](floti_protocol::channels::local_models::LOCAL_MODEL_PREFIX)
    /// and its id) is refused elsewhere. The default is no.
    fn local_models(&self) -> bool {
        false
    }

    /// Whether it speaks OpenAI's responses to a local model, and no chat
    /// completions: a server of the user's may lack them. The default is no.
    fn needs_responses(&self) -> bool {
        false
    }

    /// How a provider of models is connected in it, where it can be.
    fn provider_sign_in(&self) -> Option<&dyn ProviderSignIn> {
        None
    }

    /// Whether every launch is given the local models
    /// ([`Composition::local_model_list`]), for an agent that does not ask for
    /// them as it runs. It matters only where [`Self::local_models`] is.
    fn local_models_listed_at_launch(&self) -> bool {
        false
    }

    /// Whether a conversation can go from a local model to one of the agent's
    /// own and back. The default is yes; it matters only where
    /// [`Self::local_models`] is.
    fn crosses_to_local_models(&self) -> bool {
        true
    }

    /// The model conversation `conversation_id` was on last, by the agent's
    /// own record of it; `None`, the default, where that does not say.
    fn recorded_model(&self, conversation_id: &str) -> Option<local::RecordedModel> {
        let _ = conversation_id;
        None
    }

    /// Whether the agent has an effort setting a launch can pass, which is
    /// whether it takes any level. An agent that gives an effort for a
    /// backend without one is refused, naming the effort and the backend,
    /// rather than started with it dropped.
    fn takes_effort(&self) -> bool {
        !self.efforts().is_empty()
    }

    /// Whether the agent has Auto, a mode in which its own judge decides each
    /// action: whether its permissions can enforce it.
    fn has_auto(&self) -> bool {
        let auto = ToolRule::PermissionMode(PermissionMode::Auto);
        self.permissions()
            .is_some_and(|permissions| permissions.can_enforce(&auto))
    }

    /// How the adapter hands its agent each portable part of a workspace
    /// (instructions and the skills in `.agents/skills`), or `None` for an
    /// agent that takes none, as a plain command line does. Every full
    /// backend takes both; [`workspace::launch_instructions`] composes what
    /// it is given as text, the same for every backend.
    fn portable(&self) -> Option<PortableDelivery> {
        None
    }

    /// Whether the adapter composes [`Composition::instructions`] into the
    /// session's own instructions: every backend that takes the portable
    /// layer does. An agent with a body is refused on a backend that does
    /// not, naming it, rather than started without the body.
    fn takes_instructions(&self) -> bool {
        self.portable().is_some()
    }

    /// Whether the agent's own sandbox runs actions inside the workspace
    /// without asking in Ask and Accept edits, where Floti's modes would ask:
    /// an agent whose modes are its own and whose sandbox bounds what it does
    /// unasked. It asks only before leaving the sandbox. The default is no.
    fn sandbox_runs_workspace_actions(&self) -> bool {
        false
    }

    /// Gives the backend what tells it where sessions ran, once and before
    /// anything is asked of its conversations: for an agent that keeps some
    /// where a project's own settings say. It is asked at each look, and
    /// takes no lock of the store's. The default has no use for it.
    fn use_whereabouts(&self, _read: Arc<WhereaboutsRead>) {}

    /// Gives the backend Floti's data folder, once and before anything is
    /// asked of its conversations: for an agent whose conversations Floti
    /// keeps copies of. The default has no use for it.
    fn use_data_folder(&self, _data: &Path) {}

    /// A launch is over, and its folder, `folder`, is about to be removed:
    /// what the agent wrote there that outlives it is taken now. It may be a
    /// launch of any backend's. The default takes nothing.
    fn launch_over(&self, _folder: &Path) {}

    /// Why `launch` cannot start, its command line being past what the OS
    /// starts (`overrun`), and what the person launching can do. A backend
    /// that puts a session's own content on its command line says which part
    /// made it long and how to shorten it.
    fn command_line_too_long(&self, launch: &Launch, overrun: &Overrun) -> String {
        let _ = (launch, overrun);
        format!(
            "{} cannot start this session: its command line is too long. Start it with fewer projects, rules or tools.",
            self.name()
        )
    }

    /// The backend's id, name and declared features, derived from the parts
    /// it has, with its models, its effort levels and whether it has Auto.
    fn capabilities(&self) -> BackendDescriptor {
        let parts = [
            (BackendFeature::Run, true),
            (BackendFeature::Resume, self.resumer().is_some()),
            (
                BackendFeature::Status,
                self.status_origin() != StatusOrigin::Reports,
            ),
            (BackendFeature::AgentTools, self.agent_tools().is_some()),
            (BackendFeature::History, self.history().is_some()),
            // No backend reports usage: the feature stays in the protocol
            // until its next major, and nothing declares it.
            (BackendFeature::Usage, false),
            (BackendFeature::Config, self.config().is_some()),
            (BackendFeature::SignInCheck, self.sign_in().is_some()),
        ];
        BackendDescriptor::new(
            self.id().clone(),
            self.name(),
            parts
                .into_iter()
                .filter_map(|(feature, has)| has.then_some(feature)),
        )
        .with_workspace(self.workspace())
        .with_choices(self.models(), self.efforts(), self.has_auto())
        .with_model_groups(self.model_providers(), self.favorite_models())
        .with_model_efforts(self.model_efforts())
        .with_sandbox_runs_workspace_actions(self.sandbox_runs_workspace_actions())
        .with_resume_command(self.resumer().map(Resumer::command))
        .with_local_models(self.local_models())
        .with_connects_providers(self.provider_sign_in().is_some())
    }
}

/// Whether `model` names one of this computer's own models for a session of
/// `backend`. One it lists itself by such a name is the backend's.
pub fn is_local_model_of(backend: &dyn AgentBackend, model: &str) -> bool {
    backend.local_models()
        && floti_protocol::channels::local_models::local_model_id(model).is_some()
        && !backend.models().iter().any(|listed| listed == model.trim())
}

/// Why `backend` cannot start on `model`, a sentence, when that is one of this
/// computer's own models and the backend runs on none. A model of that name
/// the backend lists itself is the backend's.
pub fn local_model_refused(backend: &dyn AgentBackend, model: Option<&str>) -> Option<String> {
    let model = model
        .filter(|model| floti_protocol::channels::local_models::local_model_id(model).is_some())?;
    let lists = || backend.models().iter().any(|listed| listed == model.trim());
    (!backend.local_models() && !lists()).then(|| {
        format!(
            "{} does not run on local models. Choose another model or program.",
            backend.name()
        )
    })
}

/// Where a backend's status comes from. Whichever it is wins; the OSC 7501
/// reports a session's program writes fill in only while it says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusOrigin {
    /// The agent's own records ([`AgentBackend::status`]).
    Records,
    /// The record `floti hook` writes into the launch folder.
    Hook,
    /// The OSC 7501 reports the agent writes itself, unasked, which say what
    /// it is doing; the record `floti hook` writes into the launch folder
    /// names its conversation and process, and says what it is doing only
    /// until the agent has reported anything. Everything that reads a
    /// session's state treats it as [`Self::Reports`].
    OwnReports,
    /// Only the OSC 7501 reports its program writes.
    Reports,
}

impl StatusOrigin {
    /// Whether the hook's record in the launch folder is read for a session.
    pub fn reads_hook(self) -> bool {
        matches!(self, Self::Hook | Self::OwnReports)
    }

    /// Whether the agent says it has started: a session that has said nothing
    /// yet is still starting, or stopped on a prompt of its start-up. A
    /// program whose status may never come cannot be told from one that has
    /// started.
    pub fn tells_its_start(self) -> bool {
        matches!(self, Self::Records | Self::OwnReports)
    }
}

/// How `floti hook` binds to one agent.
pub trait HookBinding: Send + Sync {
    /// The agent's events and answers, with its tool map.
    fn format(&self) -> &'static dyn EventFormat;

    /// What gives `hook` to the agent for one launch: arguments and
    /// variables, writing any file it needs into `folder` and nothing into
    /// the agent's own config. The host has written the launch's rules into
    /// `folder` already, and adds `FLOTI_LAUNCH_DIR` itself.
    fn give(&self, hook: &HookCommand, folder: &LaunchFolder) -> Result<Registration>;

    /// Whether the agent runs the hook through the system's own command
    /// processor in a way that also runs the user's own commands first
    /// ([`crate::platform::command_shell::CommandShell::system_auto_run`]),
    /// whose output would spoil the hook's answer. No by default.
    fn runs_auto_run_first(&self) -> bool {
        false
    }

    /// Where a launch in `cwd` with the launch folder `launch_folder` is given
    /// the skills of the projects in `overlays`, as its agent may name them:
    /// each a folder and the skills' path inside it. The launch's rules let the
    /// agent read them unasked ([`hook::launch_rules`]). The default is each
    /// project's own `.agents/skills`.
    fn skill_folders(
        &self,
        _cwd: &Path,
        _launch_folder: &Path,
        overlays: &[PathBuf],
    ) -> Vec<(PathBuf, PathBuf)> {
        workspace::shared_skill_folders(overlays)
    }
}

/// Reopens a conversation.
pub trait Resumer: Send + Sync {
    /// What to run to reopen `request.conversation_id`. It runs in the folder
    /// history recorded for it, whatever folder the client is looking at.
    fn resume(&self, request: &ResumeRequest, folder: &LaunchFolder) -> Result<Launch>;

    /// The command a person types, before a conversation's id, to reopen it
    /// in the agent's own CLI in its folder: `claude --resume`. History and
    /// the restore offer show it, from the backend's descriptor.
    fn command(&self) -> &'static str;
}

/// Sessions an agent runs in the background, with no terminal of their own,
/// which its records list ([`LiveRecord::background`]) and its own CLI shows
/// and stops. Floti runs these commands and draws nothing of its own.
pub trait BackgroundSessions: Send + Sync {
    /// What to run as a session, in its folder, to show
    /// background session `job`: the agent's own attach.
    fn attach(&self, job: &str) -> AgentCommand;

    /// What to run, with no terminal and no window, to end background
    /// session `job` and keep its conversation: the agent's own stop.
    fn stop(&self, job: &str) -> AgentCommand;
}

/// One of the agent's own commands, as the backend would run it: its
/// program, its arguments and the variables it needs, before the OS's way of
/// starting it ([`launcher::ProgramLauncher::resolve`]).
///
/// [`launcher::ProgramLauncher::resolve`]: crate::platform::launcher::ProgramLauncher::resolve
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

/// Reads what a running session is doing from the agent's own records.
pub trait StatusSource: Send + Sync {
    /// `Known(Some(..))` when a live record says; `Known(None)` when there is
    /// no live record for the session, which shows as a session with no status; Unknown
    /// when a record is there and cannot be interpreted.
    fn status(&self, session: &SessionRef) -> Knowable<Option<SessionActivity>>;

    /// Every live session the agent's records list on this machine, whoever
    /// started it: records whose process is not provably running are
    /// dropped, and so is one that cannot be read. No records at all is
    /// known and empty; Unknown is a backend that cannot list them.
    fn registry(&self) -> Knowable<Vec<LiveRecord>> {
        Knowable::Unknown
    }
}

/// Gives a launch Floti's agent tools without touching the agent's config.
pub trait AgentTools: Send + Sync {
    /// The arguments and variables that register `servers` for one launch,
    /// writing any file it needs into `folder`. No servers, nothing at all.
    fn register(&self, servers: &[AgentToolServer], folder: &LaunchFolder) -> Result<Registration>;

    /// The agent's own permission rule that lets a session call `tool` of
    /// the family `server` without asking.
    fn tool_rule(&self, server: &str, tool: &str) -> String;

    /// The agent's own permission rule that lets a session run the shell
    /// command `command` without asking, whatever arguments follow it.
    /// `command` is one command named in full, such as `floti agent start`.
    fn command_rule(&self, command: &str) -> String;
}

/// Maps Floti's permission choice to the agent's flags.
pub trait Permissions: Send + Sync {
    /// The arguments for `mode`. A mode this agent has no equivalent for
    /// gives none: an ordinary launch keeps what it can pass, and
    /// [`AgentBackend::check_rules`] is what refuses a mode for a child that
    /// must not start without it.
    fn arguments(&self, mode: PermissionMode) -> Vec<OsString>;

    /// Whether this agent can enforce `rule` as an agent file wrote it.
    fn can_enforce(&self, rule: &ToolRule) -> bool;
}

/// An agent's rules about what its children may do, written once. Tool names are
/// spelled as Claude Code spells them (`Read`, `Bash(git status:*)`,
/// `mcp__<server>__<tool>`); each backend's adapter translates them to its
/// agent's nearest equivalent, or refuses the first it cannot enforce, so no
/// child starts with a rule dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolRules {
    pub permission_mode: Option<PermissionMode>,
    /// Tools the agent may use without asking.
    pub allowed_tools: Vec<String>,
    /// Tools the agent may never use.
    pub disallowed_tools: Vec<String>,
}

impl ToolRules {
    /// Every rule, one at a time and in this order: the permission mode, each
    /// allowed tool, then each disallowed tool.
    pub fn rules(&self) -> impl Iterator<Item = ToolRule> + '_ {
        self.permission_mode
            .map(ToolRule::PermissionMode)
            .into_iter()
            .chain(
                self.allowed_tools
                    .iter()
                    .cloned()
                    .map(ToolRule::AllowedTool),
            )
            .chain(
                self.disallowed_tools
                    .iter()
                    .cloned()
                    .map(ToolRule::DisallowedTool),
            )
    }
}

/// One of an agent's rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolRule {
    PermissionMode(PermissionMode),
    AllowedTool(String),
    DisallowedTool(String),
}

impl std::fmt::Display for ToolRule {
    /// The rule as a refusal names it, such as `allowed_tools rule Read`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PermissionMode(mode) => write!(f, "permission mode {}", mode_label(*mode)),
            Self::AllowedTool(tool) => write!(f, "allowed_tools rule {tool}"),
            Self::DisallowedTool(tool) => write!(f, "disallowed_tools rule {tool}"),
        }
    }
}

/// A permission mode as a person says it.
fn mode_label(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Plan => "plan",
        PermissionMode::DontAsk => "don't ask",
        PermissionMode::Manual => "manual",
        PermissionMode::AcceptEdits => "accept edits",
        PermissionMode::Auto => "auto",
        PermissionMode::BypassPermissions => "bypass permissions",
    }
}

/// How an adapter hands its agent one portable part of a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// A folder the agent is pointed at for the launch, which it reads
    /// itself: for skills, the skill folders linked into the launch folder.
    Folder,
    /// Text composed into the launch's instructions: for skills, the skill
    /// index, which names each skill, what it is for and where its
    /// `SKILL.md` is.
    Text,
    /// For skills: the agent walks its folders for them itself, from the root
    /// of its project down to its working folder
    /// ([`workspace::PortableLayer::walked_from`]), and the skills of every
    /// project it does not walk come as the skill index.
    Walked,
}

/// How an adapter takes the portable layer of a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortableDelivery {
    /// The composed instructions: a file or flag the agent appends to its
    /// own (text), or a file in a folder it is pointed at (folder).
    pub instructions: Delivery,
    /// The skills in the workspace's and the project's `.agents/skills`.
    pub skills: Delivery,
}

/// What an agent does with a tool call, as its adapter declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolSupport {
    /// Whether the agent moves a long tool call to the background on its own,
    /// so a call that has not answered is not a call that failed.
    pub backgrounds_long_calls: bool,
    /// Whether the agent keeps a long tool call open to its end, with its turn
    /// waiting on it, for as long as the call says that it is still there. A
    /// wait then holds up its turn, and gives way to a person's key and to a
    /// message sent to it.
    pub keeps_long_calls: bool,
    /// Whether a background shell command the agent started wakes it when it
    /// finishes, with its output as a new turn. A wait run from the shell
    /// holds only for an agent that does, since only then is a held command
    /// not a stuck turn.
    pub background_command_wakes: bool,
    /// Whether the agent supports MCP tasks, which let a long call answer
    /// later.
    pub mcp_tasks: bool,
    /// Whether the agent has MCP tools at all.
    pub mcp_tools: bool,
}

/// Where sessions ran, as Floti keeps it.
#[derive(Debug, Clone, Default)]
pub struct Whereabouts {
    /// The folders of its sessions, its history and the projects it found.
    pub folders: Vec<PathBuf>,
    /// The files the backend's conversations were in at the last pass.
    pub records: Vec<PathBuf>,
    /// Whether a session ran on the backend.
    pub ran: bool,
}

/// Called when a read of an agent's choices found others than it offered.
pub type ChoicesRead = Arc<dyn Fn() + Send + Sync>;

/// Answers a backend's [`Whereabouts`] as they are now.
pub type WhereaboutsRead = dyn Fn() -> Result<Whereabouts> + Send + Sync;

/// The agent's transcripts, and its record of prompts when it keeps one.
pub trait HistorySource: Send + Sync {
    /// Every conversation on disk, most recent first.
    fn conversations(&self) -> Result<Vec<Conversation>>;

    /// Every record on disk for a History pass, most recently written first,
    /// read no more than it takes to name it. The default reads the
    /// conversations.
    fn listed(&self) -> Result<Vec<Listed>> {
        let listed = self
            .conversations()?
            .into_iter()
            .map(|conversation| Listed {
                id: conversation.id,
                file: conversation.file,
                folder: conversation.folder,
            });
        Ok(listed.collect())
    }

    /// What the record `listed` has for a pass: what it gained since `held`
    /// where the record is still that one with more after it, and all of it
    /// otherwise. `None` for one that cannot be read. The default reads the
    /// conversation whole, for a record that is not added to.
    fn read_on(&self, listed: &Listed, held: Option<Reading>) -> Result<Option<ReadOn>> {
        drop(held);
        Ok(self
            .transcript(&listed.id)?
            .map(|transcript| ReadOn::whole(transcript.conversation.folder, transcript.messages)))
    }

    /// Somebody looks at History, or a session ended: the next
    /// [`conversations`](Self::conversations) may start the agent to ask it
    /// for them. The default has no use for it.
    fn look(&self) {}

    /// One conversation's messages, or `None` when it is not on disk.
    fn transcript(&self, conversation_id: &str) -> Result<Option<Transcript>>;

    /// Whether the agent holds a record of the conversation now, wherever
    /// and however it keeps it, which is what reopening it needs: the agent
    /// finds it by its id. The path history saved is where the record was
    /// when it was indexed, and an agent may have moved or compressed it
    /// since. The default reads the conversation; a backend that can tell
    /// without reading it says so itself.
    fn holds(&self, conversation_id: &str) -> Result<bool> {
        Ok(self.transcript(conversation_id)?.is_some())
    }

    /// Whether a conversation can go back and on another way, so that what
    /// was a message of it may no longer be one: the archive then keeps those
    /// it has now, and drops the others. No, the default, for an agent whose
    /// conversations only go on.
    fn branches(&self) -> bool {
        false
    }

    /// The folder its transcripts are kept under, which the history index
    /// names as the record it was fed from when the agent keeps no prompt
    /// record. `None`, the default, names the folder above the one each
    /// transcript is in.
    fn transcripts_dir(&self) -> Option<PathBuf> {
        None
    }

    /// The agent's own record of every prompt submitted, which outlives the
    /// transcripts the agent reaps. `None`, the default, for an agent that
    /// keeps no such record: its prompts are then what its transcripts say
    /// the person submitted.
    fn prompt_record(&self) -> Option<&dyn PromptRecord> {
        None
    }
}

/// An append-only file of the prompts an agent was given, read a tail at a
/// time.
pub trait PromptRecord: Send + Sync {
    /// The file. The history index keeps its cursor under this name.
    fn prompt_file(&self) -> PathBuf;

    /// What the file holds past `offset` bytes, up to its last complete line.
    fn prompts_since(&self, offset: u64) -> PromptTail;
}

/// What a prompt record held past a cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptTail {
    /// The prompts, in submission order.
    pub lines: Vec<crate::history::index::PromptLine>,
    /// Where the next read resumes: always the byte after a line break, so a
    /// line the agent is still writing is read whole next time and the
    /// cursor never splits a character.
    pub bytes: u64,
    /// The file is not the one the cursor belonged to - it shrank or it is
    /// gone - so what was indexed from it is discarded, not appended to.
    pub reset: bool,
    /// Lines that were not usable records. Skipped, not fatal.
    pub skipped: u64,
    /// Set when the file could not be read at all.
    pub error: Option<String>,
}

/// The agent's config files.
pub trait ConfigSource: Send + Sync {
    /// The user's files, and `project`'s when one is given. A credential
    /// file is listed from its directory entry alone, never opened.
    fn config_files(&self, project: Option<&Path>) -> Result<Vec<ConfigFile>>;

    /// Where the agent keeps its config - its config folder and its global
    /// config - when it has them.
    fn agent_config(&self) -> Option<crate::agent_config::AgentConfig> {
        None
    }

    /// What a launch on the agent would be given for `input`, read from its
    /// files; `None` for an agent whose config Floti does not read.
    fn effective_view(
        &self,
        input: &crate::agent_config::EffectiveInput,
    ) -> Option<floti_protocol::channels::workspace::EffectiveView> {
        let _ = input;
        None
    }

    /// Where a file of the agent's config folder, by its path from that
    /// folder (`skills/plan/SKILL.md`), goes in a project the agent reads,
    /// forward-slashed from the project's folder; `None` for one a project
    /// cannot hold.
    fn in_project(&self, rel_path: &str) -> Option<String> {
        let _ = rel_path;
        None
    }

    /// Why a file of the agent's config folder, by its path from that
    /// folder, is never copied out of it, such as a settings file that can
    /// hold secrets; `None` for one that may be.
    fn kept_out(&self, rel_path: &str) -> Option<&'static str> {
        let _ = rel_path;
        None
    }

    /// Why a file of a project the agent reads, by its path from the
    /// project's folder, is never copied into a template, such as a file
    /// that can hold a server's token; `None` for one that may be.
    fn kept_out_of_project(&self, rel_path: &str) -> Option<&'static str> {
        let _ = rel_path;
        None
    }
}

/// Whether the agent is signed in.
pub trait SignInCheck: Send + Sync {
    fn signed_in(&self) -> SignIn;

    /// The line a person runs to sign the agent in, such as `codex login`.
    fn sign_in_command(&self) -> &str;
}

/// Connecting a provider of models in the program's own prompt.
pub trait ProviderSignIn: Send + Sync {
    /// The program's sign-in as the user runs it, to start in a terminal.
    ///
    /// # Errors
    ///
    /// The sentence saying why the program is not run.
    fn command(&self) -> crate::Result<SignInCommand>;

    /// The terminal it ran in has ended: what the program offers is read
    /// again. Blocks for as long as a read in flight and the start of another
    /// take.
    fn ended(&self);
}

/// A program to start in a terminal, and what it is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    /// The folder it starts in.
    pub folder: PathBuf,
}

/// The agent's executable, for setup.
pub trait ExecutableSetup: Send + Sync {
    /// The executable the backend runs when the user has chosen none, found
    /// the way the backend looks for it, or `None` when there is none.
    fn discovered(&self) -> Option<PathBuf>;

    /// What an executable says its version is, in its own words: `chosen`,
    /// a file the user picked, or the discovered one run as the backend runs
    /// it when `None`. `None` when it would not run or did not answer. An
    /// answer is kept while the file it runs is unchanged
    /// ([`kept_version`](crate::agent::kept_version)), so setup asked again
    /// runs nothing until the agent is updated, moved or replaced.
    fn version(&self, chosen: Option<&Path>) -> Option<String>;

    /// The command its own version is asked with, for a sentence saying it
    /// did not answer, such as `claude --version`.
    fn version_command(&self) -> &str;

    /// Launches `chosen` from now on, or the discovered executable again for
    /// `None`. Called at start with the stored choice and on every change.
    fn use_executable(&self, chosen: Option<PathBuf>);

    /// The agent's config folder, or `None` for an agent without one.
    fn config_dir(&self) -> Option<PathBuf> {
        None
    }

    /// The lines that put the executable right, typed in a shell of
    /// `shell`'s kind, for `floti setup` and `floti doctor` to name.
    fn fixes(&self, shell: ShellFamily) -> ExecutableFixes;
}

/// What setup names to put an agent's executable right, each a line the user
/// runs themselves: Floti installs no agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableFixes {
    /// The program as a person types it, such as `claude`.
    pub program: String,
    /// The folders it is looked for in before `PATH`.
    pub looked_in: Vec<PathBuf>,
    /// The line that installs it: the fix for one that is missing, or that
    /// does not answer its version command.
    pub install: String,
    /// The line that moves a version older than the tested range forward.
    pub update: String,
    /// The line that puts the first tested version in place of a newer one.
    pub downgrade: String,
    /// What a version newer than the tested range goes on to do, said after
    /// "it still launches", or `None` when there is nothing more to say.
    pub newer: Option<String>,
}

/// A new session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchRequest {
    /// The folder the session runs in.
    pub folder: PathBuf,
    /// The session's name, before it is made safe for the agent.
    pub name: String,
    /// The opening prompt, when there is one.
    pub prompt: Option<String>,
    /// What every launch of this composition gets, new or resumed.
    pub composition: Composition,
}

/// A conversation to reopen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumeRequest {
    /// The agent's own id for the conversation.
    pub conversation_id: String,
    /// The folder history recorded for it.
    pub folder: PathBuf,
    /// The next turn it is reopened with, when there is one: an agent's task
    /// on a resume. A conversation reopened by a person has none.
    pub prompt: Option<String>,
    /// The composition it is reopened with: a conversation reopened without
    /// its overlays is a session missing the skills it was having.
    pub composition: Composition,
}

/// What a launch is given, whether it starts a conversation or reopens one.
/// An empty choice passes nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Composition {
    /// Workspace projects composed in as overlays.
    pub overlays: Vec<PathBuf>,
    /// Further folders the session may work in.
    pub extra_folders: Vec<PathBuf>,
    pub model: Option<String>,
    pub effort: Option<EffortLevel>,
    /// Pi's own options, a profile's and a role's joined. Every backend is
    /// handed them, and one that is not Pi passes nothing and says nothing.
    pub pi: PiOptions,
    pub permission_mode: Option<PermissionMode>,
    /// A named agent definition to run as.
    pub agent: Option<String>,
    /// Floti's agent tool families switched on, for this session alone.
    pub agent_tools: Vec<AgentToolServer>,
    /// Where this session's program reaches the local models, and with what
    /// token, on a backend that runs on them ([`AgentBackend::local_models`]).
    /// Below the address are `/v1/models`, `/v1/chat/completions` and
    /// `/v1/responses`, which take the token as a bearer and name a model by
    /// its id alone. It holds for as long as the session does, a restart of the
    /// host included. The token goes where the agent tools' does, never on a
    /// command line.
    pub local_models: Option<crate::agent_tools::DirectAccess>,
    /// The local model it runs on, or `None` for one of the agent's own,
    /// whatever `model` is spelled like. One that is gone is here too
    /// ([`local::LocalModelGiven::gone`]).
    pub local_model: Option<local::LocalModelGiven>,
    /// Every local model there is, for a launch on one of an agent whose list
    /// is given with it, and for every launch of one whose backend says so
    /// ([`AgentBackend::local_models_listed_at_launch`]).
    pub local_model_list: Vec<local::LocalModelGiven>,
    /// An agent's allowed tools, as [`ToolRules`] spells them. A backend whose
    /// agent cannot enforce one fails the launch rather than dropping it.
    pub allowed_tools: Vec<String>,
    /// An agent's disallowed tools, as [`ToolRules`] spells them, refused the
    /// same way.
    pub disallowed_tools: Vec<String>,
    /// An agent's body, composed into the session's own instructions by an
    /// adapter that takes instructions, and never typed or sent to the
    /// session. An adapter that takes none fails the launch rather than
    /// dropping it.
    pub instructions: Option<AgentInstructions>,
    /// What a child is told about the session that started it, composed into
    /// the session's instructions beside the agent's body. Floti's own words,
    /// so an adapter that takes none drops it and the launch still runs.
    pub child: Option<guidance::ChildInstructions>,
    /// Whether the session is given Floti's agents family, and so the guide to
    /// it, composed into its instructions the same way.
    pub agent_guide: bool,
    /// Whether the session is given the floti-sessions family, and so is asked
    /// to title itself (`session_title`) and told the rules for the sessions
    /// beside it, composed into its instructions the same way.
    pub title_guide: bool,
    /// Whether the session is given the floti-desktop family, and so the rules
    /// for Floti itself, composed into its instructions the same way.
    pub desktop_guide: bool,
    /// Whether the session is given the artifacts family, and so the skill
    /// Floti ships for it ([`shipped_skills`]).
    pub artifacts_skill: bool,
    /// The name the session runs Remote Control under, for an agent that has
    /// it ([`AgentBackend::remote_control`]); an adapter without it drops it.
    pub remote_control: Option<String>,
    /// Nobody is at the session's terminal: an agent started it. Its adapter
    /// launches it with nothing a person has to answer before its first turn,
    /// without writing the agent's own config (for Claude Code,
    /// `--strict-mcp-config`, so the session loads only the servers its launch
    /// gives it and no project server asks to be approved).
    pub unattended: bool,
}

/// An agent's body, and the name of the agent it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInstructions {
    /// The agent's name, which heads its section.
    pub agent: String,
    /// The body.
    pub body: String,
}

impl Composition {
    /// The rules this composition carries: its permission mode and tool lists.
    pub fn tool_rules(&self) -> ToolRules {
        ToolRules {
            permission_mode: self.permission_mode,
            allowed_tools: self.allowed_tools.clone(),
            disallowed_tools: self.disallowed_tools.clone(),
        }
    }

    /// The tool lists alone, which a launch must enforce or fail on. The
    /// permission mode is passed where the agent has a flag for it and is
    /// refused by [`AgentBackend::check_rules`] for a child, so an ordinary
    /// launch of an agent without one is not stopped by a profile's mode.
    pub fn tool_lists(&self) -> ToolRules {
        ToolRules {
            permission_mode: None,
            ..self.tool_rules()
        }
    }
}

/// One family of Floti's agent tools: a loopback address and the session's
/// bearer token for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentToolServer {
    /// Its name as the agent lists it, such as `floti-browser`.
    pub name: String,
    /// What it is for, in one line ([`summary_of`] its instructions), for an
    /// agent that does not show the model those.
    pub description: String,
    pub url: String,
    pub token: String,
    /// Its tools the session calls without asking, by the name the family
    /// lists them under: the ones it lists as read-only. Fixed at launch, as
    /// an allow rule is; a deny rule of the user's still wins.
    pub allowed_tools: Vec<String>,
    /// Shell commands the session runs without asking beside those tools,
    /// each one command named in full, such as `floti agent start`. Never a
    /// shorter prefix that would allow its siblings with it.
    pub allowed_commands: Vec<String>,
}

/// The most characters of a server's instructions [`summary_of`] keeps: about
/// what Codex shows of them.
const SUMMARY_CHARS: usize = 250;

/// What a server is for, in one line: the first line of its `instructions`,
/// and of a longer one the whole sentences that fit [`SUMMARY_CHARS`].
pub fn summary_of(instructions: &str) -> String {
    let line = instructions.trim_start().lines().next().unwrap_or_default();
    let line = line.trim_end();
    let Some((end, _)) = line.char_indices().nth(SUMMARY_CHARS) else {
        return line.to_owned();
    };
    let kept = &line[..end];
    if let Some(stop) = kept.rfind(". ") {
        return kept[..=stop].to_owned();
    }
    let words = kept.rfind(' ').map_or(kept, |space| &kept[..space]);
    format!("{words}…")
}

impl AgentToolServer {
    /// Everything this family allows up front, as `agent` names it: each
    /// allowed tool, then each allowed command.
    pub fn allow_rules(&self, agent: &dyn AgentTools) -> Vec<String> {
        self.allowed_tools
            .iter()
            .map(|tool| agent.tool_rule(&self.name, tool))
            .chain(
                self.allowed_commands
                    .iter()
                    .map(|command| agent.command_rule(command)),
            )
            .collect()
    }
}

/// What registering agent tools adds to a launch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Registration {
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

/// How far a session is on its way to its first message
/// ([`AgentBackend::readiness`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    /// Not yet, with the sentence that says what is missing should it stay so.
    Waiting(String),
    /// It will not be, with the sentence that says why.
    Failed(String),
}

/// A composed launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub spec: LaunchSpec,
    /// The overlays it was given, by the name the agent shows them under.
    pub overlays: Vec<String>,
    /// Whether composed project instructions were passed.
    pub composed_instructions: bool,
    /// Problems that did not stop it.
    pub warnings: Vec<String>,
    /// Parts of the workspace the backend has no equivalent for, which the
    /// overlays held and the session did not get.
    pub not_taken: Vec<WorkspacePart>,
    /// The first message, where the agent is not given it on its command
    /// line: the host types it, as it types a queued one, once the session is
    /// ready for it.
    pub first_message: Option<String>,
}

impl Launch {
    /// A launch of `spec` with nothing composed.
    pub fn plain(spec: LaunchSpec) -> Self {
        Self {
            spec,
            overlays: Vec::new(),
            composed_instructions: false,
            warnings: Vec::new(),
            not_taken: Vec::new(),
            first_message: None,
        }
    }

    /// Refuses `self`, the launch as it will start (every argument on it,
    /// the hook's too), when its command line is past what the OS starts
    /// under `rules`, with `backend`'s sentence; `inherited` is the
    /// environment a session inherits, which macOS and Linux count with the
    /// arguments. Nothing of it is dropped to make it fit.
    pub fn check_command_line(
        &self,
        backend: &dyn AgentBackend,
        rules: &CommandLineRules,
        inherited: impl IntoIterator<Item = (OsString, OsString)>,
    ) -> Result<()> {
        let env = crate::session::env::session_env(inherited, self.spec.env.iter().cloned());
        match rules.overrun(
            &self.spec.program,
            &self.spec.args,
            env.iter()
                .map(|(name, value)| (name.as_os_str(), value.as_os_str())),
        ) {
            Some(overrun) => Err(Error::Refused(
                backend.command_line_too_long(self, &overrun),
            )),
            None => Ok(()),
        }
    }
}

/// A program for the session module to run in a pty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    /// The program, by path or by a name resolved on `PATH`.
    pub program: OsString,
    /// Its arguments, each passed as one argument with no shell between.
    pub args: Vec<OsString>,
    /// The folder it starts in.
    pub cwd: PathBuf,
    /// Variables the backend adds for this launch, on top of the environment
    /// every session gets.
    pub env: Vec<(OsString, OsString)>,
    /// The agent's own id for the conversation this runs: chosen at launch
    /// where the backend lets the host pick it (Claude Code's
    /// `--session-id`), the resumed one for a resume, and `None` where the
    /// backend cannot say. A session without one cannot be restored.
    pub conversation_id: Option<String>,
    /// The launch's own folder, removed when the session ends.
    pub launch_folder: Option<PathBuf>,
}

/// A running session, as a status source finds it in the agent's records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRef {
    /// The pid of the program the pty runs.
    pub pid: u32,
    /// The conversation it was launched or resumed with, when known.
    pub conversation_id: Option<String>,
}

/// One live session in an agent's own records. Every field but the pid
/// degrades to `None` on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRecord {
    /// The record's own name, which is its identity among its backend's
    /// records.
    pub file: String,
    /// What the session is, among its backend's live sessions, in the
    /// backend's own terms: Claude Code's pid, Codex's thread id. The
    /// desktop and the session tools tell sessions apart by it.
    pub key: String,
    /// The pid of the process holding the record: the session's own, or one
    /// its agent shares between sessions ([`Self::shared_process`]).
    pub pid: u32,
    /// Whether [`Self::pid`] is a process the agent shares between its
    /// sessions (Codex's app-server daemon), so it is no session's own: it
    /// is never joined to a hosted session for its status or pid, and has no
    /// tree of the session's own.
    pub shared_process: bool,
    /// Whether the agent records the session's folder only from its first
    /// message on, and has not yet.
    pub details_pending: bool,
    /// When that process started, in the agent's words, which keeps a pid
    /// the machine reused from passing for it.
    pub proc_start: Option<String>,
    pub conversation_id: Option<String>,
    pub cwd: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub entrypoint: Option<String>,
    pub started_at_ms: Option<u64>,
    /// What it says it is doing, or `None` for no status or one this reader
    /// does not know.
    pub activity: Option<SessionActivity>,
    pub waiting_for: Option<String>,
    /// When the status was last published.
    pub status_since_ms: Option<u64>,
    /// The job, for a session the agent runs in the background; `None` for
    /// any other.
    pub background: Option<BackgroundSession>,
}

/// What the host knows about one of its sessions, as a key into an agent's
/// records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordJoin {
    /// The conversation it was launched or resumed with.
    pub conversation_id: Option<String>,
    /// The pid of the program the pty runs, which is not always the agent's
    /// own: through a batch-file shim it is the shell's.
    pub pty_pid: Option<u32>,
    /// The process its records came from last time, authoritative once set
    /// but over a record of the pty's own program.
    pub pinned: Option<RecordPin>,
    /// When the host started it, epoch ms. Before the pin is learned, a
    /// record that started before the session did cannot be its process:
    /// that keeps a resumed conversation off the record a crashed run left,
    /// which carries the same conversation id and whose pid can be alive
    /// again as another program.
    pub started_at_ms: Option<u64>,
}

/// How far a record's start may sit before its session's and still be the
/// session's own. Both are this machine's wall clock and the agent stamps its
/// record after it was spawned, so this only absorbs a small step of that
/// clock and a row written just after the spawn; a record a crashed run left
/// is older.
pub const LAUNCH_CLOCK_SLACK_MS: u64 = 2_000;

/// The process a session's records have been coming from: learned once from
/// the conversation id and then followed, because a cleared conversation
/// gets a new id in the same process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPin {
    pub pid: u32,
    pub proc_start: Option<String>,
}

/// The record belonging to one of the host's sessions, or `None`. First match
/// wins: the pinned process, then the conversation id, then the pty's pid.
/// Neither of the last two takes a record that started before the session.
///
/// A pin to another process gives way to a record of the program the pty
/// itself runs. That record is the session's own, and the pin was learned
/// before it was written, from what a crashed run left of the same
/// conversation moments before the session started.
pub fn join_record<'a>(records: &'a [LiveRecord], join: &RecordJoin) -> Option<&'a LiveRecord> {
    // A process the agent shares between sessions is no session's own: its
    // record is never a hosted session's, whatever it names.
    let own = |record: &&LiveRecord| !record.shared_process;
    let since_launch = |record: &&LiveRecord| match (join.started_at_ms, record.started_at_ms) {
        (Some(launched), Some(started)) => {
            started >= launched.saturating_sub(LAUNCH_CLOCK_SLACK_MS)
        }
        _ => true,
    };
    let of_the_pty = || {
        join.pty_pid.and_then(|pid| {
            records
                .iter()
                .filter(own)
                .filter(since_launch)
                .find(|record| record.pid == pid)
        })
    };
    if let Some(pin) = &join.pinned {
        if join.pty_pid != Some(pin.pid)
            && let Some(found) = of_the_pty()
        {
            return Some(found);
        }
        // A missing start time on either side is the absence of the guard,
        // not a mismatch.
        return records.iter().filter(own).find(|record| {
            record.pid == pin.pid
                && match (&pin.proc_start, &record.proc_start) {
                    (Some(pinned), Some(found)) => pinned == found,
                    _ => true,
                }
        });
    }
    if let Some(id) = &join.conversation_id
        && let Some(found) = records
            .iter()
            .filter(own)
            .filter(since_launch)
            .find(|record| record.conversation_id.as_ref() == Some(id))
    {
        return Some(found);
    }
    of_the_pty()
}

/// One conversation in an agent's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    /// The folder it ran in, as its transcript recorded it.
    pub folder: Option<String>,
    /// What to call it, from its prompts. Never empty.
    pub title: String,
    /// True when `title` is Floti's stand-in for a record with no usable
    /// prompt.
    pub title_fallback: bool,
    /// Epoch ms of its first and last message, when it has any.
    pub first_at_ms: Option<u64>,
    pub last_at_ms: Option<u64>,
    /// The transcript it was read from.
    pub file: PathBuf,
}

/// One conversation's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    pub conversation: Conversation,
    pub messages: Vec<floti_protocol::channels::sessions::ArchiveMessage>,
}

/// A sign-in answer: whether, and which signal decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    pub signed_in: Knowable<bool>,
    /// The signal, or for "no" one sentence naming the agent's own command.
    pub signal: String,
}

/// A version of an agent's program that Floti does not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooOld {
    pub version: Version,
    /// The oldest version it runs.
    pub needs: Version,
    /// The line that moves it forward, typed in the host's own kind of shell.
    pub update: String,
}

impl TooOld {
    /// Why the agent `name` cannot run, and what to do about it.
    pub fn sentence(&self, name: &str) -> String {
        format!(
            "{name} {} is too old for Floti, which needs {} or later. To upgrade, run: {}",
            self.version, self.needs, self.update
        )
    }
}

/// The versions a backend was built against: from `min`, up to but not
/// including `below`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestedVersions {
    pub min: Version,
    pub below: Version,
}

impl TestedVersions {
    /// Whether `version` is inside the range. An unreadable version is Unknown, and still launches.
    pub fn check(&self, version_output: &str) -> VersionCheck {
        let Some(version) = Version::find_in(version_output) else {
            return VersionCheck::Unknown;
        };
        if version >= self.min && version < self.below {
            VersionCheck::Tested(version)
        } else {
            VersionCheck::Untested { version }
        }
    }
}

/// What a version check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionCheck {
    Tested(Version),
    Untested { version: Version },
    Unknown,
}

impl VersionCheck {
    /// The version the executable reported, tested or not; `None` when it
    /// did not report one that could be read.
    pub fn version(&self) -> Option<Version> {
        match self {
            Self::Tested(version) | Self::Untested { version, .. } => Some(*version),
            Self::Unknown => None,
        }
    }
}

/// A `major.minor.patch` version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// The first `x.y.z` in `text`, such as `2.1.277` in
    /// `2.1.277 (Claude Code)`.
    pub fn find_in(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let mut start = 0;
        while start < bytes.len() {
            if bytes[start].is_ascii_digit() && (start == 0 || !bytes[start - 1].is_ascii_digit()) {
                let rest = &text[start..];
                let mut parts = rest.splitn(3, '.');
                let number = |part: Option<&str>| -> Option<(u32, usize)> {
                    let part = part?;
                    let digits = part.bytes().take_while(u8::is_ascii_digit).count();
                    (digits > 0)
                        .then(|| part[..digits].parse().ok().map(|n| (n, digits)))
                        .flatten()
                };
                if let (Some((major, a)), Some((minor, b)), Some((patch, _))) = (
                    number(parts.next()),
                    number(parts.next()),
                    number(parts.next()),
                ) && rest.as_bytes().get(a) == Some(&b'.')
                    && rest.as_bytes().get(a + 1 + b) == Some(&b'.')
                {
                    return Some(Self(major, minor, patch));
                }
            }
            start += 1;
        }
        None
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Asks a backend for each part, answering Unknown for a part it does not
/// have: never an empty list or a zero.
pub trait BackendAnswers {
    fn read_status(&self, session: &SessionRef) -> Knowable<Option<SessionActivity>>;
    fn read_conversations(&self) -> Knowable<Vec<Conversation>>;
    fn read_config_files(&self, project: Option<&Path>) -> Knowable<Vec<ConfigFile>>;
    fn read_sign_in(&self) -> Knowable<SignIn>;
}

impl<B: AgentBackend + ?Sized> BackendAnswers for B {
    fn read_status(&self, session: &SessionRef) -> Knowable<Option<SessionActivity>> {
        self.status()
            .map_or(Knowable::Unknown, |source| source.status(session))
    }

    fn read_conversations(&self) -> Knowable<Vec<Conversation>> {
        self.history()
            .and_then(|source| source.conversations().ok())
            .map_or(Knowable::Unknown, Knowable::Known)
    }

    fn read_config_files(&self, project: Option<&Path>) -> Knowable<Vec<ConfigFile>> {
        self.config()
            .and_then(|source| source.config_files(project).ok())
            .map_or(Knowable::Unknown, Knowable::Known)
    }

    fn read_sign_in(&self) -> Knowable<SignIn> {
        self.sign_in().map_or(Knowable::Unknown, |check| {
            Knowable::Known(check.signed_in())
        })
    }
}

/// The parts of a workspace the `overlays` hold that a backend taking a workspace
/// as `support` says has no equivalent for, each named once, for the launch
/// answer: on a backend that takes the portable layer, the other agents' own
/// parts.
pub fn parts_not_taken(support: &WorkspaceSupport, overlays: &[PathBuf]) -> Vec<WorkspacePart> {
    let projects: Vec<workspace::WorkspaceProject> = overlays
        .iter()
        .map(|overlay| workspace::WorkspaceProject::read(overlay))
        .collect();
    workspace::parts_not_taken_in(support, &projects)
}

/// A fresh random id in the UUID v4 form an agent's `--session-id` takes.
pub fn new_conversation_id() -> String {
    let mut bytes = [0u8; 16];
    fill_random(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = hex(&bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Random bytes from the OS. A failure here means the OS cannot give
/// randomness at all, which nothing in the host can work around.
pub(crate) fn fill_random(bytes: &mut [u8]) {
    getrandom::fill(bytes).expect("the OS gives random bytes");
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests;
