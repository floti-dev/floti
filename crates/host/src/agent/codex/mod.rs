//! Codex, the second agent backend: launch, rules and modes, agent tools,
//! the workspace and status, from the proof recorded against Codex 0.174.0.
//!
//! Everything Floti gives a Codex session is given for that one launch, as
//! `-c key=value` overrides on its command line ([`argv`]) and variables in
//! its environment, and nothing is written under its config folder
//! (`$CODEX_HOME`, else `~/.codex`) or into the repository:
//!
//! - `floti hook codex` ([`hook`]) runs at `SessionStart`, `PreToolUse` and
//!   `PermissionRequest`, given as `-c hooks.<Event>` with
//!   `--dangerously-bypass-hook-trust`, without which Codex runs no hook it
//!   has not been told to trust. Its command line is spelled for the shell
//!   Codex runs hooks in ([`HookCommand::command_line`]). Codex's modes are
//!   its own: Floti's mode maps to its approval policy and sandbox
//!   ([`argv::permission_args`]), the hook answers only the launch's rules
//!   and its launch folder's deny, and Codex's mode decides the rest. In Ask
//!   and Accept edits, then, an action inside the workspace runs unasked,
//!   and Codex asks only before it leaves its sandbox
//!   ([`AgentBackend::sandbox_runs_workspace_actions`]).
//! - Floti's tool families are MCP servers, `mcp_servers.floti_<family>`,
//!   each with its URL and the session's token in `FLOTI_AGENT_TOKEN`
//!   (`bearer_token_env_var`), never on the command line; each tool the
//!   launch allows up front is marked `approval_mode = "approve"`. No other
//!   server is forwarded: Codex loads a workspace's own `.codex/config.toml`
//!   servers itself from a repository inside it, as from its root, through
//!   the same `project_root_markers` walk, and only where the user trusted
//!   the folder, as Codex does everywhere.
//! - Codex reads `AGENTS.md` and `.agents/skills` itself, walking from its
//!   project's root down to its working folder. Inside a workspace the root
//!   is the workspace (`project_root_markers` names its manifest); elsewhere
//!   it is the repository (`.git`), else the working folder alone
//!   ([`walk_root`]). Whatever that walk does not reach (another project's
//!   instructions and skills, an agent's body, Floti's own sections) goes as
//!   `developer_instructions`. Codex reads those from no file Floti could
//!   give it: `model_instructions_file` replaces Codex's own base
//!   instructions, and `--profile` reads only from its config folder. So a
//!   launch whose command line, the hook's arguments on it, is past what the
//!   OS starts is refused before it starts, naming the instructions' length
//!   and the overlays they came from
//!   ([`AgentBackend::command_line_too_long`]); nothing is dropped to fit.
//! - Its status is the OSC 7501 reports it writes itself, `idle` once its
//!   composer is up the first ([`StatusOrigin::OwnReports`]); the hook's
//!   record names its conversation, which Codex picks and the hook's
//!   `SessionStart` reports. The sessions it runs on this machine, whoever started them, are the
//!   threads its server holds a lock for ([`registry`]).
//! - A conversation reopens with `codex resume <id> -C <folder>` and this
//!   launch's options, and History reads Codex's rollouts ([`history`]).
//! - Its models and their effort levels are its own catalog, `codex debug
//!   models` ([`models`]), each model's levels in Codex's own words, read off the host's start on a thread of its own
//!   ([`catalogs`]) and kept for the executable and the version
//!   `codex --version` reports, so an update in place reads it afresh. The
//!   version a launch checks against [`TESTED_VERSIONS`] is kept beside it,
//!   for the same executable and file, so launch warnings, setup, doctor
//!   and the model choices follow an update or a downgrade together. Every question put to
//!   Codex is bounded, and its process tree ended past the bound ([`ask`]). A launch names a model with `-m` and
//!   an effort with `-c model_reasoning_effort`; an effort the model lacks
//!   is refused before it starts, naming both. A version outside
//!   [`TESTED_VERSIONS`] is a warning, and the launch goes ahead.
//! - Whether it is signed in is what `codex login status` says
//!   ([`sign_in`]).
//!
//! On Windows Codex is an npm shim (`codex.cmd`), which the platform
//! launcher runs as Node on its script, so no argument passes through
//! `cmd.exe`. Its credentials (`auth.json` and `.sandbox-secrets`) are
//! named in [`AgentBackend::credential_paths`] and never opened.

pub mod argv;
pub mod catalogs;
mod commands;
mod config;
pub mod history;
pub mod hook;
pub(crate) mod lines;
mod live;
pub mod local;
pub mod models;
mod patch;
pub mod registry;
pub mod server_name;
pub mod sign_in;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::EffortLevel;
use floti_protocol::channels::workspace::ConfigFile;
use floti_protocol::{BackendId, Knowable, WorkspacePart, WorkspaceSupport};
use toml::Value;

use super::availability;
use super::rules::Rule;
use super::shipped_skills;
use super::workspace::{PortableLayer, launch_instructions};
use super::{
    AgentBackend, AgentInput, AgentToolServer, AgentTools, Composition, ConfigSource, Delivery,
    EventFormat, ExecutableFixes, ExecutableSetup, HistorySource, HookBinding, HookCommand, Launch,
    LaunchFolder, LaunchRequest, LaunchSpec, Permissions, PictureInput, PortableDelivery,
    PromptKeys, Registration, ResumeRequest, Resumer, SignIn, SignInCheck, StatusOrigin,
    TestedVersions, ToolRule, Transcript, Version, VersionCheck,
};
use crate::agent::ask;
use crate::agent::commands::AgentCommands;
use crate::agent::live::{LineAt, LiveConversations, RecordReader};
use crate::agent::local::{LOCAL_KEY_ENV, LocalModelGiven, RecordedModel};
use crate::agent_cli::TOKEN_VAR;
use crate::agent_tools::DirectAccess;
use crate::history::reading::{Listed, ReadOn, Reading};
use crate::platform::command_shell::{Native as NativeShell, ShellFamily};
use crate::platform::folders::UserEnv;
use crate::platform::launcher::command_line::Overrun;
use crate::platform::launcher::{self, FileIdentity, Program, ProgramLauncher};
use crate::workspace::discovery::scan::manifest_of;
use crate::workspace::discovery::suggest::find_enclosing_workspace;
use crate::{Error, Result};

/// The backend's id.
pub const ID: &str = "codex";

/// The versions this backend was tested against: 0.174.0, the version the
/// proof was recorded on, through 0.180.0. On 0.177.3 a child started by a
/// Claude Code session ran its task. On 0.180.0 `pnpm codex-check` found every
/// flag, the sign-in line, the catalog's fields and the `-c` overrides Floti
/// uses (Codex calls `-c` deprecated since 0.177.3, and still applies it),
/// and it reported itself idle at its composer, as 0.178.0 does.
pub const TESTED_VERSIONS: TestedVersions = TestedVersions {
    min: Version(0, 174, 0),
    below: Version(0, 181, 0),
};

/// The events `floti hook` is run at: the session's start, which names its
/// conversation, and the two points a tool is decided at. Every hook call
/// starts a shell (Windows PowerShell on Windows), so Codex is given no turn
/// hooks: its status is its own reports.
pub const HOOK_EVENTS: [&str; 3] = ["SessionStart", "PreToolUse", "PermissionRequest"];

/// How long Codex gives each hook run, in seconds.
const HOOK_TIMEOUT_SECS: i64 = 30;

/// How long to wait between the end of a paste and the submit key: a chosen
/// default, as Claude Code's is.
pub const INPUT_PAUSE: Duration = Duration::from_millis(250);

/// How long Codex is given to read a picture after the paste of its path: a
/// chosen default, as Claude Code's is.
pub const PICTURE_PAUSE: Duration = Duration::from_secs(1);

/// How long its reports may take to show the turn a submit key began: a
/// chosen default.
pub const TURN_SHOWS_WITHIN: Duration = Duration::from_secs(2);

/// What answers its prompt for a command or a patch: `y` allows that one and
/// Escape denies it. Its prompt for an MCP tool is another dialog, where `y`
/// does nothing.
///
/// Its prompt for extra permissions, which runs no hook and where `y` grants
/// them for the whole turn, is raised only with the features
/// `exec_permission_approvals` or `request_permissions_tool`, both off by
/// default (its source at 0.178.0). A prompt raised while another is open
/// waits behind it.
const PROMPT_KEYS: PromptKeys = PromptKeys {
    allow_once: b"y",
    deny: b"\x1b",
    tools: &["Bash", "apply_patch"],
    // It draws its prompt as it says that it waits, but for a second after
    // the last key in its message box (`PROMPT_TYPING_IDLE_DELAY` in its
    // source at 0.178.0).
    drawn_within: Duration::ZERO,
    held_after_input: Duration::from_millis(1_500),
};

/// Where Codex is and where it keeps its records.
#[derive(Debug, Clone)]
pub struct CodexSettings {
    /// `codex`, by path or by name on `PATH`.
    pub program: OsString,
    /// Its config folder: `CODEX_HOME`, or `~/.codex`.
    pub config_dir: PathBuf,
    /// Pass `CODEX_HOME` to every session, for a config folder that is not
    /// the one the CLI would find on its own.
    pub pass_config_dir: bool,
    /// Folders `program`, when it is a bare name, is looked for in before
    /// `PATH`.
    pub search_first: Vec<PathBuf>,
    /// The `PATH` the user's environment gives, which a bare `program` is
    /// looked for on after `search_first`; `None` looks on none, as for an
    /// environment that names no `PATH`.
    pub path: Option<OsString>,
    /// How long one question put to Codex may take before its tree is
    /// ended: [`ask::ASK_WITHIN`].
    pub ask_within: Duration,
}

impl CodexSettings {
    /// `codex` in the user's program folders or on `PATH`, with the config
    /// folder the user's environment gives it. `None` without a home folder.
    pub fn from_env(env: &UserEnv) -> Option<Self> {
        let home = env.home.as_ref()?;
        let (config_dir, pass_config_dir) = match env.absolute_var("CODEX_HOME") {
            Some(dir) => (dir, true),
            None => (home.join(".codex"), false),
        };
        Some(Self {
            program: "codex".into(),
            config_dir,
            pass_config_dir,
            search_first: launcher::Native.user_bin_folders(home),
            path: env.var_any_case("PATH").cloned(),
            ask_within: ask::ASK_WITHIN,
        })
    }
}

/// The Codex backend.
pub struct CodexBackend {
    id: BackendId,
    settings: CodexSettings,
    /// The executable the user chose in setup, run in place of the one
    /// `settings` name.
    chosen: RwLock<Option<PathBuf>>,
    /// The catalog and version of the executable launched last, for the
    /// file it runs.
    catalogs: Arc<catalogs::Catalogs>,
    /// Its own records of its live sessions, read on their own cadence.
    registry: registry::Cached,
}

impl CodexBackend {
    pub fn new(settings: CodexSettings) -> Self {
        let catalogs = catalogs::Catalogs::new(settings.ask_within, catalogs::RETRY_AFTER);
        let registry = registry::cached(
            settings.config_dir.clone(),
            Arc::new(crate::platform::file_holders::Native),
        );
        Self {
            id: BackendId::new(ID),
            settings,
            chosen: RwLock::new(None),
            catalogs,
            registry,
        }
    }

    pub fn settings(&self) -> &CodexSettings {
        &self.settings
    }

    /// The executable launched now: the one [`Self::executable_found`]
    /// names, else a chosen one that has gone, for the OS to refuse rather
    /// than run another in its place, else the bare name.
    fn executable_now(&self) -> OsString {
        self.executable_found()
            .or_else(|| self.chosen())
            .map_or_else(|| self.settings.program.clone(), PathBuf::into_os_string)
    }

    /// The executable the user chose in setup, there or not.
    fn chosen(&self) -> Option<PathBuf> {
        self.chosen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The executable a launch runs, as availability names it
    /// ([`availability::executable_of`]): the one the user chose while it is
    /// there, else the one setup finds. `None` when the chosen one has gone
    /// or there is none, and nothing is run to ask it anything.
    fn executable_found(&self) -> Option<PathBuf> {
        let chosen = self.chosen();
        let chosen = chosen.as_deref().map(Path::to_string_lossy);
        availability::executable_of(self, chosen.as_deref())
            .0
            .map(|(path, _)| path)
    }

    /// Runs `executable` with `args` as a launch runs it, within the
    /// settings' bound.
    fn ask(&self, executable: &OsStr, args: &[&str]) -> ask::Asked {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        ask::ask(
            &executable.to_owned(),
            &args,
            &self.session_env(),
            self.settings.ask_within,
        )
    }

    /// The installed version against [`TESTED_VERSIONS`]: what the
    /// executable a launch runs reported, kept while the file it runs is
    /// unchanged and asked again once it changes ([`catalogs::Catalogs::version`]).
    /// Unknown with none to ask, or one that did not answer, which is asked
    /// again next time.
    pub fn version_check(&self) -> VersionCheck {
        let Some(executable) = self.executable_found() else {
            return VersionCheck::Unknown;
        };
        let identity = FileIdentity::of(&executable);
        self.catalogs
            .version(&executable.into_os_string(), identity, &self.session_env())
            .map_or(VersionCheck::Unknown, |said| TESTED_VERSIONS.check(&said))
    }

    /// Its catalog, as `codex debug models` printed it, waiting for it to be
    /// read; `None` with none to ask, one that printed no catalog, or one
    /// that did not answer.
    pub fn catalog(&self) -> Option<models::Catalog> {
        let executable = self.executable_found()?;
        let identity = FileIdentity::of(&executable);
        self.catalogs
            .read(&executable.into_os_string(), identity, self.session_env())
    }

    /// Its catalog as far as it has been read, without waiting; a read is
    /// started where none has been.
    fn catalog_known(&self) -> Option<models::Catalog> {
        let executable = self.executable_found()?;
        let identity = FileIdentity::of(&executable);
        let executable = executable.into_os_string();
        self.catalogs
            .read_ahead(&executable, identity, self.session_env());
        self.catalogs.known(&executable)
    }

    /// Why a launch of `model` cannot be given `effort`, or `None` when it
    /// can: the model's own levels, or with no model named those of every
    /// model Codex lists.
    fn effort_refused(&self, model: Option<&str>, effort: &EffortLevel) -> Option<String> {
        let model = model.map(str::trim).filter(|model| !model.is_empty());
        let takes = match model {
            Some(model) => self.efforts_of(model),
            None => self.efforts_for_start(),
        };
        models::refusal(model, effort, &takes)
    }

    /// `codex` with `args`, as the OS has to start it: an npm shim on
    /// Windows runs as Node on its script.
    fn program(&self, args: &[OsString]) -> Program {
        launcher::Native.resolve(&self.executable_now(), args)
    }

    fn session_env(&self) -> Vec<(OsString, OsString)> {
        if self.settings.pass_config_dir {
            vec![(
                "CODEX_HOME".into(),
                self.settings.config_dir.clone().into_os_string(),
            )]
        } else {
            Vec::new()
        }
    }

    /// Where Codex keeps its rollouts.
    fn sessions_dir(&self) -> PathBuf {
        self.settings.config_dir.join("sessions")
    }

    /// The way to the local models and the one a launch of `composition` runs
    /// on, or `None` for a launch on the account.
    fn on_local<'a>(
        &self,
        composition: &'a Composition,
    ) -> Result<Option<(&'a DirectAccess, &'a LocalModelGiven)>> {
        let on = composition
            .local_models
            .as_ref()
            .zip(composition.local_model.as_ref());
        match on.and_then(|_| local::taken_by_user(&self.settings.config_dir)) {
            Some(why) => Err(Error::Refused(why)),
            None => Ok(on),
        }
    }

    /// Composes one launch: a new conversation, or `resume`, the one Codex
    /// knows by that id, reopened in `cwd`.
    fn compose(
        &self,
        cwd: &Path,
        prompt: Option<&str>,
        resume: Option<&str>,
        composition: &Composition,
        folder: &LaunchFolder,
    ) -> Result<Launch> {
        let mut warnings = Vec::new();
        let on_local = self.on_local(composition)?;
        let effort = match (&composition.effort, on_local) {
            (Some(asked), Some((_, model))) => model.thinking.nearest(asked, local::OFF),
            (Some(asked), None) => {
                if let Some(refused) = self.effort_refused(composition.model.as_deref(), asked) {
                    return Err(Error::Refused(refused));
                }
                Some(asked.clone())
            }
            (None, _) => None,
        };
        let overlays = existing(&composition.overlays, |path| {
            warnings.push(format!(
                "Project skipped: {} is not there any more.",
                path.display()
            ));
        });
        let extra_folders = existing(&composition.extra_folders, |path| {
            warnings.push(format!(
                "Folder skipped: {} is not there any more.",
                path.display()
            ));
        });
        let walk = walk_root(cwd);
        let shipped = shipped_skills::write(folder, composition)?;
        let layer = PortableLayer::read(&overlays, cwd)
            .walked_from(walk.root.clone())
            .with_shipped(shipped.as_ref());
        let instructions = launch_instructions(self, &layer, composition);

        self.check_rules(&composition.tool_lists())?;
        let registration = self.tool_arguments(&composition.agent_tools, composition)?;
        let permission_args = composition
            .permission_mode
            .map(argv::permission_args)
            .unwrap_or_default();
        let given = on_local
            .map(|(access, _)| {
                let catalog = local::write_catalog(folder, &composition.local_model_list)?;
                Ok::<_, Error>((format!("{}/v1", access.url), catalog))
            })
            .transpose()?;
        let args = argv::build(&argv::Argv {
            resume: resume.map(|conversation_id| argv::Resume {
                conversation_id,
                folder: cwd,
            }),
            local: given.as_ref().map(|(base_url, catalog)| argv::Local {
                base_url,
                key_env: LOCAL_KEY_ENV,
                catalog,
            }),
            extra_folders: &extra_folders,
            root_markers: walk.marker.as_deref(),
            developer_instructions: instructions.as_deref(),
            tool_args: &registration.args,
            permission_args: &permission_args,
            model: match on_local {
                Some((_, model)) => Some(&model.id),
                None => composition.model.as_deref(),
            },
            effort: effort.as_ref().map(EffortLevel::as_str),
            prompt,
        });
        let program = self.program(&args);
        let mut env = self.session_env();
        env.extend(registration.env);
        if let Some((access, _)) = on_local {
            env.push((LOCAL_KEY_ENV.into(), access.token.clone().into()));
        }
        env.extend(program.env);
        Ok(Launch {
            spec: LaunchSpec {
                program: program.program,
                args: program.args,
                cwd: cwd.to_path_buf(),
                env,
                // Codex picks a new one's id; the hook's `SessionStart`
                // reports it.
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

    /// The overrides that register `servers` for one launch, and the
    /// variable holding the session's token: each family's URL and the name
    /// of that variable, then `approval_mode = "approve"` for each tool the
    /// launch allows up front, the family's read-only tools and those
    /// `composition`'s allow rules name one by one, and none that one of its
    /// deny rules names: Codex runs an approved tool unasked, so a deny
    /// would otherwise rest on the hook alone.
    fn tool_arguments(
        &self,
        servers: &[AgentToolServer],
        composition: &Composition,
    ) -> Result<Registration> {
        let mut args = Vec::new();
        let Some(token) = servers.first().map(|server| server.token.clone()) else {
            return Ok(Registration::default());
        };
        // A rule Floti's grammar cannot read names nothing here; the launch's
        // rules refuse it before the agent starts.
        let denied: Vec<Rule> = composition
            .disallowed_tools
            .iter()
            .filter_map(|rule| Rule::parse(rule).ok())
            .collect();
        for server in servers {
            let key = server_name::codex(&server.name);
            if !argv::is_bare_key(&key) {
                return Err(Error::backend(
                    &self.id,
                    format!("register the agent tool family {}", server.name),
                ));
            }
            let at = |field: &str| format!("mcp_servers.{key}.{field}");
            args.extend(argv::config(&at("url"), server.url.as_str()));
            args.extend(argv::config(&at("bearer_token_env_var"), TOKEN_VAR));
            let mut approved: Vec<&str> = server
                .allowed_tools
                .iter()
                .map(String::as_str)
                .chain(
                    composition
                        .allowed_tools
                        .iter()
                        .filter_map(|rule| named_tool(rule, &server.name)),
                )
                .filter(|tool| argv::is_bare_key(tool))
                .filter(|tool| {
                    !denied
                        .iter()
                        .any(|rule| rule.names_served_tool(&server.name, tool))
                })
                .collect();
            approved.sort_unstable();
            approved.dedup();
            for tool in approved {
                args.extend(argv::config(
                    &at(&format!("tools.{tool}.approval_mode")),
                    "approve",
                ));
            }
        }
        Ok(Registration {
            args,
            env: vec![(TOKEN_VAR.into(), token.into())],
        })
    }
}

/// The tool of family `server` an allow rule names one by one, as Floti's
/// grammar (`tool(<server>/<tool>)`) or Claude Code's (`mcp__<server>__<tool>`)
/// writes it; `None` for any other rule, or one with a wildcard.
fn named_tool<'a>(rule: &'a str, server: &str) -> Option<&'a str> {
    let rule = rule.trim();
    let tool = rule
        .strip_prefix("tool(")
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|subject| subject.strip_prefix(server)?.strip_prefix('/'))
        .or_else(|| {
            rule.strip_prefix("mcp__")?
                .strip_prefix(server)?
                .strip_prefix("__")
        })?;
    (!tool.is_empty() && !tool.contains('*')).then_some(tool)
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

/// Where Codex's own walk for `AGENTS.md` and `.agents/skills` starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    /// The project root it walks down from to its working folder.
    pub root: PathBuf,
    /// The marker file passed as `project_root_markers`, for a session
    /// inside a workspace; `None` leaves Codex's own (`.git`).
    pub marker: Option<String>,
}

/// Codex's walk from `cwd`: inside a workspace, from the workspace, found by
/// its manifest (`workspace.yaml`, or the `harness.yaml` an older workspace
/// keeps), which is passed as the root marker; elsewhere from the nearest
/// folder at or above `cwd` holding `.git`, Codex's own marker; and with
/// neither, `cwd` alone.
pub fn walk_root(cwd: &Path) -> Walk {
    if let Some(workspace) = find_enclosing_workspace(cwd)
        && let Some(marker) = manifest_of(&workspace)
            .and_then(|file| Some(file.file_name()?.to_string_lossy().into_owned()))
    {
        return Walk {
            root: workspace,
            marker: Some(marker),
        };
    }
    let root = cwd
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .unwrap_or(cwd)
        .to_path_buf();
    Walk { root, marker: None }
}

impl AgentBackend for CodexBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Codex"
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

    /// Its own OSC 7501 reports, with the hook naming its conversation.
    fn status_origin(&self) -> StatusOrigin {
        StatusOrigin::OwnReports
    }

    fn registry(&self) -> Option<Knowable<Vec<super::LiveRecord>>> {
        Some(self.registry.get())
    }

    fn hook(&self) -> Option<&dyn HookBinding> {
        Some(self)
    }

    /// Its shell runs in a sandbox that refuses loopback connections.
    fn shell_reaches_host(&self) -> bool {
        false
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

    /// The models its picker lists, in its order, from its catalog as far
    /// as it has been read: none until it has.
    fn models(&self) -> Vec<String> {
        self.catalog_known()
            .map(|catalog| catalog.listed())
            .unwrap_or_default()
    }

    /// The levels some listed model takes, Codex's own words, from its
    /// catalog as far as it has been read; the five every client knows until
    /// it has, or when there is no catalog to read, and Codex decides.
    fn efforts(&self) -> Vec<EffortLevel> {
        self.catalog_known()
            .map_or_else(models::without_catalog, |catalog| catalog.efforts())
    }

    /// Each listed model's own levels, from its catalog as far as it has
    /// been read.
    fn model_efforts(&self) -> Vec<(String, Vec<EffortLevel>)> {
        self.catalog_known()
            .map(|catalog| catalog.model_efforts())
            .unwrap_or_default()
    }

    fn local_models(&self) -> bool {
        true
    }

    fn needs_responses(&self) -> bool {
        true
    }

    /// Codex reopens a conversation only with the provider it began on.
    fn crosses_to_local_models(&self) -> bool {
        false
    }

    fn recorded_model(&self, conversation_id: &str) -> Option<RecordedModel> {
        local::recorded_model(&self.sessions_dir(), conversation_id)
    }

    /// The model's own levels, listed or hidden, waiting for the catalog to
    /// be read; those of every listed model for one the catalog does not
    /// know, and the five every client knows with no catalog.
    fn efforts_of(&self, model: &str) -> Vec<EffortLevel> {
        let Some(catalog) = self.catalog() else {
            return models::without_catalog();
        };
        catalog
            .model(model)
            .map_or_else(|| catalog.efforts(), |known| known.efforts.clone())
    }

    /// The levels some listed model takes, waiting for the catalog to be
    /// read.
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
        if let Some(executable) = self.executable_found() {
            self.catalogs.wait(&executable.into_os_string(), within);
        }
    }

    /// `auth.json`, and the sandbox's own secrets, `.sandbox-secrets`. A
    /// sign-in Codex keeps in the OS's keyring is never read either: Floti
    /// asks `codex login status` ([`sign_in`]).
    fn credential_paths(&self) -> Vec<PathBuf> {
        vec![
            self.settings.config_dir.join("auth.json"),
            self.settings.config_dir.join(".sandbox-secrets"),
        ]
    }

    fn tested_range(&self) -> Option<TestedVersions> {
        Some(TESTED_VERSIONS)
    }

    /// In Ask and Accept edits its `workspace-write` sandbox runs commands
    /// and edits inside the workspace without asking.
    fn sandbox_runs_workspace_actions(&self) -> bool {
        true
    }

    /// Names the session's instructions, which Codex takes on its command
    /// line and reads from no file of Floti's, with the overlays they came
    /// from, and by how much they are too long.
    fn command_line_too_long(&self, launch: &Launch, overrun: &Overrun) -> String {
        let over = overrun.length - overrun.limit;
        let unit = overrun.unit;
        let measure = |text: &str| match unit {
            "characters" => text.encode_utf16().count(),
            _ => text.len(),
        };
        let instructions = launch
            .spec
            .args
            .iter()
            .filter_map(|arg| arg.to_str()?.strip_prefix("developer_instructions="))
            .map(measure)
            .next();
        let what = match instructions {
            Some(length) if length >= over => {
                let from = match launch.overlays.as_slice() {
                    [] => String::new(),
                    overlays => format!(", with the projects {},", overlays.join(", ")),
                };
                format!(
                    "The session's instructions{from} are {length} {unit}, {over} {unit} too long for Codex. Start it with fewer projects or a shorter role."
                )
            }
            _ => {
                format!("Start it with fewer projects, rules or tools, by at least {over} {unit}.")
            }
        };
        format!("Codex cannot start this session: its command line is too long. {what}")
    }

    /// The composed instructions go as `developer_instructions`; skills are
    /// the ones its own walk finds, and the index of the rest.
    fn portable(&self) -> Option<PortableDelivery> {
        Some(PortableDelivery {
            instructions: Delivery::Text,
            skills: Delivery::Walked,
        })
    }

    /// A bracketed paste, submitted by Enter (CR) after [`INPUT_PAUSE`], and
    /// stopped by Escape, which ends a turn as an interrupt; its prompts are
    /// answered by [`PROMPT_KEYS`]. Enter during a turn steers it: the message
    /// joins the turn after the running tool call.
    fn input(&self) -> Option<AgentInput> {
        Some(
            AgentInput::bracketed(b"\r", Some(b"\x1b"), INPUT_PAUSE, TURN_SHOWS_WITHIN)
                .during_a_turn(b"\r", None)
                .with_commands('/')
                .taking_pictures(PictureInput::Pasted {
                    pause: PICTURE_PAUSE,
                })
                .answering(Some(&PROMPT_KEYS)),
        )
    }

    fn workspace(&self) -> WorkspaceSupport {
        workspace_support()
    }

    fn config(&self) -> Option<&dyn ConfigSource> {
        Some(self)
    }

    fn commands(&self) -> Option<&dyn AgentCommands> {
        Some(self)
    }
}

/// Codex's own config, read and never written ([`config`]).
impl ConfigSource for CodexBackend {
    fn config_files(&self, project: Option<&Path>) -> Result<Vec<ConfigFile>> {
        config::config_files(&self.settings.config_dir, project, &self.credential_paths())
    }

    fn agent_config(&self) -> Option<crate::agent_config::AgentConfig> {
        Some(CodexBackend::agent_config(self))
    }

    fn effective_view(
        &self,
        input: &crate::agent_config::EffectiveInput,
    ) -> Option<floti_protocol::channels::workspace::EffectiveView> {
        Some(config::effective_view(self, input))
    }

    fn in_project(&self, rel_path: &str) -> Option<String> {
        config::in_project(rel_path)
    }

    fn kept_out(&self, rel_path: &str) -> Option<&'static str> {
        config::kept_out(rel_path)
    }
}

/// How Codex takes a workspace: it reads `AGENTS.md` itself, and the
/// portable skills. What it keeps in a project is `AGENTS.md`, the shared
/// `.agents/` folder and its own `.codex/`.
pub fn workspace_support() -> WorkspaceSupport {
    WorkspaceSupport::taking(
        ["AGENTS.md"],
        [WorkspacePart::Instructions, WorkspacePart::Skills],
    )
    .keeping(["AGENTS.md", ".agents/", ".codex/"])
}

/// `codex resume <id> -C <folder>` in the folder history recorded, with this
/// launch's hook, tools, rules, mode and workspace, and a prompt as the next
/// turn. Codex appends to the conversation's own rollout, and its
/// `SessionStart` reports the same id.
impl Resumer for CodexBackend {
    fn resume(&self, request: &ResumeRequest, folder: &LaunchFolder) -> Result<Launch> {
        let id = request.conversation_id.trim();
        if !history::is_conversation_id(id) {
            return Err(Error::backend(
                &self.id,
                format!("resume {id:?}, which is not a Codex conversation id"),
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
        "codex resume"
    }
}

/// Its rollouts under `$CODEX_HOME/sessions`, read and never written.
impl LiveConversations for CodexBackend {
    fn root(&self) -> PathBuf {
        self.sessions_dir()
    }

    fn records(&self, conversation_id: &str) -> Result<Vec<PathBuf>> {
        history::records(&self.sessions_dir(), conversation_id)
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
        let reader = live::Reader::within(conversation_id, file).ok()?;
        Some(Box::new(reader))
    }

    fn names_by_line(&self) -> bool {
        true
    }
}

impl HistorySource for CodexBackend {
    fn conversations(&self) -> Result<Vec<super::Conversation>> {
        history::conversations(&self.sessions_dir())
    }

    fn listed(&self) -> Result<Vec<Listed>> {
        history::listed(&self.sessions_dir())
    }

    fn read_on(&self, listed: &Listed, held: Option<Reading>) -> Result<Option<ReadOn>> {
        Ok(history::read_on(listed, held))
    }

    fn transcript(&self, conversation_id: &str) -> Result<Option<Transcript>> {
        history::transcript(&self.sessions_dir(), conversation_id)
    }

    fn holds(&self, conversation_id: &str) -> Result<bool> {
        history::holds(&self.sessions_dir(), conversation_id)
    }

    fn transcripts_dir(&self) -> Option<PathBuf> {
        Some(self.sessions_dir())
    }
}

/// `floti hook codex`, given as `-c hooks.<Event>` overrides for
/// [`HOOK_EVENTS`] with `--dangerously-bypass-hook-trust`, and nothing
/// written.
impl HookBinding for CodexBackend {
    fn format(&self) -> &'static dyn EventFormat {
        &hook::CodexFormat
    }

    fn give(&self, hook: &HookCommand, _folder: &LaunchFolder) -> Result<Registration> {
        Ok(Registration {
            args: hook_args(hook, &NativeShell),
            env: Vec::new(),
        })
    }
}

/// The overrides that run `hook` at each of [`HOOK_EVENTS`], its command
/// line spelled for `shell`, and the flag that runs them untrusted.
pub fn hook_args(
    hook: &HookCommand,
    shell: &dyn crate::platform::command_shell::CommandShell,
) -> Vec<OsString> {
    let mut handler = toml::Table::new();
    handler.insert("type".into(), Value::String("command".into()));
    handler.insert("command".into(), Value::String(hook.command_line(shell)));
    handler.insert("timeout".into(), Value::Integer(HOOK_TIMEOUT_SECS));
    let mut group = toml::Table::new();
    group.insert("hooks".into(), Value::Array(vec![Value::Table(handler)]));
    let value = Value::Array(vec![Value::Table(group)]);
    let mut args: Vec<OsString> = HOOK_EVENTS
        .iter()
        .flat_map(|event| argv::config(&format!("hooks.{event}"), value.clone()))
        .collect();
    args.push("--dangerously-bypass-hook-trust".into());
    args
}

/// `codex login status`, run as a launch runs Codex.
impl SignInCheck for CodexBackend {
    fn signed_in(&self) -> SignIn {
        let Some(executable) = self.executable_found() else {
            return SignIn {
                signed_in: Knowable::Unknown,
                signal: "codex was not found, so it could not be asked".to_owned(),
            };
        };
        sign_in::from_status(
            self.ask(executable.as_os_str(), &["login", "status"])
                .answer()
                .map(|answer| {
                    (
                        answer.succeeded,
                        format!("{}\n{}", answer.stdout, answer.stderr),
                    )
                }),
        )
    }

    fn sign_in_command(&self) -> &str {
        sign_in::SIGN_IN_COMMAND
    }
}

impl AgentTools for CodexBackend {
    fn register(
        &self,
        servers: &[AgentToolServer],
        _folder: &LaunchFolder,
    ) -> Result<Registration> {
        self.tool_arguments(servers, &Composition::default())
    }

    fn tool_rule(&self, server: &str, tool: &str) -> String {
        format!("mcp__{}__{tool}", server_name::codex(server))
    }

    /// Codex has no rule of its own for a command; the hook applies Floti's.
    fn command_rule(&self, command: &str) -> String {
        format!("command({command} *)")
    }
}

impl Permissions for CodexBackend {
    fn arguments(&self, mode: PermissionMode) -> Vec<OsString> {
        argv::permission_args(mode)
    }

    /// Every mode maps to its flags, Auto to its own reviewer
    /// (`--approve-for-me`, which 0.174.0's `codex --help` lists). A tool
    /// rule is `floti hook`'s to decide, so it is one Floti's grammar reads.
    fn can_enforce(&self, rule: &ToolRule) -> bool {
        match rule {
            ToolRule::PermissionMode(_) => true,
            ToolRule::AllowedTool(tool) | ToolRule::DisallowedTool(tool) => {
                Rule::parse(tool).is_ok()
            }
        }
    }
}

/// `codex` as setup finds it: a bare name in the user's program folders
/// first, then on `PATH`; a path where it names one.
impl ExecutableSetup for CodexBackend {
    fn discovered(&self) -> Option<PathBuf> {
        let program = &self.settings.program;
        let bare =
            Path::new(program).components().count() == 1 && !Path::new(program).is_absolute();
        if !bare {
            return launcher::Native.find(program);
        }
        let on_path = self
            .settings
            .path
            .iter()
            .flat_map(std::env::split_paths)
            .filter(|folder| folder.is_absolute());
        self.settings
            .search_first
            .iter()
            .cloned()
            .chain(on_path)
            .find_map(|folder| launcher::Native.find(folder.join(program).as_os_str()))
    }

    fn version(&self, chosen: Option<&Path>) -> Option<String> {
        let executable = chosen
            .map(Path::to_path_buf)
            .or_else(|| self.executable_found())?;
        // Kept while the file it runs is unchanged, as a launch's check keeps
        // it: setup and the status checks hear what a launch checks, asking
        // twice runs it once, and a catalog kept for another version is not
        // served after this one has been seen.
        let identity = FileIdentity::of(&executable);
        self.catalogs
            .version(&executable.into_os_string(), identity, &self.session_env())
    }

    fn version_command(&self) -> &str {
        "codex --version"
    }

    fn use_executable(&self, chosen: Option<PathBuf>) {
        *self.chosen.write().unwrap_or_else(PoisonError::into_inner) = chosen;
    }

    fn config_dir(&self) -> Option<PathBuf> {
        Some(self.settings.config_dir.clone())
    }

    /// npm's global install, in either kind of shell.
    fn fixes(&self, _shell: ShellFamily) -> ExecutableFixes {
        ExecutableFixes {
            program: "codex".to_owned(),
            looked_in: self.settings.search_first.clone(),
            install: "npm install -g @openai/codex".to_owned(),
            update: "npm install -g @openai/codex@latest".to_owned(),
            downgrade: format!("npm install -g @openai/codex@{}", TESTED_VERSIONS.min),
            newer: None,
        }
    }
}

#[cfg(test)]
mod tests;
