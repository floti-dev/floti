//! Pi (`pi`), the fourth agent backend, from the proof recorded against Pi
//! 1.12.0.
//!
//! Pi has no hooks file, no permission modes and no judge of its own: what it
//! has is extensions. Everything Floti gives a launch is on its command line,
//! in its environment or in its launch folder, and nothing is written under
//! Pi's own folder (`~/.pi/agent`) or into the repository:
//!
//! - Floti's extension ([`extension`]), given with `-e`, puts every tool call
//!   to `floti hook pi` ([`hook`]) and does what it answers, by the launch's
//!   rules and Floti's mode table. Pi has no mode that judges for itself, so
//!   Auto is not offered.
//! - The same extension registers Floti's tool families as MCP servers for
//!   the session, with the session's token in `FLOTI_AGENT_TOKEN`. Pi names
//!   their tools `mcp__floti_agents__<tool>`, which the rules read as
//!   `floti-agents/<tool>`.
//! - Pi reads one instruction file of each folder from the top of the drive
//!   down to its working folder, `AGENTS.md` before `CLAUDE.md`. What it does
//!   not read there goes in a file of the launch folder, given with
//!   `--append-system-prompt` ([`INSTRUCTIONS_FILE`]). Given one, Pi no longer
//!   looks for an `APPEND_SYSTEM.md`, so the one it would have read is named
//!   before it.
//! - The skills of the projects composed in, and Floti's own, are folders
//!   given with `--skill`. Those of the working folder and above it Pi finds
//!   itself, once the project is trusted, which the extension answers.
//! - Its conversations are its session files ([`entries`]): History
//!   ([`history`]) and a running session's chat ([`live`]) both read them, and
//!   a resume names the file with `--session`. What only the running Pi says,
//!   how full its context is and its commands, the extension keeps in the
//!   launch folder ([`note`]).
//! - A profile's and a role's Pi options ([`PiOptions`]) go with the launch
//!   alone: `-e` for each extension, as it was written, `--tools` with the
//!   tools turned on and off, and `--models`. One that Pi has installed is left
//!   out ([`packages`]), as Pi loads it already. Pi itself keeps what it
//!   fetches for an `npm:` or `git:` one under its own folder.
//! - Its status is the OSC 7501 reports it writes itself, asked for with
//!   `PI_PROGRAM_STATUS` ([`StatusOrigin::OwnReports`]). Floti picks the
//!   conversation's id (`--session-id`), and the hook's record names its file.
//! - Its models are `pi --offline --list-models` ([`models`]), read off the
//!   host's start and kept until the file Pi runs, or one of the files its
//!   list depends on, changes. It is signed in where that lists a model.
//!
//! On Windows Pi is a batch file. npm's the platform launcher runs as Node on
//! its script, and that of the installer at pi.dev is run so too
//! ([`managed`]), so no argument passes through `cmd.exe`. With any other
//! one, a prompt that `cmd.exe` would cut or change is refused. The variables
//! that move Pi's folders, `PI_CODING_AGENT_DIR` and
//! `PI_CODING_AGENT_SESSION_DIR`, are the user's, and every run of Pi has
//! them.

mod commands;
mod config;
mod entries;
pub mod extension;
mod history;
pub mod hook;
mod live;
pub mod managed;
pub mod models;
mod note;
mod packages;
pub mod setup;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::local_models::local_model_id;
use floti_protocol::channels::sessions::{EffortLevel, ModelUse, PiOptions, SessionCommand};
use floti_protocol::channels::workspace::{ConfigFile, EffectiveEntry};
use floti_protocol::{BackendId, Knowable, WorkspacePart, WorkspaceSupport};

use super::ask;
use super::availability;
use super::catalogs::{self, Catalogs};
use super::commands::{AgentCommands, BuiltIn, FromFile};
use super::live::{LaunchedWith, LiveConversations, RecordReader};
use super::local::{LocalModelGiven, RecordedModel};
use super::rules::Rule;
use super::shipped_skills;
use super::workspace::{PortableLayer, launch_instructions};
use super::{
    AgentBackend, AgentInput, AgentToolServer, AgentTools, Composition, ConfigSource, Conversation,
    Delivery, EventFormat, ExecutableFixes, ExecutableSetup, HistorySource, HookBinding,
    HookCommand, HookStatus, Launch, LaunchFolder, LaunchRequest, LaunchSpec, Permissions,
    PictureInput, PortableDelivery, PromptKeys, Registration, ResumeRequest, Resumer, SignIn,
    SignInCheck, StatusOrigin, TestedVersions, ToolRule, ToolSupport, Transcript, Version,
    WhereaboutsRead,
};
use crate::agent_config::EffectiveInput;
use crate::agent_tools::DirectAccess;
use crate::platform::command_shell::ShellFamily;
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, FileIdentity, Program, ProgramLauncher, batch};
use crate::session::{ReportState, ReportedStatus};
use crate::{Error, Result};

/// The backend's id.
pub const ID: &str = "pi";

/// The versions this backend was tested against: 1.11.0, the first whose file
/// tools take a path as it is written, through 1.12.0, which the proof was
/// recorded on.
pub const TESTED_VERSIONS: TestedVersions = TestedVersions {
    min: Version(1, 11, 0),
    below: Version(1, 13, 0),
};

/// Moves Pi's folder for a test and a `pnpm dev --drive` window. The fake
/// refuses to start without it, so nothing it writes lands in the real one,
/// and a real launch never sets it.
pub const AGENT_DIR_ENV: &str = "FLOTI_PI_AGENT_DIR";

/// Pi's own variable for its folder.
const PI_AGENT_DIR: &str = "PI_CODING_AGENT_DIR";

/// Pi's own variable for the folder it keeps its conversations in.
const PI_SESSION_DIR: &str = "PI_CODING_AGENT_SESSION_DIR";

/// Has Pi report its status with OSC 7501 without asking the terminal first
/// whether it takes the reports.
const REPORT_ENV: (&str, &str) = ("PI_PROGRAM_STATUS", "1");

/// What Pi's report says first of a `/compact` that came to nothing.
const COMPACT_FAILED: &str = "Compaction failed: ";

/// The composed instructions, in the launch folder.
pub const INSTRUCTIONS_FILE: &str = "instructions.md";

/// What a person adds to Pi's instructions, in a project's `.pi` or in Pi's
/// folder.
const APPEND_FILE: &str = "APPEND_SYSTEM.md";

/// What answers the dialog of Floti's extension, the same for every tool: Yes
/// is over No and highlighted, so Enter allows the one call, and Escape
/// denies it. The dialog takes keys from the moment Pi says that it waits,
/// whatever was typed before.
const PROMPT_KEYS: PromptKeys = PromptKeys {
    allow_once: b"\r",
    deny: b"\x1b",
    tools: &["*"],
    drawn_within: Duration::ZERO,
    held_after_input: Duration::ZERO,
};

/// How long to wait between the end of a paste and the submit key: a chosen
/// default, as Claude Code's is.
pub const INPUT_PAUSE: Duration = Duration::from_millis(250);

/// How long its reports may take to show the turn a submit key began: a
/// chosen default.
pub const TURN_SHOWS_WITHIN: Duration = Duration::from_secs(2);

/// What a person does to sign Pi in.
const SIGN_IN_COMMAND: &str = "pi, then /login";

/// Where Pi is and where it keeps its state.
#[derive(Debug, Clone)]
pub struct PiSettings {
    /// `pi`, by path or by name on `PATH`.
    pub program: OsString,
    /// The user's home folder.
    pub home: PathBuf,
    /// Its folder: `PI_CODING_AGENT_DIR`, or `~/.pi/agent`.
    pub agent_dir: PathBuf,
    /// Where the installer at pi.dev keeps a Node of its own on Windows.
    pub node_dir: Option<PathBuf>,
    /// What every run of Pi is given: its own variables that the user set.
    pub env: Vec<(OsString, OsString)>,
    /// Folders `program`, when it is a bare name, is looked for in before
    /// `PATH`.
    pub search_first: Vec<PathBuf>,
    /// The `PATH` the user's environment gives, which a bare `program` is
    /// looked for on after `search_first`; `None` looks on none.
    pub path: Option<OsString>,
    /// How long one question put to Pi may take: [`ask::ASK_WITHIN`].
    pub ask_within: Duration,
}

impl PiSettings {
    /// `pi` in the user's program folders or on `PATH`, with the folder the
    /// user's environment gives it, or [`AGENT_DIR_ENV`] where a test or a
    /// `--drive` window names one. `None` without a home folder.
    pub fn from_env(env: &UserEnv) -> Option<Self> {
        let home = env.home.as_ref()?;
        let mut given = Vec::new();
        let agent_dir = if let Some(dir) = env.absolute_var(AGENT_DIR_ENV) {
            given = Self::moved_to(&dir);
            dir
        } else if let Some((value, dir)) = folder_named(env, home, PI_AGENT_DIR) {
            given.push((PI_AGENT_DIR.into(), value));
            dir
        } else {
            home.join(".pi").join("agent")
        };
        if let Some((value, _)) = folder_named(env, home, PI_SESSION_DIR) {
            given.push((PI_SESSION_DIR.into(), value));
        }
        Some(Self {
            program: "pi".into(),
            home: home.clone(),
            agent_dir,
            node_dir: env
                .var_any_case("LOCALAPPDATA")
                .map(|data| Path::new(data).join("pi-node").join("current")),
            env: given,
            search_first: launcher::Native.user_bin_folders(home),
            path: env.var_any_case("PATH").cloned(),
            ask_within: ask::ASK_WITHIN,
        })
    }

    /// The variables that have the fake keep its state in `agent_dir`.
    pub fn moved_to(agent_dir: &Path) -> Vec<(OsString, OsString)> {
        [AGENT_DIR_ENV, PI_AGENT_DIR]
            .map(|name| (name.into(), agent_dir.as_os_str().to_owned()))
            .to_vec()
    }
}

/// The variable `name` as the user set it, and the folder Pi takes it for: an
/// absolute path, or one from `~`.
fn folder_named(env: &UserEnv, home: &Path, name: &str) -> Option<(OsString, PathBuf)> {
    let value = env.var(name)?;
    let folder = in_home(home, Path::new(value));
    folder.is_absolute().then(|| (value.clone(), folder))
}

/// `path` with a `~` before it as the folder `home`.
fn in_home(home: &Path, path: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) if rest.as_os_str().is_empty() => home.to_path_buf(),
        Ok(rest) => home.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

/// The Pi backend.
pub struct PiBackend {
    id: BackendId,
    settings: PiSettings,
    /// The executable the user chose in setup, run in place of the one
    /// `settings` name.
    chosen: RwLock<Option<PathBuf>>,
    /// The list of models and the version of the executable launched last,
    /// for the file it runs.
    catalogs: Arc<Catalogs<models::Catalog>>,
    /// Pi's files as the list was last read beside them.
    files: Mutex<Option<(models::Stamp, models::Files)>>,
    sessions: history::Sessions,
}

impl PiBackend {
    pub fn new(settings: PiSettings) -> Self {
        Self {
            id: BackendId::new(ID),
            catalogs: Catalogs::new(settings.ask_within, catalogs::RETRY_AFTER),
            sessions: history::Sessions::new(&settings),
            settings,
            chosen: RwLock::new(None),
            files: Mutex::new(None),
        }
    }

    pub fn settings(&self) -> &PiSettings {
        &self.settings
    }

    /// The executable the user chose in setup, there or not.
    fn chosen(&self) -> Option<PathBuf> {
        self.chosen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The executable a launch runs, as availability names it
    /// ([`availability::executable_of`]). `None` when the chosen one has gone
    /// or there is none, and nothing is run to ask it anything.
    fn executable_found(&self) -> Option<PathBuf> {
        let chosen = self.chosen();
        let chosen = chosen.as_deref().map(Path::to_string_lossy);
        availability::executable_of(self, chosen.as_deref())
            .0
            .map(|(path, _)| path)
    }

    /// The executable launched now: the one found, else a chosen one that has
    /// gone, for the OS to refuse rather than run another in its place, else
    /// the bare name.
    fn executable_now(&self) -> OsString {
        self.executable_found()
            .or_else(|| self.chosen())
            .map_or_else(|| self.settings.program.clone(), PathBuf::into_os_string)
    }

    /// The install of pi.dev's that `executable` starts, where it is one.
    fn managed(&self, executable: &Path) -> Option<managed::Managed> {
        let folder = |of: &Path| of.join(managed::FOLDER);
        let roots = [
            folder(&self.settings.agent_dir),
            folder(&self.settings.home.join(".pi").join("agent")),
        ];
        managed::Managed::started_by(executable, &roots)
    }

    /// What `executable` runs, as it is on disk now.
    fn identity(&self, executable: &Path) -> Option<FileIdentity> {
        match self.managed(executable) {
            Some(managed) => FileIdentity::of(&managed.script),
            None => FileIdentity::of(executable),
        }
    }

    /// Pi with `args`, as the OS has to start it.
    ///
    /// # Errors
    ///
    /// The sentence saying why an argument would not reach it whole.
    fn program(&self, args: &[OsString]) -> Result<Program> {
        let executable = self.executable_now();
        if let Some(managed) = self.managed(Path::new(&executable)) {
            let node = OsString::from("node.exe");
            let own = self.settings.node_dir.as_ref().map(|dir| dir.join(&node));
            let node = own
                .filter(|own| own.is_file())
                .or_else(|| launcher::Native.find(&node));
            if let Some(node) = node {
                return Ok(Program {
                    program: node.into_os_string(),
                    args: std::iter::once(managed.script.into_os_string())
                        .chain(args.iter().cloned())
                        .collect(),
                    env: vec![(managed::ROOT_ENV.into(), managed.root.into_os_string())],
                });
            }
        }
        let program = launcher::Native.resolve(&executable, args);
        if program.runs_through_batch() && args.iter().any(|arg| batch::changes(arg)) {
            return Err(Error::Refused(format!(
                "Windows would cut or change this prompt on its way to Pi, because {} is a batch file Floti does not know. Start the session without a prompt and send it there, or install Pi with npm.",
                Path::new(&executable).display()
            )));
        }
        Ok(program)
    }

    /// Reads Pi's files again where one has changed, and has the list of
    /// `executable` read again with them. A change while the list is being
    /// read is left for the next look, as that read may have begun before it.
    fn look_at_files(&self, executable: &OsString) {
        let stamp = models::Stamp::of(&self.settings.agent_dir);
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        if files.as_ref().is_some_and(|(kept, _)| *kept == stamp) {
            return;
        }
        if self.catalogs.outdate(executable) {
            *files = Some((stamp, models::Files::read(&self.settings.agent_dir)));
        }
    }

    /// What a launcher offers of `catalog`.
    fn choices(&self, catalog: models::Catalog) -> models::Choices {
        let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        match files.as_ref() {
            Some((_, files)) => models::Choices::new(catalog, files),
            None => models::Choices::new(catalog, &models::Files::default()),
        }
    }

    /// Its list of models, waiting for it to be read; `None` with no Pi to
    /// ask, or one that gave no list.
    fn listed(&self) -> Option<models::Catalog> {
        let executable = self.executable_found()?;
        let identity = self.identity(&executable);
        let executable = executable.into_os_string();
        // A list in flight is waited for first, so that a file changed since
        // it began has it read again.
        self.catalogs.wait(&executable, self.settings.ask_within);
        self.look_at_files(&executable);
        self.catalogs
            .read(&executable, identity, self.settings.env.clone())
    }

    /// [`Self::listed`], as a launcher offers it.
    fn choices_now(&self) -> Option<models::Choices> {
        self.listed().map(|catalog| self.choices(catalog))
    }

    /// What a launcher is offered as far as the list has been read, without
    /// waiting; a read is started where one is due.
    fn choices_known(&self) -> Option<models::Choices> {
        let executable = self.executable_found()?;
        let identity = self.identity(&executable);
        let executable = executable.into_os_string();
        self.look_at_files(&executable);
        self.catalogs
            .read_ahead(&executable, identity, self.settings.env.clone());
        self.catalogs
            .known(&executable)
            .map(|catalog| self.choices(catalog))
    }

    /// Why a launch of `model` cannot be given `effort`, or `None` when it
    /// can: the model's own levels, or with no model named those of every
    /// model Pi lists.
    fn effort_refused(&self, model: Option<&str>, effort: &EffortLevel) -> Option<String> {
        let takes = match model {
            Some(model) => self.efforts_of(model),
            None => self.efforts_for_start(),
        };
        catalogs::refusal(self.name(), model, effort, &takes)
    }

    /// The files whose text a launch adds to Pi's instructions: with
    /// `composed`, the `APPEND_SYSTEM.md` Pi would otherwise have looked for
    /// itself, and then that; none without it.
    fn appended(&self, cwd: &Path, composed: Option<PathBuf>) -> Vec<PathBuf> {
        let Some(composed) = composed else {
            return Vec::new();
        };
        [
            cwd.join(".pi").join(APPEND_FILE),
            self.settings.agent_dir.join(APPEND_FILE),
        ]
        .into_iter()
        .find(|file| file.is_file())
        .into_iter()
        .chain([composed])
        .collect()
    }

    /// The local models a launch of `model` gives Pi, and the way to them, or
    /// `None` where it gives none: Pi has none of its own by that provider's
    /// name but where the user added it, which stays theirs.
    fn local_models_given<'a>(
        &self,
        composition: &'a Composition,
        model: Option<&str>,
    ) -> Option<(&'a DirectAccess, &'a [LocalModelGiven])> {
        let access = composition.local_models.as_ref()?;
        let list = composition.local_model_list.as_deref()?;
        let is_theirs = |name: &String| local_model_id(name).is_some();
        let is_on_one = model.is_some_and(|model| local_model_id(model).is_some());
        (!list.is_empty() && (is_on_one || !self.models().iter().any(is_theirs)))
            .then_some((access, list))
    }

    /// Composes one launch in `cwd`, of the conversation `reopened` or of a
    /// new one.
    fn compose(
        &self,
        cwd: &Path,
        reopened: Option<&str>,
        prompt: Option<&str>,
        composition: &Composition,
        folder: &LaunchFolder,
    ) -> Result<Launch> {
        let mut warnings = Vec::new();
        let model = composition
            .model
            .as_deref()
            .map(str::trim)
            .filter(|model| !model.is_empty());
        let local = self.local_models_given(composition, model);
        let on_local = model.and_then(local_model_id).and_then(|id| {
            let (_, list) = local?;
            list.iter().find(|given| given.id == id)
        });
        let effort = match (&composition.effort, on_local) {
            (Some(asked), Some(given)) => extension::thinking_of(given).nearest(asked, "off"),
            (Some(asked), None) => {
                if let Some(refused) = self.effort_refused(model, asked) {
                    return Err(Error::Refused(refused));
                }
                Some(asked.clone())
            }
            (None, _) => None,
        };
        self.check_rules(&composition.tool_lists())?;
        let overlays = existing(&composition.overlays, |path| {
            warnings.push(format!(
                "Project skipped: {} is not there any more.",
                path.display()
            ));
        });
        let shipped = shipped_skills::write(folder, composition)?;
        let layer = PortableLayer::read(&overlays, cwd)
            .reading_first_only()
            .with_shipped(shipped.as_ref());
        let instructions = launch_instructions(self, &layer, composition);
        let written = instructions
            .as_deref()
            .map(|text| folder.write(INSTRUCTIONS_FILE, text))
            .transpose()?;
        let skills: Vec<PathBuf> = layer
            .overlays
            .iter()
            .filter_map(|overlay| overlay.project.shared_skills.clone())
            .chain(
                shipped
                    .is_some()
                    .then(|| folder.path().join(shipped_skills::artifacts_folder())),
            )
            .collect();
        // Pi takes a file that is not there for a new conversation, without a
        // word, so it is looked for first.
        let record = reopened
            .map(|conversation| self.sessions.record(conversation))
            .transpose()?
            .flatten();
        if reopened.is_some() && record.is_none() {
            warnings.push("Pi has nothing kept of this conversation, so it starts empty.".into());
        }
        let conversation = reopened.map_or_else(super::new_conversation_id, str::to_owned);
        let args = argv(&Argv {
            conversation: match &record {
                Some(file) => ConversationArg::File(file),
                None => ConversationArg::Id(&conversation),
            },
            extension: &extension::write(folder.path())?,
            extensions: &packages::not_loaded(
                &composition.pi.extensions,
                &self.settings.agent_dir,
                cwd,
            ),
            options: &composition.pi,
            appended: &self.appended(cwd, written),
            skills: &skills,
            model,
            effort: effort.as_ref(),
            prompt,
        });
        let program = self.program(&args)?;
        let mut env = self.settings.env.clone();
        env.push((REPORT_ENV.0.into(), REPORT_ENV.1.into()));
        env.extend(extension::env(
            composition.permission_mode,
            composition.unattended,
            &composition.agent_tools,
        ));
        if let Some((access, models)) = local {
            env.extend(extension::local_env(access, models));
        }
        env.extend(program.env);
        Ok(Launch {
            spec: LaunchSpec {
                program: program.program,
                args: program.args,
                cwd: cwd.to_path_buf(),
                env,
                conversation_id: Some(conversation),
                launch_folder: Some(folder.path().to_path_buf()),
            },
            overlays: super::workspace::project_names(&overlays),
            composed_instructions: instructions.is_some(),
            warnings,
            not_taken: layer.not_taken(&self.workspace()),
        })
    }
}

/// How a command line names the conversation.
#[derive(Clone, Copy)]
enum ConversationArg<'a> {
    /// By the id Floti gives it.
    Id(&'a str),
    /// By the file it is kept in.
    File(&'a Path),
}

/// What one launch's command line is made of.
struct Argv<'a> {
    conversation: ConversationArg<'a>,
    extension: &'a Path,
    /// The profile's and the role's, without those Pi loads itself.
    extensions: &'a [String],
    options: &'a PiOptions,
    appended: &'a [PathBuf],
    skills: &'a [PathBuf],
    model: Option<&'a str>,
    effort: Option<&'a EffortLevel>,
    prompt: Option<&'a str>,
}

/// Pi's arguments. The prompt comes last, behind `--`, so that one beginning
/// with a dash is no option. Pi takes one beginning with `@` for a file even
/// there, so a space goes before it.
///
/// Floti's extension comes after those of a profile or a role: Pi runs them in
/// this order, and one may change a call, which Floti's rules then judge as it
/// will run.
fn argv(launch: &Argv) -> Vec<OsString> {
    let mut args: Vec<OsString> = match launch.conversation {
        ConversationArg::Id(id) => vec!["--session-id".into(), id.into()],
        ConversationArg::File(file) => vec!["--session".into(), file.into()],
    };
    for extension in launch.extensions {
        args.extend(["-e".into(), extension.into()]);
    }
    let mut each = |flag: &str, paths: &[PathBuf]| {
        for path in paths {
            args.extend([flag.into(), path.clone().into_os_string()]);
        }
    };
    each("-e", &[launch.extension.to_path_buf()]);
    each("--append-system-prompt", launch.appended);
    each("--skill", launch.skills);
    // Signed names alone: Pi takes a plain list for all the tools there are,
    // and drops Floti's own.
    for (flag, list) in [
        ("--tools", &launch.options.tools),
        ("--models", &launch.options.models),
    ] {
        if !list.is_empty() {
            args.extend([flag.into(), list.join(",").into()]);
        }
    }
    if let Some(model) = launch.model {
        args.extend(["--model".into(), model.into()]);
    }
    if let Some(effort) = launch.effort {
        args.extend(["--thinking".into(), effort.as_str().into()]);
    }
    if let Some(prompt) = launch.prompt.filter(|prompt| !prompt.trim().is_empty()) {
        let space = if prompt.starts_with('@') { " " } else { "" };
        args.extend(["--".into(), format!("{space}{prompt}").into()]);
    }
    args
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

/// How Pi takes a workspace: it reads `AGENTS.md`, or `CLAUDE.md` where a
/// folder has none, and the portable skills. What it keeps in a project is
/// `AGENTS.md`, the shared `.agents/` folder and its own `.pi/`, whose parts
/// a project page names.
pub fn workspace_support() -> WorkspaceSupport {
    WorkspaceSupport::taking(
        ["AGENTS.md", "CLAUDE.md"],
        [WorkspacePart::Instructions, WorkspacePart::Skills],
    )
    .keeping([
        "AGENTS.md",
        ".agents/",
        ".pi/",
        ".pi/settings.json",
        ".pi/mcp.json",
        ".pi/SYSTEM.md",
        ".pi/APPEND_SYSTEM.md",
        ".pi/extensions/",
        ".pi/skills/",
        ".pi/prompts/",
        ".pi/themes/",
    ])
}

impl AgentBackend for PiBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Pi"
    }

    fn launch(&self, request: &LaunchRequest, folder: &LaunchFolder) -> Result<Launch> {
        self.compose(
            &request.folder,
            None,
            request.prompt.as_deref(),
            &request.composition,
            folder,
        )
    }

    /// Its own OSC 7501 reports, with the hook naming its conversation and
    /// process.
    fn status_origin(&self) -> StatusOrigin {
        StatusOrigin::OwnReports
    }

    /// A `/compact` that Pi refuses, as with too little said, or that fails
    /// changes nothing, so the session is at rest as it was. One of Pi's own in
    /// a turn ends the turn, and says so in other words.
    fn read_status_report(
        &self,
        mut report: ReportedStatus,
        _hook: Option<&HookStatus>,
    ) -> ReportedStatus {
        let said = &mut report.report;
        if said.state == ReportState::Error && said.message.starts_with(COMPACT_FAILED) {
            said.state = ReportState::Idle;
            said.message.clear();
        }
        report
    }

    /// Pi keeps an MCP call open in its turn, and each progress notification
    /// starts its time limit again. A command in its shell that finishes wakes
    /// nothing.
    fn tool_support(&self) -> ToolSupport {
        ToolSupport {
            backgrounds_long_calls: false,
            keeps_long_calls: true,
            background_command_wakes: false,
            mcp_tasks: false,
            mcp_tools: true,
        }
    }

    fn hook(&self) -> Option<&dyn HookBinding> {
        Some(self)
    }

    fn agent_tools(&self) -> Option<&dyn AgentTools> {
        Some(self)
    }

    fn permissions(&self) -> Option<&dyn Permissions> {
        Some(self)
    }

    fn as_pi(&self) -> Option<&PiBackend> {
        Some(self)
    }

    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        Some(self)
    }

    fn sign_in(&self) -> Option<&dyn SignInCheck> {
        Some(self)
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

    fn commands(&self) -> Option<&dyn AgentCommands> {
        Some(self)
    }

    /// The models Pi lists, in its order, as far as the list has been read:
    /// none until it has.
    fn models(&self) -> Vec<String> {
        self.choices_known()
            .map(|choices| choices.names())
            .unwrap_or_default()
    }

    /// Each model's provider, as Pi's list names it.
    fn model_providers(&self) -> Vec<(String, String)> {
        self.choices_known()
            .map(|choices| choices.providers())
            .unwrap_or_default()
    }

    /// The models the user picked to switch between (`enabledModels` in Pi's
    /// settings), in their order.
    fn favorite_models(&self) -> Vec<String> {
        self.choices_known()
            .map(|choices| choices.favorites())
            .unwrap_or_default()
    }

    /// The levels some model takes, as far as the list has been read; every
    /// level until it has, or with no list to read, and Pi decides.
    fn efforts(&self) -> Vec<EffortLevel> {
        self.choices_known()
            .map_or_else(models::every_level, |choices| choices.efforts())
    }

    fn model_efforts(&self) -> Vec<(String, Vec<EffortLevel>)> {
        self.choices_known()
            .map(|choices| choices.model_efforts())
            .unwrap_or_default()
    }

    fn local_models(&self) -> bool {
        true
    }

    fn recorded_model(&self, conversation_id: &str) -> Option<RecordedModel> {
        let (provider, model) = self.sessions.last_model(conversation_id)?;
        let name = format!("{provider}/{model}");
        Some(match local_model_id(&name) {
            Some(id) if !self.models().contains(&name) => RecordedModel::Local(id.to_owned()),
            _ => RecordedModel::Own,
        })
    }

    /// The model's own levels, waiting for the list to be read; every level
    /// for a model that is not on it, which Pi may still know.
    fn efforts_of(&self, model: &str) -> Vec<EffortLevel> {
        self.choices_now()
            .and_then(|choices| choices.efforts_of(model))
            .unwrap_or_else(models::every_level)
    }

    fn efforts_for_start(&self) -> Vec<EffortLevel> {
        self.choices_now()
            .map_or_else(models::every_level, |choices| choices.efforts())
    }

    fn read_choices_ahead(&self) {
        let _ = self.choices_known();
    }

    fn choices_read_within(&self, within: Duration) {
        if let Some(executable) = self.executable_found() {
            self.catalogs.wait(&executable.into_os_string(), within);
        }
    }

    /// The keys and sign-ins of its providers, and of the MCP servers the
    /// user signed in to.
    fn credential_paths(&self) -> Vec<PathBuf> {
        ["auth.json", "mcp-auth.json"]
            .map(|name| self.settings.agent_dir.join(name))
            .to_vec()
    }

    fn tested_range(&self) -> Option<TestedVersions> {
        Some(TESTED_VERSIONS)
    }

    /// The composed instructions are a file of the launch folder, and the
    /// skills folders of their own.
    fn portable(&self) -> Option<PortableDelivery> {
        Some(PortableDelivery {
            instructions: Delivery::Folder,
            skills: Delivery::Folder,
        })
    }

    /// A bracketed paste, submitted by Enter (CR) after [`INPUT_PAUSE`], and
    /// stopped by Escape. Enter during a turn steers it: the message joins the
    /// turn after the current response and its tool calls. Escape puts what was
    /// entered during the turn, and not taken yet, back into Pi's editor, where
    /// the next text joins it, and it is left to the person there. Ctrl+C would clear it, and quits Pi when
    /// pressed twice in half a second, so it is never sent. A picture is a
    /// path in the message, which Pi opens with its `read` tool.
    fn input(&self) -> Option<AgentInput> {
        Some(
            AgentInput::bracketed(b"\r", Some(b"\x1b"), INPUT_PAUSE, TURN_SHOWS_WITHIN)
                .during_a_turn(b"\r", None)
                .with_commands('/')
                .taking_pictures(PictureInput::Named)
                .answering(Some(&PROMPT_KEYS)),
        )
    }

    fn workspace(&self) -> WorkspaceSupport {
        workspace_support()
    }

    fn config(&self) -> Option<&dyn ConfigSource> {
        Some(self)
    }

    fn use_whereabouts(&self, read: Arc<WhereaboutsRead>) {
        self.sessions.use_whereabouts(read);
    }
}

/// Pi's own config, read here and never written ([`config`]).
impl ConfigSource for PiBackend {
    fn config_files(&self, project: Option<&Path>) -> Result<Vec<ConfigFile>> {
        config::config_files(&self.settings.agent_dir, project, &self.credential_paths())
    }

    fn agent_config(&self) -> Option<crate::agent_config::AgentConfig> {
        Some(self.own_config())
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

    fn kept_out_of_project(&self, rel_path: &str) -> Option<&'static str> {
        config::kept_out_of_project(rel_path)
    }
}

impl Resumer for PiBackend {
    fn resume(&self, request: &ResumeRequest, folder: &LaunchFolder) -> Result<Launch> {
        self.compose(
            &request.folder,
            Some(&request.conversation_id),
            request.prompt.as_deref(),
            &request.composition,
            folder,
        )
    }

    fn command(&self) -> &'static str {
        "pi --session"
    }
}

impl HistorySource for PiBackend {
    fn conversations(&self) -> Result<Vec<Conversation>> {
        self.sessions.conversations()
    }

    fn transcript(&self, conversation_id: &str) -> Result<Option<Transcript>> {
        self.sessions.transcript(conversation_id)
    }

    fn holds(&self, conversation_id: &str) -> Result<bool> {
        Ok(!self.sessions.records(conversation_id)?.is_empty())
    }

    /// `/tree` goes back to an earlier message.
    fn branches(&self) -> bool {
        true
    }

    fn transcripts_dir(&self) -> Option<PathBuf> {
        Some(self.sessions.root())
    }
}

impl LiveConversations for PiBackend {
    fn root(&self) -> PathBuf {
        self.sessions.root()
    }

    fn records(&self, conversation_id: &str) -> Result<Vec<PathBuf>> {
        self.sessions.records(conversation_id)
    }

    fn reader(&self, conversation_id: &str, file: &Path) -> Box<dyn RecordReader> {
        Box::new(live::Reader::new(conversation_id, file))
    }

    fn counted(
        &self,
        using: ModelUse,
        _version: Option<&str>,
        launched: &LaunchedWith,
    ) -> ModelUse {
        live::counted(using, launched)
    }

    fn counted_from(&self, launched: &LaunchedWith) -> Option<PathBuf> {
        launched.folder.as_deref().map(note::file_in)
    }
}

impl AgentCommands for PiBackend {
    fn built_in(&self) -> &'static [BuiltIn] {
        commands::BUILT_IN
    }

    fn given(&self, launched: &LaunchedWith) -> Option<Vec<SessionCommand>> {
        Some(commands::given(&self.settings, launched))
    }

    fn typed(&self, _: FromFile, _: &EffectiveEntry) -> Option<String> {
        None
    }

    fn folders(&self, _: &EffectiveInput) -> Vec<PathBuf> {
        Vec::new()
    }
}

/// `floti hook pi`, which the extension runs: its program is named in the
/// environment, and nothing is added to the command line.
impl HookBinding for PiBackend {
    fn format(&self) -> &'static dyn EventFormat {
        &hook::PiFormat
    }

    fn give(&self, hook: &HookCommand, _folder: &LaunchFolder) -> Result<Registration> {
        Ok(Registration {
            args: Vec::new(),
            env: vec![extension::hook_env(hook)],
        })
    }
}

/// Whether Pi lists a model: it lists those of the providers that are set up,
/// by a sign-in, a key or a server of the user's own. Where it lists none, as
/// with a `models.json` it ignores, it is asked after its providers. With none
/// of those either Floti cannot tell, as an extension may bring its own.
impl SignInCheck for PiBackend {
    fn signed_in(&self) -> SignIn {
        let (signed_in, signal) = match self.listed() {
            Some(list) if !list.models.is_empty() => {
                (Knowable::Known(true), "pi --list-models lists its models")
            }
            Some(_)
                if self
                    .providers(None)
                    .iter()
                    .any(|one| one.signed_in == Some(true)) =>
            {
                (
                    Knowable::Known(true),
                    "pi auth check says a provider is ready",
                )
            }
            Some(_) => (
                Knowable::Unknown,
                "Pi has no provider set up. Run pi in a terminal, then /login.",
            ),
            None => (Knowable::Unknown, "pi --list-models gave no list"),
        };
        SignIn {
            signed_in,
            signal: signal.to_owned(),
        }
    }

    fn sign_in_command(&self) -> &str {
        SIGN_IN_COMMAND
    }
}

impl AgentTools for PiBackend {
    /// The families in the environment, where the extension reads them: what
    /// a launch is given beside its mode.
    fn register(
        &self,
        servers: &[AgentToolServer],
        _folder: &LaunchFolder,
    ) -> Result<Registration> {
        Ok(Registration {
            args: Vec::new(),
            env: extension::families_env(servers),
        })
    }

    /// Floti's own grammar, which the hook decides by.
    fn tool_rule(&self, server: &str, tool: &str) -> String {
        format!("tool({server}/{tool})")
    }

    fn command_rule(&self, command: &str) -> String {
        format!("command({command} *)")
    }
}

impl Permissions for PiBackend {
    /// None: its modes are Floti's, and the hook answers by them.
    fn arguments(&self, _mode: PermissionMode) -> Vec<OsString> {
        Vec::new()
    }

    /// Every mode but Auto, which Pi has nothing to judge by, and every rule
    /// Floti's grammar reads.
    fn can_enforce(&self, rule: &ToolRule) -> bool {
        match rule {
            ToolRule::PermissionMode(mode) => *mode != PermissionMode::Auto,
            ToolRule::AllowedTool(tool) | ToolRule::DisallowedTool(tool) => {
                Rule::parse(tool).is_ok()
            }
        }
    }
}

/// `pi` as setup finds it: a bare name in the user's program folders first,
/// then on `PATH`; a path where it names one.
impl ExecutableSetup for PiBackend {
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

    /// Kept while the file it runs is unchanged, beside its list of models, so
    /// a list kept for another version is not served after this one was seen.
    fn version(&self, chosen: Option<&Path>) -> Option<String> {
        let executable = chosen
            .map(Path::to_path_buf)
            .or_else(|| self.executable_found())?;
        let identity = self.identity(&executable);
        self.catalogs
            .version(&executable.into_os_string(), identity, &self.settings.env)
    }

    fn version_command(&self) -> &str {
        "pi --version"
    }

    fn use_executable(&self, chosen: Option<PathBuf>) {
        *self.chosen.write().unwrap_or_else(PoisonError::into_inner) = chosen;
    }

    fn config_dir(&self) -> Option<PathBuf> {
        Some(self.settings.agent_dir.clone())
    }

    /// npm's global install, in either kind of shell, and Pi's own updater.
    fn fixes(&self, _shell: ShellFamily) -> ExecutableFixes {
        let install = "npm install -g --ignore-scripts @earendil-works/pi-coding-agent";
        ExecutableFixes {
            program: "pi".to_owned(),
            looked_in: self.settings.search_first.clone(),
            install: install.to_owned(),
            update: "pi update".to_owned(),
            downgrade: format!("{install}@{}", TESTED_VERSIONS.min),
            newer: None,
        }
    }
}

#[cfg(test)]
mod tests;
