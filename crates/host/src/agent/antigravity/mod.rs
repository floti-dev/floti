//! Antigravity (`agy`), the third agent backend: launch, rules and modes,
//! agent tools, the workspace and status, from the proof recorded against
//! agy 1.6.0.
//!
//! Everything Floti gives an Antigravity session goes into its launch
//! folder, which agy is pointed at with `--add-dir`, and one per-launch
//! `--settings` file there ([`launch`]). Floti writes nothing under
//! `~/.gemini` or into the repository:
//!
//! - `floti hook antigravity` ([`hook`]) runs at `SessionStart`, `PreToolUse`,
//!   `PreInvocation` and `Stop`, from `.agents/hooks.json`. agy runs hooks in
//!   the system's own command processor (`cmd.exe` on Windows), so the
//!   command line is spelled for it ([`CommandShell::system_line`]). agy's
//!   modes are not Floti's: Plan, Accept edits and Auto map to its `--mode`,
//!   the rest to its Default, and the hook answers every action by Floti's
//!   mode table, but in Auto, where agy's own judge decides what no rule
//!   names.
//! - Every deny rule of the launch is also in the settings file, which agy
//!   enforces ahead of any hook answer, so a hook that fails never loosens
//!   one. The rules the user has saved in agy's own settings are there too,
//!   since the file's lists replace theirs.
//! - Floti's tool families are MCP servers in `.agents/mcp_config.json`, the
//!   session's token written in their header, owner-only.
//! - agy walks from its working folder up to the repository's root for
//!   `AGENTS.md`, `GEMINI.md` and `.agents/`; what that walk does not reach
//!   goes into the launch folder as always-on rules and linked skills.
//! - Its status is the OSC 7501 reports it writes once
//!   `AGY_CLI_OSC7501=on` tells it the terminal takes them
//!   ([`StatusOrigin::OwnReports`]); the hook's record names its
//!   conversation, which `SessionStart` reports at the first prompt, and its
//!   process. A turn that ends with a plan to review reports a permission
//!   prompt named `Approve plan` right after its `Stop` hook, with the
//!   composer open: that is read as the turn's end.
//! - `--no-server` keeps a Shared Server from starting and outliving the
//!   session.
//! - A conversation reopens with `agy --conversation <id>` in the folder it
//!   ran in, with this launch's options, and History reads agy's
//!   transcripts ([`history`]).
//! - Its models and their effort levels are its own catalog, `agy models`
//!   ([`models`]), read off the host's start on a thread of its own and kept
//!   for the executable and the version it reports
//!   ([`crate::agent::catalogs`]), so an `agy update` reads it afresh. A
//!   launch names a base model with `--model` and its level with
//!   `--effort`; an effort the model lacks is refused before it starts,
//!   naming both.
//! - Whether it is signed in is what `agy login --status` says, and it is
//!   ready only once its own onboarding is finished ([`sign_in`]). Every
//!   question put to agy is bounded, and its process tree ended past the
//!   bound ([`ask`]).
//!
//! agy's state root is `<USERPROFILE or HOME>/.gemini/antigravity-cli`, which
//! Floti only reads. Tests run the fake agy with the root moved by
//! [`STATE_DIR_ENV`], a variable the real agy never reads; Floti never sets
//! `USERPROFILE` for a launch.

mod commands;
pub mod config;
pub mod history;
pub mod hook;
pub mod launch;
mod live;
pub mod models;
pub mod registry;
pub mod sign_in;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::EffortLevel;
use floti_protocol::channels::workspace::ExecutableSource;
use floti_protocol::{BackendId, Knowable, WorkspacePart, WorkspaceSupport};

use super::availability;
use super::catalogs::{self, Catalogs};
use super::rules::{Effect, LaunchRules, RULES_FILE, Rule};
use super::shipped_skills;
use super::workspace::{PortableLayer, launch_instructions};
use super::{
    AgentBackend, AgentInput, AgentToolServer, AgentTools, Composition, Delivery, EventFormat,
    ExecutableFixes, ExecutableSetup, HistorySource, HookBinding, HookCommand, HookStatus, Launch,
    LaunchFolder, LaunchRequest, LaunchSpec, Permissions, PictureInput, PortableDelivery,
    Registration, ResumeRequest, Resumer, SignIn, SignInCheck, StatusOrigin, TestedVersions,
    ToolRule, Transcript, Version, VersionCheck,
};
use super::{ConfigSource, LiveRecord};
use crate::agent::ask;
use crate::agent::commands::AgentCommands;
use crate::agent::launch_folder::HookState;
use crate::agent::live::{LineAt, LiveConversations, RecordReader};
use crate::agent_cli::TOKEN_VAR;
use crate::history::reading::{Listed, ReadOn, Reading};
use crate::platform::command_shell::{CommandShell, Native as NativeShell, ShellFamily};
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, FileIdentity, ProgramLauncher};
use crate::platform::private_files::{Native as PrivateNative, PrivateFiles};
use crate::session::{BlockedKind, ReportState, ReportedStatus};
use crate::{Error, Result};
use floti_protocol::channels::workspace::{ConfigFile, EffectiveView};

/// The backend's id.
pub const ID: &str = "antigravity";

/// The versions this backend was tested against: 1.6.0, the version the
/// re-proof was recorded on, up to 1.7.0.
pub const TESTED_VERSIONS: TestedVersions = TestedVersions {
    min: Version(1, 6, 0),
    below: Version(1, 7, 0),
};

/// The message of the report agy writes when a turn has ended with a plan or
/// another artifact to review: fixed text, as every launch asks for brief
/// messages (`AGY_CLI_OSC7501_MESSAGES`).
const PLAN_TO_REVIEW: &str = "Approve plan";

/// The events `floti hook` is run at: the first prompt, which names the
/// conversation; a turn's start; each tool; and a turn's end.
pub const HOOK_EVENTS: [&str; 4] = ["SessionStart", "PreToolUse", "PreInvocation", "Stop"];

/// The variable that moves agy's state root for the fake agy in tests and
/// `--drive`. The real agy never reads it, and a real launch never sets it.
pub const STATE_DIR_ENV: &str = "FLOTI_ANTIGRAVITY_STATE_DIR";

/// The variables every launch sets: agy writes its OSC 7501 reports only
/// for a terminal that answers its query, which the host does not, unless
/// told the terminal takes them; and with `brief` no conversation text
/// rides in one.
pub const REPORT_ENV: [(&str, &str); 2] = [
    ("AGY_CLI_OSC7501", "on"),
    ("AGY_CLI_OSC7501_MESSAGES", "brief"),
];

/// How long to wait between the end of a paste and the submit key: a chosen
/// default, as the other backends' is.
pub const INPUT_PAUSE: Duration = Duration::from_millis(250);

/// How long its reports may take to show the turn a submit key began: a
/// chosen default.
pub const TURN_SHOWS_WITHIN: Duration = Duration::from_secs(2);

/// Where agy is and where it keeps its state.
#[derive(Debug, Clone)]
pub struct AntigravitySettings {
    /// `agy`, by path or by name on `PATH`.
    pub program: OsString,
    /// Arguments before every launch's own, for a program that runs agy's
    /// script (the fake, under Node).
    pub leading_args: Vec<OsString>,
    /// The user's home folder, which a launch's rules name.
    pub home: PathBuf,
    /// Its state root: `<home>/.gemini/antigravity-cli`.
    pub state_dir: PathBuf,
    /// Pass [`STATE_DIR_ENV`] to every run, for the fake.
    pub pass_state_dir: bool,
    /// Folders a bare `program` is looked for in after `PATH`.
    pub search_after: Vec<PathBuf>,
    /// The `PATH` the user's environment gives; `None` looks on none.
    pub path: Option<OsString>,
    /// How long one question put to agy may take: [`ask::ASK_WITHIN`].
    pub ask_within: Duration,
}

impl AntigravitySettings {
    /// `agy` on `PATH`, else where its installer puts it
    /// (`%LOCALAPPDATA%\agy\bin`) or the user's program folders, with the
    /// state root the user's home gives it, or [`STATE_DIR_ENV`] where a test
    /// or a `--drive` window names one. `None` without a home folder.
    pub fn from_env(env: &UserEnv) -> Option<Self> {
        let home = env.home.as_ref()?;
        let mut search_after: Vec<PathBuf> = env
            .absolute_var("LOCALAPPDATA")
            .map(|local| local.join("agy").join("bin"))
            .into_iter()
            .collect();
        search_after.extend(launcher::Native.user_bin_folders(home));
        let (state_dir, pass_state_dir) = match env.absolute_var(STATE_DIR_ENV) {
            Some(dir) => (dir, true),
            None => (home.join(".gemini").join("antigravity-cli"), false),
        };
        Some(Self {
            program: "agy".into(),
            leading_args: Vec::new(),
            home: home.clone(),
            state_dir,
            pass_state_dir,
            search_after,
            path: env.var_any_case("PATH").cloned(),
            ask_within: ask::ASK_WITHIN,
        })
    }
}

/// The Antigravity backend.
pub struct AntigravityBackend {
    id: BackendId,
    settings: AntigravitySettings,
    /// The executable the user chose in setup, run in place of the one
    /// `settings` name, with no leading arguments.
    chosen: RwLock<Option<PathBuf>>,
    /// The catalog and version of the executable launched last, kept while
    /// the file it runs is unchanged, as agy updates itself in place.
    catalogs: Arc<Catalogs<models::Catalog>>,
    /// Its presence locks, read on their own cadence ([`registry`]).
    registry: crate::agent::lock_registry::Cached,
}

impl AntigravityBackend {
    pub fn new(settings: AntigravitySettings) -> Self {
        let registry = registry::cached(
            settings.state_dir.clone(),
            Arc::new(crate::platform::file_holders::Native),
        );
        Self {
            id: BackendId::new(ID),
            catalogs: Catalogs::new(settings.ask_within, catalogs::RETRY_AFTER),
            settings,
            chosen: RwLock::new(None),
            registry,
        }
    }

    pub fn settings(&self) -> &AntigravitySettings {
        &self.settings
    }

    /// The executable the user chose in setup, there or not.
    fn chosen(&self) -> Option<PathBuf> {
        self.chosen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The executable a launch runs and the arguments before its own: the
    /// one the user chose, alone, while it is there; else the one setup
    /// finds with the settings' leading arguments; else a chosen one that has
    /// gone, for the OS to refuse rather than run another in its place; else
    /// the bare name.
    fn command(&self) -> (OsString, Vec<OsString>) {
        let chosen = self.chosen();
        let chosen_text = chosen.as_deref().map(Path::to_string_lossy);
        match availability::executable_of(self, chosen_text.as_deref()).0 {
            Some((path, ExecutableSource::Setting)) => (path.into_os_string(), Vec::new()),
            Some((path, _)) => (path.into_os_string(), self.settings.leading_args.clone()),
            None => match chosen {
                Some(gone) => (gone.into_os_string(), Vec::new()),
                None => (
                    self.settings.program.clone(),
                    self.settings.leading_args.clone(),
                ),
            },
        }
    }

    /// The executable a launch runs and the arguments before its own, as
    /// availability names it ([`availability::executable_of`]): `None` when
    /// a chosen one has gone or there is none, and nothing is run to ask it
    /// anything.
    fn found(&self) -> Option<(OsString, Vec<OsString>)> {
        let chosen = self.chosen();
        let chosen = chosen.as_deref().map(Path::to_string_lossy);
        match availability::executable_of(self, chosen.as_deref()).0? {
            (path, ExecutableSource::Setting) => Some((path.into_os_string(), Vec::new())),
            (path, _) => Some((path.into_os_string(), self.settings.leading_args.clone())),
        }
    }

    /// Its catalog, as `agy models` printed it, waiting for it to be read;
    /// `None` with none to ask, or one that printed no catalog (agy offline)
    /// or did not answer.
    pub fn catalog(&self) -> Option<models::Catalog> {
        let (program, leading) = self.found()?;
        let identity = FileIdentity::of(file_run(&program, &leading));
        self.catalogs
            .read_with(&program, &leading, identity, self.run_env())
    }

    /// Its catalog as far as it has been read, without waiting; a read is
    /// started where none has been.
    fn catalog_known(&self) -> Option<models::Catalog> {
        let (program, leading) = self.found()?;
        let identity = FileIdentity::of(file_run(&program, &leading));
        self.catalogs
            .read_ahead_with(&program, &leading, identity, self.run_env());
        self.catalogs.known(&program)
    }

    /// Why a launch of `model` cannot be given `effort`, or `None` when it
    /// can: the model's own levels, or with no model named those of every
    /// model agy lists.
    fn effort_refused(&self, model: Option<&str>, effort: &EffortLevel) -> Option<String> {
        let model = model.map(str::trim).filter(|model| !model.is_empty());
        let takes = match model {
            Some(model) => self.efforts_of(model),
            None => self.efforts_for_start(),
        };
        models::refusal(model, effort, &takes)
    }

    /// What every run of agy gets beside a launch's own: the state root for
    /// the fake.
    fn run_env(&self) -> Vec<(OsString, OsString)> {
        if self.settings.pass_state_dir {
            vec![(
                STATE_DIR_ENV.into(),
                self.settings.state_dir.clone().into_os_string(),
            )]
        } else {
            Vec::new()
        }
    }

    /// The installed version against [`TESTED_VERSIONS`]: what the
    /// executable a launch runs reported, kept while the file it runs is
    /// unchanged and asked again once it changes, beside its catalog
    /// ([`Catalogs::version_with`]). Unknown with none to ask, or one that
    /// did not answer, which is asked again next time.
    pub fn version_check(&self) -> VersionCheck {
        let Some((program, leading)) = self.found() else {
            return VersionCheck::Unknown;
        };
        let identity = FileIdentity::of(file_run(&program, &leading));
        self.catalogs
            .version_with(&program, &leading, identity, &self.run_env())
            .map_or(VersionCheck::Unknown, |said| TESTED_VERSIONS.check(&said))
    }

    /// The launch's rules, as the hook reads them from the launch folder;
    /// with none there (a launch given no hook), those its composition
    /// makes.
    fn rules_of(
        &self,
        cwd: &Path,
        folder: &LaunchFolder,
        composition: &Composition,
    ) -> Result<LaunchRules> {
        if let Some(rules) = std::fs::read_to_string(folder.path().join(RULES_FILE))
            .ok()
            .and_then(|text| LaunchRules::from_json(&text).ok())
        {
            return Ok(rules);
        }
        super::hook::launch_rules(
            cwd,
            folder.path(),
            composition,
            &self.skill_folders(cwd, folder.path(), &composition.overlays),
            &self.settings.home,
        )
    }

    /// Lets the hook of a launch that has one allow the reading of `links`,
    /// the links in `folder` to the skills it is given.
    fn allow_skills(
        folder: &LaunchFolder,
        mut rules: LaunchRules,
        links: &[PathBuf],
    ) -> Result<()> {
        if links.is_empty() || !folder.path().join(RULES_FILE).is_file() {
            return Ok(());
        }
        for text in links
            .iter()
            .flat_map(|link| shipped_skills::read_rules(folder.path(), link))
        {
            let rule = Rule::parse(&text).map_err(|err| {
                Error::Refused(format!(
                    "The skills rule {text} is not one Floti's rules read: {err}."
                ))
            })?;
            rules.rules.add(Effect::Allow, rule);
        }
        folder.write_rules(&rules).map(drop)
    }

    /// Composes one launch in `cwd`: a new conversation, or `resume`, the
    /// one agy knows by that id.
    fn compose(
        &self,
        cwd: &Path,
        prompt: Option<&str>,
        resume: Option<&str>,
        composition: &Composition,
        folder: &LaunchFolder,
    ) -> Result<Launch> {
        let mut warnings = Vec::new();
        if let Some(effort) = &composition.effort
            && let Some(refused) = self.effort_refused(composition.model.as_deref(), effort)
        {
            return Err(Error::Refused(refused));
        }
        let overlays = existing(&composition.overlays, |path| {
            warnings.push(format!(
                "Project skipped: {} is not there any more.",
                path.display()
            ));
        });
        self.check_rules(&composition.tool_lists())?;
        let shipped = shipped_skills::write(folder, composition)?;
        let layer = PortableLayer::read(&overlays, cwd)
            .walked_from(walk_root(cwd))
            .with_shipped(shipped.as_ref());
        let instructions = launch_instructions(self, &layer, composition);
        let rules = self.rules_of(cwd, folder, composition)?;
        let saved = config::saved_permissions(&self.settings.state_dir).unwrap_or_else(|| {
            warnings.push(format!(
                "{} could not be read, so the permissions you saved in agy, deny rules included, are not in force in this session.",
                self.settings.state_dir.join(config::SETTINGS_FILE).display()
            ));
            config::SavedPermissions::default()
        });
        let written = launch::write(
            folder.path(),
            &launch::Contents {
                cwd,
                mode: rules.mode,
                rules: &rules.rules,
                saved: &saved,
                servers: &composition.agent_tools,
                instructions: instructions.as_deref(),
                layer: &layer,
            },
        )?;
        let mode = rules.mode;
        Self::allow_skills(folder, rules, &written.skills)?;
        let (program, leading) = self.command();
        let args: Vec<OsString> = leading
            .into_iter()
            .chain(launch::argv(folder.path(), &written.settings, mode, prompt))
            .chain(
                resume
                    .into_iter()
                    .flat_map(|id| [OsString::from("--conversation"), id.into()]),
            )
            .chain(choice_args(
                composition.model.as_deref(),
                composition.effort.as_ref(),
            ))
            .collect();
        let program = launcher::Native.resolve(&program, &args);
        let mut env = self.run_env();
        env.extend(
            REPORT_ENV
                .iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value))),
        );
        if let Some(server) = composition.agent_tools.first() {
            env.push((TOKEN_VAR.into(), server.token.clone().into()));
        }
        env.extend(program.env);
        Ok(Launch {
            spec: LaunchSpec {
                program: program.program,
                args: program.args,
                cwd: cwd.to_path_buf(),
                env,
                // agy picks a new conversation's id, and its SessionStart
                // reports it at the first prompt. It does not fire on a
                // resume, which knows its id already.
                conversation_id: resume.map(str::to_owned),
                launch_folder: Some(folder.path().to_path_buf()),
            },
            overlays: super::workspace::project_names(&overlays),
            composed_instructions: instructions.is_some(),
            warnings,
            not_taken: layer.not_taken(&self.workspace()),
            first_message: None,
        })
    }
}

/// The file a run of `program`, with `leading` before its own arguments,
/// runs: the script it is given first (the fake, under Node), else the
/// program itself, which `agy update` rewrites in place.
fn file_run<'a>(program: &'a OsStr, leading: &'a [OsString]) -> &'a Path {
    leading
        .first()
        .map_or_else(|| Path::new(program), Path::new)
}

/// The paths that are still there, calling `gone` for each that is not.
fn existing(paths: &[PathBuf], mut gone: impl FnMut(&Path)) -> Vec<PathBuf> {
    paths
        .iter()
        .filter(|path| {
            let there = path.exists();
            if !there {
                gone(path);
            }
            there
        })
        .cloned()
        .collect()
}

/// `--model <base>` and `--effort <level>` for what a launch names, each
/// where it names one.
pub fn choice_args(model: Option<&str>, effort: Option<&EffortLevel>) -> Vec<OsString> {
    let mut args = Vec::new();
    if let Some(model) = model.map(str::trim).filter(|model| !model.is_empty()) {
        args.extend(["--model".into(), model.into()]);
    }
    if let Some(effort) = effort {
        args.extend(["--effort".into(), effort.as_str().into()]);
    }
    args
}

/// Where agy's own walk for `AGENTS.md`, `GEMINI.md` and `.agents/` stops:
/// the repository's root, the nearest folder at or above `cwd` holding
/// `.git`, and with none `cwd` alone.
pub fn walk_root(cwd: &Path) -> PathBuf {
    cwd.ancestors()
        .find(|folder| folder.join(".git").exists())
        .unwrap_or(cwd)
        .to_path_buf()
}

/// How agy takes a workspace: it reads `AGENTS.md` and `GEMINI.md` itself,
/// and the portable skills. What it keeps in a project is those two files
/// and its `.agents/` folder, under each name it reads that folder by
/// ([`config::AGENTS_FOLDERS`]); `AGENTS.md` and `.agents/` are Codex's too.
pub fn workspace_support() -> WorkspaceSupport {
    WorkspaceSupport::taking(
        config::INSTRUCTION_FILES,
        [WorkspacePart::Instructions, WorkspacePart::Skills],
    )
    .keeping(
        config::INSTRUCTION_FILES
            .into_iter()
            .map(str::to_owned)
            .chain(config::AGENTS_FOLDERS.map(|folder| format!("{folder}/"))),
    )
}

impl AgentBackend for AntigravityBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Antigravity"
    }

    fn launch(&self, request: &LaunchRequest, folder: &LaunchFolder) -> Result<Launch> {
        self.compose(
            &request.folder,
            request.prompt.as_deref(),
            None,
            &request.composition,
            folder,
        )
    }

    fn resumer(&self) -> Option<&dyn Resumer> {
        Some(self)
    }

    fn history(&self) -> Option<&dyn HistorySource> {
        Some(self)
    }

    fn live_conversations(&self) -> Option<&dyn LiveConversations> {
        Some(self)
    }

    /// Its own OSC 7501 reports, with the hook naming its conversation and
    /// process.
    fn status_origin(&self) -> StatusOrigin {
        StatusOrigin::OwnReports
    }

    /// A plan to review, reported with no turn going by the hook's record
    /// (none is there after a resume), is a turn that ended: agy's composer
    /// is open and takes the next message. Any other `blocked`, one with a
    /// message Floti does not know included, is a dialog.
    fn read_status_report(
        &self,
        mut report: ReportedStatus,
        hook: Option<&HookStatus>,
    ) -> ReportedStatus {
        let said = &mut report.report;
        let at_rest = hook.is_none_or(|hook| hook.state == HookState::Idle);
        if at_rest
            && said.state == ReportState::Blocked
            && said.kind == Some(BlockedKind::Permission)
            && said.message == PLAN_TO_REVIEW
        {
            said.state = ReportState::Done;
            said.kind = None;
        }
        report
    }

    fn hook(&self) -> Option<&dyn HookBinding> {
        Some(self)
    }

    /// Its shell runs in a sandbox that refuses loopback connections.
    fn shell_reaches_host(&self) -> bool {
        false
    }

    /// agy lays no MCP tool out as one of its own: it calls each through
    /// `call_mcp_tool`.
    fn tool_call_guidance(&self) -> Option<&'static str> {
        Some(
            "Here a tool is called through call_mcp_tool: ServerName its server, ToolName its name, Arguments its own.",
        )
    }

    fn agent_tools(&self) -> Option<&dyn AgentTools> {
        Some(self)
    }

    fn permissions(&self) -> Option<&dyn Permissions> {
        Some(self)
    }

    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        Some(self)
    }

    fn sign_in(&self) -> Option<&dyn SignInCheck> {
        Some(self)
    }

    /// `agy`, while the record of its finished onboarding is not in its
    /// state root: until then its TUI waits on a colour-scheme screen.
    fn unfinished_setup(&self) -> Option<&'static str> {
        (!sign_in::onboarding_finished(&self.settings.state_dir)).then_some(sign_in::SETUP_COMMAND)
    }

    /// The base models agy lists, in its order, from its catalog as far as
    /// it has been read: none until it has.
    fn models(&self) -> Vec<String> {
        self.catalog_known()
            .map(|catalog| catalog.names())
            .unwrap_or_default()
    }

    /// The levels some model takes, from its catalog as far as it has been
    /// read; the five every client knows until it has, or when there is no
    /// catalog to read, and agy decides.
    fn efforts(&self) -> Vec<EffortLevel> {
        self.catalog_known()
            .map_or_else(models::without_catalog, |catalog| catalog.efforts())
    }

    /// Each model's own levels, from its catalog as far as it has been read.
    fn model_efforts(&self) -> Vec<(String, Vec<EffortLevel>)> {
        self.catalog_known()
            .map(|catalog| catalog.model_efforts())
            .unwrap_or_default()
    }

    /// The model's own levels, waiting for the catalog to be read; those of
    /// every model for one the catalog does not know, and the five every
    /// client knows with no catalog.
    fn efforts_of(&self, model: &str) -> Vec<EffortLevel> {
        let Some(catalog) = self.catalog() else {
            return models::without_catalog();
        };
        catalog
            .model(model)
            .map_or_else(|| catalog.efforts(), |known| known.efforts.clone())
    }

    /// The levels some model takes, waiting for the catalog to be read.
    fn efforts_for_start(&self) -> Vec<EffortLevel> {
        self.catalog()
            .map_or_else(models::without_catalog, |catalog| catalog.efforts())
    }

    fn read_choices_ahead(&self) {
        let _ = self.catalog_known();
    }

    fn tell_choices_read(&self, told: super::ChoicesRead) {
        self.catalogs.tell(told);
    }

    fn choices_read_within(&self, within: Duration) {
        if let Some((program, _)) = self.found() {
            self.catalogs.wait(&program, within);
        }
    }

    /// The token file agy writes in its state root. Its sign-in in the OS's
    /// credential store, and a plugin's own `auth.json`, are never read
    /// either: Floti asks `agy login --status` ([`sign_in`]).
    fn credential_paths(&self) -> Vec<PathBuf> {
        vec![self.settings.state_dir.join("antigravity-oauth-token")]
    }

    fn tested_range(&self) -> Option<TestedVersions> {
        Some(TESTED_VERSIONS)
    }

    /// The composed instructions go as always-on rules in the launch
    /// folder, and the skills of projects it does not walk to as folders
    /// linked there.
    fn portable(&self) -> Option<PortableDelivery> {
        Some(PortableDelivery {
            instructions: Delivery::Folder,
            skills: Delivery::Folder,
        })
    }

    /// A bracketed paste, submitted by Enter (CR) after [`INPUT_PAUSE`], and
    /// stopped by Escape, which ends a turn or cancels a prompt. Ctrl+C is
    /// never sent: on an idle prompt it arms agy's exit. Its prompts are
    /// answered in its terminal only: no hook of its says what one asks.
    ///
    /// agy 1.6.3 attaches a picture from the clipboard alone, never a pasted
    /// path, and reads a file mentioned on a line of its own at once.
    ///
    /// During a turn agy keeps a message until the turn ends or gives it to
    /// the turn after the running step, as the user has set it, and Alt+M does
    /// the other one. So the key is Enter where theirs gives it at once.
    fn input(&self) -> Option<AgentInput> {
        let enter: &[u8] = if config::enter_gives_at_once(&self.settings.state_dir) {
            b"\r"
        } else {
            b"\x1bm"
        };
        Some(
            AgentInput::bracketed(b"\r", Some(b"\x1b"), INPUT_PAUSE, TURN_SHOWS_WITHIN)
                .during_a_turn(enter, None)
                .with_commands('/')
                .taking_pictures(PictureInput::Mentioned)
                .answering(None),
        )
    }

    fn workspace(&self) -> WorkspaceSupport {
        workspace_support()
    }

    /// Every live agy on the machine, from its held presence locks.
    fn registry(&self) -> Option<Knowable<Vec<LiveRecord>>> {
        Some(self.registry.get())
    }

    fn config(&self) -> Option<&dyn ConfigSource> {
        Some(self)
    }

    fn commands(&self) -> Option<&dyn AgentCommands> {
        Some(self)
    }
}

/// agy's own config, read and never written ([`config`]).
impl ConfigSource for AntigravityBackend {
    fn config_files(&self, project: Option<&Path>) -> Result<Vec<ConfigFile>> {
        config::config_files(&self.settings.state_dir, project, &self.credential_paths())
    }

    fn agent_config(&self) -> Option<crate::agent_config::AgentConfig> {
        Some(AntigravityBackend::agent_config(self))
    }

    fn effective_view(&self, input: &crate::agent_config::EffectiveInput) -> Option<EffectiveView> {
        Some(config::effective_view(self, input))
    }

    fn in_project(&self, rel_path: &str) -> Option<String> {
        config::in_project(rel_path)
    }

    fn kept_out(&self, rel_path: &str) -> Option<&'static str> {
        config::kept_out(rel_path)
    }

    fn kept_out_of_project(&self, rel_path: &str) -> Option<&'static str> {
        config::kept_out_of_project(rel_path)
    }
}

/// `agy --conversation <id>` in the folder history recorded, with this
/// launch's hook, tools, rules, mode and workspace, the mode given again as
/// agy does not keep it, and a prompt as the next turn. agy grows the
/// conversation's own transcript.
impl Resumer for AntigravityBackend {
    fn resume(&self, request: &ResumeRequest, folder: &LaunchFolder) -> Result<Launch> {
        let id = request.conversation_id.trim();
        if !history::is_conversation_id(id) {
            return Err(Error::backend(
                &self.id,
                format!("resume {id:?}, which is not an Antigravity conversation id"),
            ));
        }
        self.compose(
            &request.folder,
            request.prompt.as_deref(),
            Some(&id.to_lowercase()),
            &request.composition,
            folder,
        )
    }

    fn command(&self) -> &'static str {
        "agy --conversation"
    }
}

/// Its transcripts under `brain/` in its state root, read and never
/// written.
impl LiveConversations for AntigravityBackend {
    fn root(&self) -> PathBuf {
        self.settings.state_dir.join("brain")
    }

    fn records(&self, conversation_id: &str) -> Result<Vec<PathBuf>> {
        history::record(&self.settings.state_dir, conversation_id)
            .map(|file| file.into_iter().collect())
    }

    fn reader(&self, conversation_id: &str, _file: &Path) -> Box<dyn RecordReader> {
        Box::new(live::Reader::new(conversation_id))
    }

    fn reader_at(
        &self,
        conversation_id: &str,
        file: &Path,
        _: LineAt,
    ) -> Option<Box<dyn RecordReader>> {
        Some(self.reader(conversation_id, file))
    }

    fn names_by_line(&self) -> bool {
        true
    }
}

impl HistorySource for AntigravityBackend {
    fn conversations(&self) -> Result<Vec<super::Conversation>> {
        history::conversations(&self.settings.state_dir)
    }

    fn listed(&self) -> Result<Vec<Listed>> {
        history::listed(&self.settings.state_dir)
    }

    fn read_on(&self, listed: &Listed, held: Option<Reading>) -> Result<Option<ReadOn>> {
        Ok(history::read_on(listed, held))
    }

    fn transcript(&self, conversation_id: &str) -> Result<Option<Transcript>> {
        history::transcript(&self.settings.state_dir, conversation_id)
    }

    fn holds(&self, conversation_id: &str) -> Result<bool> {
        history::holds(&self.settings.state_dir, conversation_id)
    }

    fn transcripts_dir(&self) -> Option<PathBuf> {
        Some(self.settings.state_dir.join("brain"))
    }
}

/// `floti hook antigravity` in `.agents/hooks.json` in the launch folder,
/// spelled for the system's command processor.
impl HookBinding for AntigravityBackend {
    fn format(&self) -> &'static dyn EventFormat {
        &hook::AntigravityFormat
    }

    fn give(&self, hook: &HookCommand, folder: &LaunchFolder) -> Result<Registration> {
        let agents = folder.path().join(launch::AGENTS_DIR);
        std::fs::create_dir_all(&agents)
            .map_err(|source| Error::path("create", &agents, source))?;
        let hooks = agents.join("hooks.json");
        let text = format!(
            "{:#}",
            launch::hooks_json(&hook_line(hook, &NativeShell), &HOOK_EVENTS)
        );
        std::fs::write(&hooks, text).map_err(|source| Error::path("write", &hooks, source))?;
        Ok(Registration::default())
    }

    /// agy starts each hook as `cmd /s /c` on Windows, with no `/d`.
    fn runs_auto_run_first(&self) -> bool {
        true
    }
}

/// `agy login --status`, run as a launch runs agy, within the settings'
/// bound.
impl SignInCheck for AntigravityBackend {
    fn signed_in(&self) -> SignIn {
        let Some((program, leading)) = self.found() else {
            return SignIn {
                signed_in: Knowable::Unknown,
                signal: "agy was not found, so it could not be asked".to_owned(),
            };
        };
        let args: Vec<OsString> = leading
            .into_iter()
            .chain(["login".into(), "--status".into()])
            .collect();
        let answer = ask::ask(&program, &args, &self.run_env(), self.settings.ask_within).answer();
        sign_in::from_status(answer.as_ref())
    }

    fn sign_in_command(&self) -> &str {
        sign_in::SIGN_IN_COMMAND
    }
}

/// `hook`'s command line as `shell`'s system command processor reads it.
pub fn hook_line(hook: &HookCommand, shell: &dyn CommandShell) -> String {
    let mut words = vec![hook.program.to_string_lossy().into_owned()];
    words.extend(
        hook.args()
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned()),
    );
    shell.system_line(&words)
}

impl AgentTools for AntigravityBackend {
    /// Writes `mcp_config.json` alone, for a caller registering the tools
    /// apart from a launch; a launch writes it with the rest.
    fn register(&self, servers: &[AgentToolServer], folder: &LaunchFolder) -> Result<Registration> {
        if servers.is_empty() {
            return Ok(Registration::default());
        }
        let agents = folder.path().join(launch::AGENTS_DIR);
        std::fs::create_dir_all(&agents)
            .map_err(|source| Error::path("create", &agents, source))?;
        let text = format!("{:#}", launch::mcp_config(servers));
        PrivateNative.write(&agents.join("mcp_config.json"), text.as_bytes())?;
        Ok(Registration::default())
    }

    /// Floti's own grammar, which the hook decides by.
    fn tool_rule(&self, server: &str, tool: &str) -> String {
        format!("tool({server}/{tool})")
    }

    fn command_rule(&self, command: &str) -> String {
        format!("command({command} *)")
    }
}

impl Permissions for AntigravityBackend {
    fn arguments(&self, mode: PermissionMode) -> Vec<OsString> {
        launch::mode_arg(mode)
            .map(|mode| vec!["--mode".into(), mode.into()])
            .unwrap_or_default()
    }

    /// Every mode maps to agy's, Auto to its own judge. A tool rule is
    /// `floti hook`'s to decide, so it is one Floti's grammar reads.
    fn can_enforce(&self, rule: &ToolRule) -> bool {
        match rule {
            ToolRule::PermissionMode(_) => true,
            ToolRule::AllowedTool(tool) | ToolRule::DisallowedTool(tool) => {
                Rule::parse(tool).is_ok()
            }
        }
    }
}

/// `agy` as setup finds it: a bare name on `PATH` first, then where its
/// installer puts it; a path where it names one.
impl ExecutableSetup for AntigravityBackend {
    fn discovered(&self) -> Option<PathBuf> {
        let program = &self.settings.program;
        let bare =
            Path::new(program).components().count() == 1 && !Path::new(program).is_absolute();
        if !bare {
            return launcher::Native.find(program);
        }
        self.settings
            .path
            .iter()
            .flat_map(std::env::split_paths)
            .filter(|folder| folder.is_absolute())
            .chain(self.settings.search_after.iter().cloned())
            .find_map(|folder| launcher::Native.find(folder.join(program).as_os_str()))
    }

    fn version(&self, chosen: Option<&Path>) -> Option<String> {
        let (program, leading) = match chosen {
            Some(chosen) => (chosen.as_os_str().to_owned(), Vec::new()),
            None => self.command(),
        };
        // Kept while the file it runs is unchanged, as a launch's check keeps
        // it: setup and the status checks hear what a launch checks, asking
        // twice runs it once, and a catalog kept for another version is not
        // served after this one has been seen.
        let identity = FileIdentity::of(file_run(&program, &leading));
        self.catalogs
            .version_with(&program, &leading, identity, &self.run_env())
    }

    fn version_command(&self) -> &str {
        "agy --version"
    }

    fn use_executable(&self, chosen: Option<PathBuf>) {
        *self.chosen.write().unwrap_or_else(PoisonError::into_inner) = chosen;
    }

    fn config_dir(&self) -> Option<PathBuf> {
        Some(self.settings.state_dir.clone())
    }

    /// Its installer, in either kind of shell, and its own updater.
    fn fixes(&self, shell: ShellFamily) -> ExecutableFixes {
        let install = match shell {
            ShellFamily::PowerShell => "irm https://antigravity.google/cli/install.ps1 | iex",
            ShellFamily::Posix => "curl -fsSL https://antigravity.google/cli/install.sh | bash",
        };
        ExecutableFixes {
            program: "agy".to_owned(),
            looked_in: self.settings.search_after.clone(),
            install: install.to_owned(),
            update: "agy update".to_owned(),
            downgrade: install.to_owned(),
            newer: None,
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod choice_tests;
