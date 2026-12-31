//! OpenCode (`opencode`), from the proof recorded against version 2.7.0. Only
//! version 2 is run: version 1 has the same command and no way to be given
//! Floti's rules.
//!
//! Everything Floti gives a launch is in its environment or in its launch
//! folder, and nothing is written in OpenCode's folders or the repository:
//!
//! - `OPENCODE_CONFIG_CONTENT` is a config laid over the user's own. It names
//!   Floti's plugin ([`plugin`]), asks before every action, which holds should
//!   the plugin not load, and runs none of the user's automations, which any
//!   OpenCode would otherwise run when they are due.
//! - `OPENCODE_CONFIG` names a file with the local models, however many. OpenCode
//!   reads that file beside every config of the user's, and one the user has
//!   named there stays: then the config above has as many models as fit.
//! - `OPENCODE_CLI_CONFIG_CONTENT` is the same for its screen: no tabs, and a
//!   second key that stops a turn, as two Escapes in one write do nothing.
//!
//! The session is Floti's to name (`--session`), and the plugin makes it.
//! OpenCode's background service, which any plain `opencode` starts, takes up
//! turns that were cut off or that run elsewhere; the plugin's mark on the
//! session keeps it from doing so, and is written again at each launch, as the
//! service closes a marked session whose turn it found.
//!
//! OpenCode's screen picks a model for each message it sends, and at first not
//! always the configured one, so the plugin sets the model and the effort as
//! the message comes in.
//!
//! Without the plugin a session has none of Floti's rules, so no message goes
//! out before the plugin has said that the session is ready
//! ([`note::readiness`]): the host types the first one then, in a new session
//! and a reopened one alike, and ends a session where the plugin says nothing.
//!
//! The first start of version 2 converts version 1's conversations. Floti asks
//! a program nothing but its version until there is nothing left to convert
//! ([`OpenCodeBackend::may_ask`]), and its models ([`models`]) not before a
//! client looks at them. They are read again at a look after a sign-in or a
//! config may have changed, and once OpenCode's own sign-in, opened for the
//! user in a terminal, has ended.
//!
//! Its conversations are in its database, which Floti does not open: a running
//! session's is in a file the plugin writes in the launch folder, and a past
//! one is asked of OpenCode's own server ([`history`]). Both are one shape
//! ([`record`]).

mod commands;
mod config;
mod history;
pub mod hook;
mod local;
mod models;
mod note;
pub mod plugin;
mod record;
mod server;
mod shim;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::Duration;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::{EffortLevel, ModelUse};
use floti_protocol::channels::workspace::{ConfigFile, EffectiveView};
use floti_protocol::{BackendId, Knowable, WorkspacePart, WorkspaceSupport};
use serde_json::json;

use super::ask;
use super::availability;
use super::catalogs::{self, Catalogs, Listing};
use super::commands::AgentCommands;
use super::hook::{EventFormat, HookCommand};
use super::kept_version::KeptVersion;
use super::live::{LaunchedWith, LiveConversations, RecordReader};
use super::rules::Rule;
use super::shipped_skills;
use super::workspace::{self, PortableLayer, launch_instructions};
use super::{
    AgentBackend, AgentInput, AgentToolServer, AgentTools, Composition, ConfigSource, Conversation,
    Delivery, ExecutableFixes, ExecutableSetup, HistorySource, HookBinding, Launch, LaunchFolder,
    LaunchRequest, LaunchSpec, Permissions, PictureInput, PortableDelivery, PromptKeys,
    ProviderSignIn, Readiness, Registration, ResumeRequest, Resumer, SignIn, SignInCheck,
    SignInCommand, StatusOrigin, TestedVersions, TooOld, ToolRule, ToolSupport, Transcript,
    Version, WhereaboutsRead,
};
use crate::agent::local::{LOCAL_KEY_ENV, RecordedModel};
use crate::agent_cli::TOKEN_VAR;
use crate::agent_config::EffectiveInput;
use crate::platform::command_shell::{self, CommandShell, ShellFamily};
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, FileIdentity, ProgramLauncher};
use crate::{Error, Result};

/// The backend's id.
pub const ID: &str = "opencode";

/// The composed instructions, in the launch folder.
pub const INSTRUCTIONS_FILE: &str = "instructions.md";

/// The versions this backend was tested against. Nothing older is run.
pub const TESTED_VERSIONS: TestedVersions = TestedVersions {
    min: Version(2, 7, 0),
    below: Version(2, 8, 0),
};

/// Moves OpenCode's folders for a test and a `pnpm dev --drive` window. The
/// fake refuses to start without it, so nothing it writes lands in the real
/// ones, and a real launch never sets it.
pub const DIR_ENV: &str = "FLOTI_OPENCODE_DIR";

/// The config of one launch, laid over the user's own.
pub const CONFIG_ENV: &str = "OPENCODE_CONFIG_CONTENT";

/// One config file more, read after the user's own and before a project's
/// (`packages/core/src/config.ts` of 2.7.0).
pub const CONFIG_FILE_ENV: &str = "OPENCODE_CONFIG";

/// The same for OpenCode's screen.
pub const SCREEN_CONFIG_ENV: &str = "OPENCODE_CLI_CONFIG_CONTENT";

/// OpenCode's own variable for its database.
const DATABASE_ENV: &str = "OPENCODE_DB";

/// The variables that move OpenCode's folders, which are the user's and which
/// every run of it has.
const FOLDER_ENVS: [&str; 7] = [
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    DATABASE_ENV,
    CONFIG_FILE_ENV,
    "OPENCODE_CONFIG_DIR",
];

/// The most of a config in a variable, in bytes: Windows takes 32,767 letters
/// for one variable and Linux 128 KiB, the name of it included.
const CONFIG_MOST: usize = 32_000;

/// The key that stops a turn when it is pressed twice, beside Escape.
const STOP_KEYS: &[u8] = b"\x1d\x1d";

/// How long to wait between the end of a paste and the submit key: a chosen
/// default, as Claude Code's is.
pub const INPUT_PAUSE: Duration = Duration::from_millis(250);

/// How long OpenCode is given to read a picture whose path was pasted: a chosen
/// default, as Claude Code's is.
const PICTURE_PAUSE: Duration = Duration::from_secs(1);

/// What answers OpenCode's permission dialog, the same for every action: Allow
/// once is highlighted, so Enter allows the one call, and Escape rejects it. It
/// takes keys from the moment OpenCode says that it waits. A subagent's request
/// is answered by the plugin, as Escape there asks for a reason first.
const PROMPT_KEYS: PromptKeys = PromptKeys {
    allow_once: b"\r",
    deny: b"\x1b",
    tools: &["*"],
    drawn_within: Duration::ZERO,
    held_after_input: Duration::ZERO,
};

/// How long its reports may take to show the turn a submit key began: a
/// chosen default.
pub const TURN_SHOWS_WITHIN: Duration = Duration::from_secs(2);

/// Installs version 2.
const INSTALL: &str = "npm install -g @opencode/cli";

/// OpenCode's own installer, which replaces what it installed before.
const OWN_INSTALLER: &str = "curl -fsSL https://opencode.ai/v2/install | bash";

/// Where OpenCode is and where it keeps its state.
#[derive(Debug, Clone)]
pub struct OpenCodeSettings {
    /// `opencode`, by path or by name on `PATH`.
    pub program: OsString,
    /// The user's home folder.
    pub home: PathBuf,
    /// Its config folder, `~/.config/opencode`.
    pub config_dir: PathBuf,
    /// The folder of its conversations and sign-ins, `~/.local/share/opencode`.
    pub data_dir: PathBuf,
    /// The folder of what its screen remembers, `~/.local/state/opencode`.
    pub state_dir: PathBuf,
    /// Its database, where the user moved it.
    pub database: Option<PathBuf>,
    /// What every run of it is given: its own variables that the user set.
    pub env: Vec<(OsString, OsString)>,
    /// Folders `program`, when it is a bare name, is looked for in before
    /// `PATH`.
    pub search_first: Vec<PathBuf>,
    /// The `PATH` the user's environment gives, which a bare `program` is
    /// looked for on after `search_first`; `None` looks on none.
    pub path: Option<OsString>,
    /// How long one question put to OpenCode may take: [`ask::ASK_WITHIN`].
    pub ask_within: Duration,
    /// How long one look at its past conversations may take, from the start of
    /// its server on: [`LOOKS_WITHIN`].
    pub look_within: Duration,
}

/// How long one look at the past conversations may take.
const LOOKS_WITHIN: Duration = Duration::from_secs(10);

impl OpenCodeSettings {
    /// `opencode` in the user's program folders or on `PATH`, with the folders
    /// the user's environment gives it, or those under [`DIR_ENV`] where a
    /// test or a `--drive` window names one. `None` without a home folder.
    pub fn from_env(env: &UserEnv) -> Option<Self> {
        let home = env.home.as_ref()?;
        let given = match env.absolute_var(DIR_ENV) {
            Some(dir) => Self::moved_to(&dir),
            None => FOLDER_ENVS
                .iter()
                .filter_map(|name| Some(((*name).into(), env.var(name)?.clone())))
                .collect(),
        };
        let mut search_first = launcher::Native.user_bin_folders(home);
        search_first.push(own_bin_folder(home));
        Some(Self::with_env(
            home,
            "opencode".into(),
            given,
            search_first,
            env.var_any_case("PATH").cloned(),
        ))
    }

    /// The settings of `program` run with `env`, its folders where that puts
    /// them.
    fn with_env(
        home: &Path,
        program: OsString,
        env: Vec<(OsString, OsString)>,
        search_first: Vec<PathBuf>,
        path: Option<OsString>,
    ) -> Self {
        let named = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| PathBuf::from(value))
                .filter(|folder| folder.is_absolute())
        };
        let folder = |name: &str, usual: &[&str]| {
            named(name)
                .unwrap_or_else(|| home.join(usual.iter().collect::<PathBuf>()))
                .join("opencode")
        };
        Self {
            program,
            home: home.to_path_buf(),
            config_dir: folder("XDG_CONFIG_HOME", &[".config"]),
            data_dir: folder("XDG_DATA_HOME", &[".local", "share"]),
            state_dir: folder("XDG_STATE_HOME", &[".local", "state"]),
            database: named(DATABASE_ENV),
            env,
            search_first,
            path,
            ask_within: ask::ASK_WITHIN,
            look_within: LOOKS_WITHIN,
        }
    }

    /// The settings of `program` with every folder of its state under `dir`,
    /// for the fake.
    pub fn kept_in(home: &Path, program: OsString, dir: &Path) -> Self {
        Self::with_env(home, program, Self::moved_to(dir), Vec::new(), None)
    }

    /// Where its database is, which is never opened.
    fn database_file(&self) -> PathBuf {
        let own = || self.data_dir.join("opencode.db");
        self.database.clone().unwrap_or_else(own)
    }

    /// The variables that have OpenCode keep its state under `dir`.
    pub fn moved_to(dir: &Path) -> Vec<(OsString, OsString)> {
        [
            (DIR_ENV, dir.to_path_buf()),
            ("XDG_CONFIG_HOME", dir.join("config")),
            ("XDG_DATA_HOME", dir.join("data")),
            ("XDG_STATE_HOME", dir.join("state")),
            ("XDG_CACHE_HOME", dir.join("cache")),
            (
                DATABASE_ENV,
                dir.join("data").join("opencode").join("opencode.db"),
            ),
        ]
        .map(|(name, folder)| (name.into(), folder.into_os_string()))
        .to_vec()
    }
}

/// Where OpenCode's own installer puts it.
fn own_bin_folder(home: &Path) -> PathBuf {
    home.join(".opencode").join("bin")
}

/// The OpenCode backend.
pub struct OpenCodeBackend {
    id: BackendId,
    settings: OpenCodeSettings,
    /// The executable the user chose in setup, run in place of the one
    /// `settings` name.
    chosen: RwLock<Option<PathBuf>>,
    version: KeptVersion,
    catalogs: Arc<Catalogs<models::Catalog>>,
    /// Beside what its models were last read.
    listed: Arc<Mutex<Option<models::Stamp>>>,
    /// Whether the user has opened its sign-in from here, which ran it.
    signed_in_here: AtomicBool,
    whereabouts: OnceLock<Arc<WhereaboutsRead>>,
    past: history::Past,
}

impl OpenCodeBackend {
    pub fn new(settings: OpenCodeSettings) -> Self {
        let catalogs = Catalogs::new(settings.ask_within, catalogs::RETRY_AFTER);
        let listed = Arc::new(Mutex::new(None));
        // A run of OpenCode writes in its database itself, so what a list was
        // read beside is what is there once the run has ended.
        let (read, config_dir) = (Arc::clone(&listed), settings.config_dir.clone());
        let database = settings.database_file();
        catalogs.after_each_read(Arc::new(move || {
            let now = models::Stamp::now(&config_dir, &database);
            *read.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
        }));
        Self {
            id: BackendId::new(ID),
            catalogs,
            settings,
            chosen: RwLock::new(None),
            version: KeptVersion::new(),
            listed,
            signed_in_here: AtomicBool::new(false),
            whereabouts: OnceLock::new(),
            past: history::Past::default(),
        }
    }

    /// Whether OpenCode may be asked more than its version: a run of version 2
    /// converts what version 1 left. So where there is a database, only once
    /// version 2 has run there: in Floti, as its background service, or with
    /// its screen, which keeps a `latest` folder in its state folder.
    fn may_ask(&self) -> bool {
        matches!(self.settings.database_file().try_exists(), Ok(false))
            || self.settings.config_dir.join("service.json").is_file()
            || self.settings.state_dir.join("latest").is_dir()
            || self.signed_in_here.load(Ordering::Relaxed)
            || self
                .whereabouts
                .get()
                .is_some_and(|read| read().is_ok_and(|known| known.ran))
    }

    /// How its past conversations are asked for, where they may be.
    fn past_source(&self) -> Option<history::Source> {
        let said = self.version_of(&self.executable_found()?, true);
        if !<models::Catalog as Listing>::listed_by(said.as_deref()) || !self.may_ask() {
            return None;
        }
        Some(history::Source {
            program: self.asked_program()?,
            env: self.settings.env.clone(),
            database: self.settings.database_file(),
            within: self.settings.look_within,
        })
    }

    /// What a run that is only asked something is given.
    fn asking_env(&self) -> Vec<(OsString, OsString)> {
        let mut env = self.settings.env.clone();
        env.extend(models::asking_env());
        env
    }

    /// The program its models are asked of.
    fn asked_program(&self) -> Option<OsString> {
        Some(started_by(&self.executable_found()?).into_os_string())
    }

    /// Its models as far as they have been read. Starts nothing.
    fn listed(&self) -> Vec<String> {
        self.asked_program()
            .and_then(|program| self.catalogs.known(&program))
            .map(|catalog| catalog.models)
            .unwrap_or_default()
    }

    /// The executable a launch runs, as availability names it
    /// ([`availability::executable_of`]). `None` when the chosen one has gone
    /// or there is none.
    fn executable_found(&self) -> Option<PathBuf> {
        let chosen = self
            .chosen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let chosen = chosen.as_deref().map(Path::to_string_lossy);
        availability::executable_of(self, chosen.as_deref())
            .0
            .map(|(path, _)| path)
    }

    /// What `executable` says its version is, asked where it is not known for
    /// the file it runs and `ask` allows it.
    fn version_of(&self, executable: &Path, ask: bool) -> Option<String> {
        let program = started_by(executable);
        let identity = FileIdentity::of(&program);
        let program = program.into_os_string();
        if !ask {
            return self.version.kept(&program, identity.as_ref());
        }
        self.version.get_or_ask(&program, identity, || {
            let args = ["--version".into()];
            ask::ask(
                &program,
                &args,
                &self.settings.env,
                self.settings.ask_within,
            )
            .answer()
            .filter(|answer| answer.succeeded)
            .map(|answer| answer.stdout)
        })
    }

    /// The program a session is started with.
    ///
    /// # Errors
    ///
    /// The sentence saying why Floti does not start it: it is not there, it is
    /// too old, or it does not say what it is.
    fn runnable(&self) -> Result<PathBuf> {
        let name = self.name();
        let Some(executable) = self.executable_found() else {
            return Err(Error::Refused(format!(
                "{name} is not installed on this host. To install it, run: {INSTALL}"
            )));
        };
        let said = self.version_of(&executable, true);
        match said.as_deref().and_then(Version::find_in) {
            Some(version) if version >= TESTED_VERSIONS.min => Ok(started_by(&executable)),
            Some(version) => Err(Error::Refused(
                self.older(version, &executable).sentence(name),
            )),
            None => Err(Error::Refused(format!(
                "{} did not say which version of {name} it is, and Floti runs only version {} or later.",
                executable.display(),
                TESTED_VERSIONS.min
            ))),
        }
    }

    /// `version` of `executable`, which Floti does not run, and the line that
    /// replaces it.
    fn older(&self, version: Version, executable: &Path) -> TooOld {
        TooOld {
            version,
            needs: TESTED_VERSIONS.min,
            update: self.update(Some(executable), command_shell::Native.family()),
        }
    }

    /// The line that moves `executable` forward: the installer's again, where
    /// it is what installed it and there is a shell for it, else npm's.
    fn update(&self, executable: Option<&Path>, shell: ShellFamily) -> String {
        let own =
            executable.is_some_and(|path| path.starts_with(own_bin_folder(&self.settings.home)));
        if own && shell == ShellFamily::Posix {
            return OWN_INSTALLER.to_owned();
        }
        format!("npm uninstall -g opencode-ai; {INSTALL}")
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
        let executable = self.runnable()?;
        self.check_rules(&composition.tool_lists())?;
        let local_model = composition.local_model.as_ref();
        let model = match local_model {
            Some(local) => Some(plugin::Model {
                provider: local::PROVIDER.to_owned(),
                id: local.id.clone(),
            }),
            None => chosen(composition.model.as_deref())
                .map(|named| {
                    plugin::Model::parse(named).ok_or_else(|| {
                        Error::Refused(format!(
                            "OpenCode has no model {named}. It names one as provider/model."
                        ))
                    })
                })
                .transpose()?,
        };
        let effort = composition.effort.as_ref().map(|effort| effort.as_str());
        let effort = match local_model {
            Some(local) => effort.and_then(|asked| local::effort_of(local, asked)),
            None => effort.map(str::to_owned),
        };
        if local_model.is_some_and(|model| !local::can_hold(&model.id)) {
            return Err(Error::Refused(
                "OpenCode can't use this model, as its config would change the model's id. Choose another model.".to_owned(),
            ));
        }
        // Every launch has them, so that a session can move to one.
        let mut local_provider = composition.local_models.as_ref().and_then(|access| {
            let others = composition.local_model_list.iter();
            // One that is gone is not in the list, and its conversation asks for it.
            let gone = local_model.filter(|one| {
                !composition
                    .local_model_list
                    .iter()
                    .any(|listed| listed.id == one.id)
            });
            let models = others.chain(gone);
            let models: Vec<_> = models.filter(|model| local::can_hold(&model.id)).collect();
            (!models.is_empty()).then_some((access, models))
        });
        if local_provider.is_some()
            && let Some(file) = local::taken_by_user(cwd, &self.settings.config_dir)
        {
            if local_model.is_some() {
                return Err(Error::Refused(format!(
                    "Your OpenCode config {} has a provider called {}, which is Floti's name for local models. Rename yours to start on one.",
                    file.display(),
                    local::PROVIDER
                )));
            }
            local_provider = None;
        }
        let mut warnings = Vec::new();
        let overlays: Vec<PathBuf> = composition
            .overlays
            .iter()
            .filter(|path| {
                let there = path.exists();
                if !there {
                    warnings.push(format!(
                        "Project skipped: {} is not there any more.",
                        path.display()
                    ));
                }
                there
            })
            .cloned()
            .collect();
        let shipped = shipped_skills::write(folder, composition)?;
        let mut layer = PortableLayer::read(&overlays, cwd)
            .reading_first_only()
            .with_shipped(shipped.as_ref());
        // OpenCode walks from its folder up to the user's own, and to the top
        // from one that is elsewhere.
        if workspace::is_same_or_ancestor(&self.settings.home, cwd) {
            layer = layer.walked_from(self.settings.home.clone());
        }
        let instructions = launch_instructions(self, &layer, composition);
        let conversation = reopened.map_or_else(new_session_id, str::to_owned);

        let args: Vec<OsString> = vec![
            "--standalone".into(),
            "--session".into(),
            conversation.clone().into(),
        ];
        let program = launcher::Native.resolve(executable.as_os_str(), &args);

        let copies = self.past.copies();
        let chats = copies
            .is_some()
            .then(|| folder.private_folder(history::LIVE_DIR))
            .transpose()?;
        let options = plugin::Options {
            folder: folder.path(),
            chats: chats.as_deref(),
            conversations: copies.as_deref(),
            session: &conversation,
            reopened: reopened.is_some(),
            model: model.as_ref(),
            effort: effort.as_deref(),
            servers: composition
                .agent_tools
                .iter()
                .map(|family| family.name.as_str())
                .collect(),
            pinned: plugin::pinned(&composition.agent_tools),
        };
        let mut config = json!({
            "automations": false,
            "permissions": [{ "action": "*", "resource": "*", "effect": "ask" }],
            "plugins": [{
                "package": named(&plugin::write(folder.path())?),
                "options": options,
            }],
        });
        // The screen may still begin with another, which the plugin sets right.
        if let Some(model) = &model {
            let name = format!("{}/{}", model.provider, model.id);
            // A title goes to the same one, whatever the user's own config has
            // for it. A summary has none here: OpenCode makes it on the model
            // the session is on by then, to which the plugin holds it.
            config["agents"] = json!({ "title": { "model": name } });
            config["model"] = name.into();
        }
        // Both are read beside the user's own.
        if let Some(text) = &instructions {
            config["instructions"] = json!([named(&folder.write(INSTRUCTIONS_FILE, text)?)]);
        }
        // The others it finds by itself, and one named here goes before those.
        let skills: Vec<String> = layer
            .overlays
            .iter()
            .filter(|overlay| !layer.walks_to(&overlay.project.path))
            .filter_map(|overlay| overlay.project.shared_skills.as_deref().map(named))
            .chain(
                shipped
                    .is_some()
                    .then(|| named(&folder.path().join(shipped_skills::artifacts_folder()))),
            )
            .collect();
        if !skills.is_empty() {
            config["skills"] = json!(skills);
        }
        if !composition.agent_tools.is_empty() {
            config["mcp"] = json!({ "servers": servers(&composition.agent_tools) });
        }
        let screen = json!({
            "tabs": { "mode": "off" },
            "keybinds": { "session.interrupt": "escape,ctrl+]" },
        });

        let mut env = self.settings.env.clone();
        if let Some((access, models)) = local_provider {
            let is_named = |(name, file): &(OsString, OsString)| {
                name == CONFIG_FILE_ENV && !Path::new(file).ends_with(local::FILE)
            };
            if env.iter().any(is_named) {
                let left = CONFIG_MOST.saturating_sub(config.to_string().len());
                let models = local::fitting(models, local_model, left);
                config["providers"] = local::providers(&access.url, models);
            } else {
                let providers = local::providers(&access.url, models);
                let file = json!({ "providers": providers }).to_string();
                env.retain(|(name, _)| name != CONFIG_FILE_ENV);
                env.push((
                    CONFIG_FILE_ENV.into(),
                    folder.write(local::FILE, file)?.into(),
                ));
            }
            env.push((LOCAL_KEY_ENV.into(), access.token.clone().into()));
        }
        env.push((CONFIG_ENV.into(), config.to_string().into()));
        env.push((SCREEN_CONFIG_ENV.into(), screen.to_string().into()));
        env.extend(token(&composition.agent_tools));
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
            overlays: workspace::project_names(&overlays),
            composed_instructions: instructions.is_some(),
            warnings,
            not_taken: layer.not_taken(&self.workspace()),
            first_message: prompt
                .filter(|prompt| !prompt.trim().is_empty())
                .map(str::to_owned),
        })
    }
}

/// A choice that was made: `None` for one left blank.
fn chosen(choice: Option<&str>) -> Option<&str> {
    choice.map(str::trim).filter(|choice| !choice.is_empty())
}

/// `path` as OpenCode's config names one on every OS.
fn named(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The tool families `families` as servers of OpenCode's config. Each is
/// kept for the scripts of OpenCode's Code Mode, as declared one by one they
/// are three quarters of a first request, and is reached over a connection of
/// the session's own. The token is named and not written.
fn servers(families: &[AgentToolServer]) -> serde_json::Map<String, serde_json::Value> {
    families
        .iter()
        .map(|family| {
            let server = json!({
                "type": "remote",
                "url": family.url,
                "headers": { "Authorization": format!("Bearer {{env:{TOKEN_VAR}}}") },
                "oauth": false,
                "codemode": true,
                "pool": false,
            });
            (family.name.clone(), server)
        })
        .collect()
}

/// The variable with the token of `families`, which all take the same.
fn token(families: &[AgentToolServer]) -> Option<(OsString, OsString)> {
    let family = families.first()?;
    Some((TOKEN_VAR.into(), family.token.clone().into()))
}

/// How OpenCode takes a workspace: it reads `AGENTS.md`, or `CLAUDE.md` where a
/// folder has none, and the portable skills. What it keeps in a project is
/// those, `.opencode/` and its config beside it.
pub fn workspace_support() -> WorkspaceSupport {
    WorkspaceSupport::taking(
        ["AGENTS.md", "CLAUDE.md"],
        [WorkspacePart::Instructions, WorkspacePart::Skills],
    )
    .keeping([
        "AGENTS.md",
        ".agents/",
        ".opencode/",
        ".opencode/agents/",
        ".opencode/commands/",
        ".opencode/plugins/",
        ".opencode/skills/",
        "opencode.json",
        "opencode.jsonc",
    ])
}

/// What runs when `executable` is started: the program behind npm's batch
/// file, or itself.
fn started_by(executable: &Path) -> PathBuf {
    shim::program_behind(executable).unwrap_or_else(|| executable.to_path_buf())
}

/// A new session's id, in the form OpenCode's own have.
fn new_session_id() -> String {
    format!("ses_{}", super::new_conversation_id().replace('-', ""))
}

impl AgentBackend for OpenCodeBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "OpenCode"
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

    /// Floti's plugin says so, in both its parts.
    fn readiness(&self, folder: &Path) -> Readiness {
        note::readiness(folder)
    }

    /// OpenCode keeps an MCP call open in its turn: one of 30 minutes came back
    /// whole (2.7.0). A command in its shell that finishes wakes nothing.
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

    /// The composed instructions are a file of the launch folder and the
    /// skills folders of their own, both named in the launch's config.
    fn portable(&self) -> Option<PortableDelivery> {
        Some(PortableDelivery {
            instructions: Delivery::Folder,
            skills: Delivery::Folder,
        })
    }

    fn workspace(&self) -> WorkspaceSupport {
        workspace_support()
    }

    fn permissions(&self) -> Option<&dyn Permissions> {
        Some(self)
    }

    fn commands(&self) -> Option<&dyn AgentCommands> {
        Some(self)
    }

    fn config(&self) -> Option<&dyn ConfigSource> {
        Some(self)
    }

    fn history(&self) -> Option<&dyn HistorySource> {
        Some(self)
    }

    fn live_conversations(&self) -> Option<&dyn LiveConversations> {
        Some(self)
    }

    fn use_data_folder(&self, data: &Path) {
        self.past.use_data_folder(data);
    }

    fn launch_over(&self, folder: &Path) {
        self.past.take(folder);
    }

    /// Its own OSC 7501 reports, which it writes unasked.
    fn status_origin(&self) -> StatusOrigin {
        StatusOrigin::OwnReports
    }

    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        Some(self)
    }

    fn resumer(&self) -> Option<&dyn Resumer> {
        Some(self)
    }

    fn too_old(&self, ask: bool) -> Option<TooOld> {
        let executable = self.executable_found()?;
        let version = Version::find_in(&self.version_of(&executable, ask)?)?;
        (version < TESTED_VERSIONS.min).then(|| self.older(version, &executable))
    }

    /// The database both versions keep their sign-ins and conversations in
    /// with the files beside it, version 1's own files of sign-ins, and the
    /// password of the background service.
    fn credential_paths(&self) -> Vec<PathBuf> {
        let data = |name: &str| self.settings.data_dir.join(name);
        let mut paths = vec![
            data("auth.json"),
            data("mcp-auth.json"),
            self.settings.config_dir.join("service.json"),
        ];
        for database in [Some(data("opencode.db")), self.settings.database.clone()]
            .into_iter()
            .flatten()
        {
            for beside in ["", "-wal", "-shm"] {
                let mut path = database.clone().into_os_string();
                path.push(beside);
                paths.push(path.into());
            }
        }
        paths.dedup();
        paths
    }

    fn tested_range(&self) -> Option<TestedVersions> {
        Some(TESTED_VERSIONS)
    }

    fn sign_in(&self) -> Option<&dyn SignInCheck> {
        Some(self)
    }

    /// The models OpenCode lists, in its order, once they have been read.
    fn models(&self) -> Vec<String> {
        self.listed()
    }

    /// The usual ones, for every model: which of them a model has only the
    /// plugin sees, and one it lacks leaves the model its own.
    fn efforts(&self) -> Vec<EffortLevel> {
        models::efforts()
    }

    fn local_models(&self) -> bool {
        true
    }

    /// Its config is read once, as it starts.
    fn local_models_listed_at_launch(&self) -> bool {
        true
    }

    fn recorded_model(&self, conversation_id: &str) -> Option<RecordedModel> {
        local::recorded_model(&self.past.records(conversation_id).ok()?)
    }

    fn favorite_models(&self) -> Vec<String> {
        models::favorites(&self.settings.state_dir, &self.listed())
    }

    fn read_choices_ahead(&self) {
        let Some(program) = self.asked_program().filter(|_| self.may_ask()) else {
            return;
        };
        let now = models::Stamp::now(&self.settings.config_dir, &self.settings.database_file());
        let mut listed = self.listed.lock().unwrap_or_else(PoisonError::into_inner);
        // A read that failed is made again at the next look.
        let old = listed.as_ref() != Some(&now) || self.catalogs.printed_none(&program);
        if old && self.catalogs.outdate(&program) {
            *listed = Some(now);
        }
        let identity = FileIdentity::of(Path::new(&program));
        self.catalogs
            .read_ahead(&program, identity, self.asking_env());
    }

    /// Not before a client looks: every run of it is one more OpenCode.
    fn reads_choices_at_start(&self) -> bool {
        false
    }

    fn tell_choices_read(&self, told: super::ChoicesRead) {
        self.catalogs.tell(told);
    }

    fn choices_read_within(&self, within: Duration) {
        if let Some(program) = self.asked_program() {
            self.catalogs.wait(&program, within);
        }
    }

    fn provider_sign_in(&self) -> Option<&dyn ProviderSignIn> {
        Some(self)
    }

    fn use_whereabouts(&self, read: Arc<WhereaboutsRead>) {
        // Given once, as the host starts.
        let _ = self.whereabouts.set(read);
    }

    /// A bracketed paste, submitted by Enter (CR) after [`INPUT_PAUSE`], which
    /// a turn that runs takes in at its next step. The plugin stops a turn, and
    /// the subagents' with it. The keys for it stop the one on screen alone:
    /// Ctrl+] twice, the key a launch adds, as two Escapes that arrive together
    /// do nothing. Ctrl+C ends the program, so it is never sent. The path of a
    /// picture, pasted by itself, attaches it.
    fn input(&self) -> Option<AgentInput> {
        Some(
            AgentInput::bracketed(b"\r", Some(STOP_KEYS), INPUT_PAUSE, TURN_SHOWS_WITHIN)
                .during_a_turn(b"\r", None)
                .with_commands('/')
                .taking_pictures(PictureInput::Pasted {
                    pause: PICTURE_PAUSE,
                })
                .answering(Some(&PROMPT_KEYS))
                .taking_orders(),
        )
    }
}

/// OpenCode's own config, read and never written ([`config`]).
impl ConfigSource for OpenCodeBackend {
    fn config_files(&self, project: Option<&Path>) -> Result<Vec<ConfigFile>> {
        config::config_files(&self.settings.config_dir, project, &self.credential_paths())
    }

    fn agent_config(&self) -> Option<crate::agent_config::AgentConfig> {
        Some(self.own_config())
    }

    fn effective_view(&self, input: &EffectiveInput) -> Option<EffectiveView> {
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

impl HistorySource for OpenCodeBackend {
    fn conversations(&self) -> Result<Vec<Conversation>> {
        let source = self.past.is_asked().then(|| self.past_source()).flatten();
        self.past.conversations(source.as_ref())
    }

    fn look(&self) {
        self.past.ask();
    }

    fn transcript(&self, conversation_id: &str) -> Result<Option<Transcript>> {
        self.past.transcript(conversation_id)
    }

    fn holds(&self, conversation_id: &str) -> Result<bool> {
        self.past
            .holds(conversation_id, self.past_source().as_ref())
    }

    /// What was undone is no message of it any more.
    fn branches(&self) -> bool {
        true
    }

    fn transcripts_dir(&self) -> Option<PathBuf> {
        self.past.copies()
    }
}

impl LiveConversations for OpenCodeBackend {
    fn root(&self) -> PathBuf {
        // Without the host's data folder there is none.
        self.past.launches().unwrap_or_default()
    }

    fn records(&self, conversation_id: &str) -> Result<Vec<PathBuf>> {
        self.past.records(conversation_id)
    }

    fn reader(&self, _: &str, _: &Path) -> Box<dyn RecordReader> {
        Box::new(record::Reader::default())
    }

    fn counted(&self, using: ModelUse, _: Option<&str>, launched: &LaunchedWith) -> ModelUse {
        note::counted(using, launched)
    }

    fn counted_from(&self, launched: &LaunchedWith) -> Option<PathBuf> {
        launched.folder.as_deref().map(note::file_in)
    }
}

/// `floti hook opencode`, which the plugin runs: its program is named in the
/// environment, and nothing is added to the command line.
impl HookBinding for OpenCodeBackend {
    fn format(&self) -> &'static dyn EventFormat {
        &hook::OpenCodeFormat
    }

    fn give(&self, hook: &HookCommand, _folder: &LaunchFolder) -> Result<Registration> {
        Ok(Registration {
            args: Vec::new(),
            env: vec![(
                plugin::HOOK_ENV.into(),
                hook.program.clone().into_os_string(),
            )],
        })
    }
}

/// By `opencode auth list`, which names providers and no key.
impl SignInCheck for OpenCodeBackend {
    fn signed_in(&self) -> SignIn {
        let said = self
            .executable_found()
            .and_then(|executable| self.version_of(&executable, true));
        if !<models::Catalog as Listing>::listed_by(said.as_deref()) || !self.may_ask() {
            return SignIn {
                signed_in: Knowable::Unknown,
                signal: "OpenCode is asked once its version 2 has run here.".to_owned(),
            };
        }
        let answer = self.asked_program().and_then(|program| {
            let args = models::SIGNED_IN_ARGS.map(OsString::from);
            ask::ask(
                &program,
                &args,
                &self.asking_env(),
                self.settings.ask_within,
            )
            .answer()
        });
        let printed = answer.filter(|answer| answer.succeeded);
        models::signed_in(printed.as_ref().map(|answer| answer.stdout.as_str()))
    }

    fn sign_in_command(&self) -> &str {
        "opencode auth login"
    }
}

/// By `opencode auth login` as the user's own run of it, with none of what
/// Floti gives a session or a question.
impl ProviderSignIn for OpenCodeBackend {
    fn command(&self) -> Result<SignInCommand> {
        let executable = self.runnable()?;
        let args = models::SIGN_IN_ARGS.map(OsString::from);
        let program = launcher::Native.resolve(executable.as_os_str(), &args);
        let mut env = self.settings.env.clone();
        env.extend(program.env);
        Ok(SignInCommand {
            program: program.program,
            args: program.args,
            env,
            folder: self.settings.home.clone(),
        })
    }

    fn ended(&self) {
        self.signed_in_here.store(true, Ordering::Relaxed);
        if let Some(program) = self.asked_program() {
            // A read begun before the sign-in was saved is not the last one.
            self.catalogs.wait(&program, 2 * self.settings.ask_within);
        }
        *self.listed.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.read_choices_ahead();
    }
}

impl AgentTools for OpenCodeBackend {
    /// The families in a config of their own; a launch has them in its one
    /// config, beside the rest.
    fn register(
        &self,
        families: &[AgentToolServer],
        _folder: &LaunchFolder,
    ) -> Result<Registration> {
        let config = json!({ "mcp": { "servers": servers(families) } });
        Ok(Registration {
            args: Vec::new(),
            env: token(families)
                .into_iter()
                .chain([(CONFIG_ENV.into(), config.to_string().into())])
                .collect(),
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

impl Permissions for OpenCodeBackend {
    /// None: its modes are Floti's, and the hook answers by them.
    fn arguments(&self, _mode: PermissionMode) -> Vec<OsString> {
        Vec::new()
    }

    /// Every mode but Auto, which OpenCode has nothing to judge by, and every
    /// rule Floti's grammar reads.
    fn can_enforce(&self, rule: &ToolRule) -> bool {
        match rule {
            ToolRule::PermissionMode(mode) => *mode != PermissionMode::Auto,
            ToolRule::AllowedTool(tool) | ToolRule::DisallowedTool(tool) => {
                Rule::parse(tool).is_ok()
            }
        }
    }
}

impl Resumer for OpenCodeBackend {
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
        "opencode --session"
    }
}

/// `opencode` as setup finds it: a bare name in the user's program folders
/// first, then on `PATH`; a path where it names one.
impl ExecutableSetup for OpenCodeBackend {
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
        self.version_of(&executable, true)
    }

    fn version_command(&self) -> &str {
        "opencode --version"
    }

    fn use_executable(&self, chosen: Option<PathBuf>) {
        *self.chosen.write().unwrap_or_else(PoisonError::into_inner) = chosen;
    }

    fn config_dir(&self) -> Option<PathBuf> {
        Some(self.settings.config_dir.clone())
    }

    fn fixes(&self, shell: ShellFamily) -> ExecutableFixes {
        ExecutableFixes {
            program: "opencode".to_owned(),
            looked_in: self.settings.search_first.clone(),
            install: INSTALL.to_owned(),
            update: self.update(self.executable_found().as_deref(), shell),
            downgrade: format!("{INSTALL}@{}", TESTED_VERSIONS.min),
            newer: None,
        }
    }
}

#[cfg(test)]
mod tests;
