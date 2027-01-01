//! Claude Code, the first agent backend, matching today's app for launch,
//! overlays, resume, status, agent tools, permissions, transcripts, config
//! files and sign-in.
//!
//! Everything here reads Claude Code's own records and writes nothing into
//! its config folder: a launch's agent tool registration, settings file,
//! composed instructions and overlays go in the launch's own folder under
//! Floti's data folder. The credential files (`.credentials.json` and every
//! `sessions/<pid>.<hash>.key`) are named in [`AgentBackend::credential_paths`]
//! and never opened.
//!
//! Its rules are Floti's: `floti hook claude-code` ([`hook`]) runs as a
//! command hook from the launch's settings file and decides each tool call
//! from the rules alone: what they do not name gets no answer, and Claude
//! Code decides it in its own mode, which is passed as `--permission-mode`
//! and is the mode Floti's stands for. The agent's deny rules and the launch
//! folder's own deny are also passed as `--disallowedTools`
//! ([`deny_backstop`]), for a hook that cannot run at all. Its status stays
//! on its own session records.

mod argv;
mod commands;
mod config;
mod history;
pub mod hook;
mod live;
mod overlay;
mod prompts;
mod sign_in;
mod status;
mod window;

#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::{ContextUse, EffortLevel, ModelUse, SessionActivity};
use floti_protocol::channels::workspace::ConfigFile;
use floti_protocol::{BackendId, Knowable, WorkspacePart, WorkspaceSupport};
use serde_json::Value;

use super::kept_version::KeptVersion;
use super::rules::{Kind, Rule};
use super::shipped_skills;
use super::workspace::{PortableLayer, launch_instructions};
use super::{
    AgentBackend, AgentCommand, AgentInput, AgentToolServer, AgentTools, BackgroundSessions,
    Composition, ConfigSource, Conversation, Delivery, EventFormat, ExecutableFixes,
    ExecutableSetup, HistorySource, HookBinding, HookCommand, Launch, LaunchFolder, LaunchRequest,
    LaunchSpec, Permissions, PictureInput, PortableDelivery, PromptKeys, PromptRecord, PromptTail,
    Registration, ResumeRequest, Resumer, SessionRef, SignIn, SignInCheck, StatusSource,
    TestedVersions, ToolRule, ToolSupport, Transcript, Version, VersionCheck,
};
use crate::agent::Chord;
use crate::agent::commands::AgentCommands;
use crate::agent::launch_folder::read_context;
use crate::agent::live::{LaunchedWith, LineAt, LiveConversations, RecordReader};
use crate::agent_config::settings_files;
use crate::history::reading::{Listed, ReadOn, Reading};
use crate::platform::command_shell::ShellFamily;
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, FileIdentity, Program, ProgramLauncher};
use crate::platform::process_tree::ProcessTree;
use crate::{Error, Result};

/// A workspace project's plugin name is the name the launch gives it.
pub use super::workspace::{
    project_name as overlay_plugin_name, project_names as overlay_plugin_names,
};
pub use argv::{sanitize_session_name, unique_session_name};

/// The versions this backend was tested against: from 2.1.277, the first to
/// read `AGENTS.md` through `instructionFiles`, up to but not including 2.2.0.
pub const TESTED_VERSIONS: TestedVersions = TestedVersions {
    min: Version(2, 1, 277),
    below: Version(2, 2, 0),
};

/// How long Claude Code waits for the next key of a chord, by its docs 3
/// seconds, and a little more.
const CHORD_LAPSES_AFTER: Duration = Duration::from_millis(3_250);

/// The line Anthropic's own installer is run with, typed in `shell`: what
/// to run where Claude Code is not installed, or does not answer.
pub fn install_line(shell: ShellFamily) -> &'static str {
    match shell {
        ShellFamily::PowerShell => "irm https://claude.ai/install.ps1 | iex",
        ShellFamily::Posix => "curl -fsSL https://claude.ai/install.sh | bash",
    }
}

/// The lines that put Claude Code right, typed in `shell`, with `looked_in`
/// the folders `claude` is looked for in before `PATH`: Anthropic's own
/// installer, `claude update` for a version older than the tested range, and
/// `claude install <first tested> --force` for one newer (`claude install`
/// does not replace an installed claude without `--force`).
pub fn fixes(shell: ShellFamily, looked_in: Vec<PathBuf>) -> ExecutableFixes {
    ExecutableFixes {
        program: "claude".to_owned(),
        looked_in,
        install: install_line(shell).to_owned(),
        update: "claude update".to_owned(),
        downgrade: format!("claude install {} --force", TESTED_VERSIONS.min),
        newer: Some(
            "its auto-updater moves a tested version past the range again unless DISABLE_AUTOUPDATER is set"
                .to_owned(),
        ),
    }
}

/// The models a launch can name, as `--model` takes them: the aliases that
/// follow each family's newest model.
pub const MODELS: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

/// The effort levels `--effort` takes, lowest first, for every model.
pub fn efforts() -> Vec<EffortLevel> {
    EffortLevel::ladder()
}

/// The first Claude Code version that supports MCP tasks.
pub const MCP_TASKS_FROM: Version = Version(2, 1, 304);

/// How long to wait between the end of a paste and the submit key.
///
/// A chosen default, not a measurement: it is recorded against Claude Code
/// [`INPUT_PAUSE_RECORDED_ON`] and has not been measured on the installed
/// CLI. Claude Code reads a paste and a key right after it as one input, so
/// the pause has to be long enough for the paste to be read first; it is
/// replaced by the measured value once the owner has run that measurement.
pub const INPUT_PAUSE: Duration = Duration::from_millis(250);

/// How long Claude Code is given to read a picture after the paste of its path:
/// a chosen default, not a measurement. It reads the file, and makes a large one
/// smaller, while it takes keys, so what follows too soon may be typed before
/// the picture is attached.
pub const PICTURE_PAUSE: Duration = Duration::from_secs(1);

/// The Claude Code version [`INPUT_PAUSE`] was recorded against.
pub const INPUT_PAUSE_RECORDED_ON: &str = "2.1.319";

/// How long its records may take to show the turn a submit key began, or the
/// end of one Escape stopped: a chosen default. Its record moves as a turn
/// begins, so what takes longer is a loaded machine.
pub const TURN_SHOWS_WITHIN: Duration = Duration::from_secs(2);

/// What answers its permission prompt: Enter takes the first choice, yes to
/// this one call, and Escape denies it.
const PROMPT_KEYS: PromptKeys = PromptKeys {
    allow_once: b"\r",
    deny: b"\x1b",
    tools: &[
        "Bash",
        "PowerShell",
        "Edit",
        "MultiEdit",
        "Write",
        "NotebookEdit",
        "Read",
        "WebFetch",
        "WebSearch",
        "mcp__*",
    ],
    // Its record says that it waits once the prompt is there,
    // but for about 1.5 s after a key, while it is held back.
    drawn_within: Duration::ZERO,
    held_after_input: Duration::from_secs(2),
};

/// What a Claude Code parent is told of its own way to message a child.
const CLAUDE_CODE_MESSAGING: &str = "A child on this computer can also be reached with your own SendMessage, by the name ListAgents shows for it, and reads it between its tool calls; Floti does not see such a message, so no delivered news comes for it.";

/// The settings every launch passes with `--settings`, so a workspace and a
/// repository written in different shapes both reach the session: Claude Code
/// then loads `CLAUDE.md` and `AGENTS.md` together, each once. A launch given
/// `floti hook` passes them with its hooks beside them ([`launch_settings`]).
pub const LAUNCH_SETTINGS: &str = r#"{"instructionFiles":"claude-md-and-agents-md"}"#;

/// The launch folder's settings file, passed with `--settings`.
const SETTINGS_FILE: &str = "settings.json";

/// The events `floti hook` is run at, each with whether it takes a matcher:
/// the session's start, a prompt, before and after a tool, a permission
/// prompt and the notifications that say a person is waited on, and a
/// turn's end or failure.
const HOOK_EVENTS: [(&str, bool); 9] = [
    ("SessionStart", false),
    ("UserPromptSubmit", false),
    ("PreToolUse", true),
    ("PostToolUse", true),
    ("PostToolUseFailure", true),
    ("PermissionRequest", true),
    ("Notification", true),
    ("Stop", false),
    ("StopFailure", false),
];

/// [`LAUNCH_SETTINGS`], with `hook` run as a command hook at every one of
/// [`HOOK_EVENTS`] when it is given. Claude Code runs a hook command through
/// a POSIX shell (Git Bash on Windows), so the command is
/// [`HookCommand::shell_line`].
pub fn launch_settings(hook: Option<&HookCommand>) -> String {
    let mut settings = serde_json::json!({ "instructionFiles": "claude-md-and-agents-md" });
    if let Some(hook) = hook {
        let command = serde_json::json!([{ "type": "command", "command": hook.shell_line() }]);
        let hooks: serde_json::Map<String, serde_json::Value> = HOOK_EVENTS
            .iter()
            .map(|&(event, matched)| {
                let mut entry = serde_json::json!({ "hooks": command });
                if matched {
                    entry["matcher"] = "*".into();
                }
                (event.to_owned(), serde_json::json!([entry]))
            })
            .collect();
        settings["hooks"] = hooks.into();
    }
    settings.to_string()
}

/// Where Claude Code is and where it keeps its records.
#[derive(Debug, Clone)]
pub struct ClaudeCodeSettings {
    /// `claude`, by path or by name on `PATH`.
    pub program: OsString,
    /// Arguments before every launch's own, such as a script for a program
    /// that is an interpreter.
    pub leading_args: Vec<OsString>,
    /// Its config folder: `CLAUDE_CONFIG_DIR`, or `~/.claude`.
    pub config_dir: PathBuf,
    /// Pass `CLAUDE_CONFIG_DIR` to every session, for a config folder that is
    /// not the one the CLI would find on its own.
    pub pass_config_dir: bool,
    /// The first of [`SIGN_IN_VARS`](sign_in::SIGN_IN_VARS) set in the host's
    /// environment, by name: whether it is set, never its value.
    pub sign_in_var: Option<&'static str>,
    /// Folders `program`, when it is a bare name, is looked for in before
    /// `PATH`: the user's program folders a host started at sign-in may not
    /// have on its `PATH`, where the native installer puts `claude`.
    pub search_first: Vec<PathBuf>,
}

impl ClaudeCodeSettings {
    /// `claude` in the user's program folders or on `PATH`, with the config
    /// folder the user's environment gives it. `None` without a home folder
    /// to find it in.
    pub fn from_env(env: &UserEnv) -> Option<Self> {
        let home = env.home.as_ref()?;
        let (config_dir, pass) = match env.absolute_var("CLAUDE_CONFIG_DIR") {
            Some(dir) => (dir, true),
            None => (home.join(".claude"), false),
        };
        Some(Self {
            program: "claude".into(),
            leading_args: Vec::new(),
            config_dir,
            pass_config_dir: pass,
            sign_in_var: sign_in::sign_in_var(env),
            search_first: launcher::Native.user_bin_folders(home),
        })
    }
}

/// The Claude Code backend.
pub struct ClaudeCodeBackend {
    id: BackendId,
    settings: ClaudeCodeSettings,
    tree: Arc<dyn ProcessTree + Send + Sync>,
    /// The executable the user chose in setup, run in place of the one
    /// `settings` name, with no leading arguments.
    chosen: RwLock<Option<PathBuf>>,
    /// What the executable launched last says its version is, kept while
    /// the file it runs is unchanged ([`KeptVersion`]).
    version: KeptVersion,
}

impl ClaudeCodeBackend {
    /// Claude Code as `settings` describe it, asking `tree` whether the
    /// processes its records name are still running.
    pub fn new(settings: ClaudeCodeSettings, tree: Arc<dyn ProcessTree + Send + Sync>) -> Self {
        Self {
            id: BackendId::claude_code(),
            settings,
            tree,
            chosen: RwLock::new(None),
            version: KeptVersion::new(),
        }
    }

    pub fn settings(&self) -> &ClaudeCodeSettings {
        &self.settings
    }

    /// The installed version against [`TESTED_VERSIONS`]: what the
    /// executable launched now says, kept while the file it runs is
    /// unchanged and asked again once it changes, as Claude Code's own
    /// updater changes it ([`KeptVersion`]). Unknown when it would not
    /// answer, which is asked again next time.
    pub fn version_check(&self) -> VersionCheck {
        let (program, leading) = self.command();
        self.said_version(&program, &leading)
            .map_or(VersionCheck::Unknown, |said| TESTED_VERSIONS.check(&said))
    }

    /// What `program`, with `leading` before it, says its version is: kept
    /// while the file it runs is unchanged and asked again once it changes.
    /// The file it runs is the first leading argument where there is one (a
    /// script the program runs), so the same interpreter running another
    /// script, or none, is asked for its own.
    fn said_version(&self, program: &OsString, leading: &[OsString]) -> Option<String> {
        let file = leading
            .first()
            .map_or_else(|| Path::new(program), Path::new);
        self.version
            .get_or_ask(program, FileIdentity::of(file), || {
                self.version_output(program, leading)
            })
    }

    /// What `program`, with `leading` before it, prints for `--version`, or
    /// `None` when it would not run.
    fn version_output(&self, program: &OsString, leading: &[OsString]) -> Option<String> {
        let args: Vec<OsString> = leading
            .iter()
            .cloned()
            .chain(["--version".into()])
            .collect();
        let program = launcher::Native.resolve(program, &args);
        let mut command = Command::new(&program.program);
        command
            .args(&program.args)
            .envs(self.session_env())
            .envs(program.env)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        launcher::Native.windowless(&mut command);
        let output = command.output().ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .filter(|text| !text.is_empty())
    }

    /// The executable launched now and the arguments before every launch's
    /// own: the one the user chose, alone, or the one `settings` name, found
    /// as setup finds it ([`found_program`](Self::found_program)).
    fn command(&self) -> (OsString, Vec<OsString>) {
        match &*self.chosen.read().unwrap_or_else(PoisonError::into_inner) {
            Some(chosen) => (chosen.clone().into_os_string(), Vec::new()),
            None => (self.found_program(), self.settings.leading_args.clone()),
        }
    }

    /// The program `settings` name, as the file [`ExecutableSetup::discovered`]
    /// finds: a bare `claude` in the user's program folders before `PATH`. A
    /// host started at sign-in may have no such folder on its `PATH`, so
    /// running the bare name would miss the `claude` setup reports as found.
    /// The name as it is where nothing is found, for the OS to refuse.
    fn found_program(&self) -> OsString {
        self.discovered()
            .map_or_else(|| self.settings.program.clone(), PathBuf::into_os_string)
    }

    /// `claude` with `args` after its leading ones, as the OS has to start
    /// it: a batch-file install on Windows goes through `cmd.exe`.
    fn program(&self, args: Vec<OsString>) -> Program {
        let (program, leading) = self.command();
        let args: Vec<OsString> = leading.into_iter().chain(args).collect();
        launcher::Native.resolve(&program, &args)
    }

    fn session_env(&self) -> Vec<(OsString, OsString)> {
        if self.settings.pass_config_dir {
            vec![(
                "CLAUDE_CONFIG_DIR".into(),
                self.settings.config_dir.clone().into_os_string(),
            )]
        } else {
            Vec::new()
        }
    }

    fn sessions_dir(&self) -> PathBuf {
        self.settings.config_dir.join("sessions")
    }

    /// Composes one launch, new or resumed.
    fn compose(&self, launch: Composed<'_>, folder: &LaunchFolder) -> Result<Launch> {
        let Composed {
            cwd,
            name,
            prompt,
            resume,
            composition,
        } = launch;
        if let Some(effort) = &composition.effort
            && !efforts().contains(effort)
        {
            return Err(Error::Refused(format!(
                "Claude Code has no effort level {effort}: it takes {}. Choose one of those.",
                efforts()
                    .iter()
                    .map(EffortLevel::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        // An untested version is not a launch warning: Settings, `floti
        // doctor` and `floti setup` show it.
        let mut warnings = Vec::new();

        let overlays: Vec<PathBuf> = existing(&composition.overlays, |path| {
            warnings.push(format!(
                "Project skipped: {} is not there any more.",
                path.display()
            ));
        });
        let built = overlay::build_overlays(&overlays, cwd, folder, &mut warnings)?;

        // The workspace's and the project's instructions Claude Code does not
        // read itself, then the agent's own section and Floti's own (a
        // child's, the `floti agent` guide) after that: written even with no
        // overlays, and never typed to the session.
        let shipped = shipped_skills::write(folder, composition)?;
        let layer = PortableLayer::new(built.layer_projects(), cwd).with_shipped(shipped.as_ref());
        let instructions = launch_instructions(self, &layer, composition);
        let instructions_file = match &instructions {
            Some(text) => Some(folder.write("instructions.md", text)?),
            None => {
                let none_had_any = built
                    .overlays
                    .iter()
                    .all(|overlay| overlay.project.instruction_files().next().is_none());
                if !built.overlays.is_empty() && none_had_any {
                    warnings.push("None of the projects has a CLAUDE.md or AGENTS.md.".to_owned());
                }
                None
            }
        };
        // Where the host gave the launch `floti hook`, the hook binding has
        // written the whole file, hooks and all, already.
        let settings_file = folder.path().join(SETTINGS_FILE);
        if !settings_file.is_file() {
            folder.write(SETTINGS_FILE, LAUNCH_SETTINGS)?;
        }

        let extra_folders = existing(&composition.extra_folders, |path| {
            warnings.push(format!(
                "Folder skipped: {} is not there any more.",
                path.display()
            ));
        });

        self.check_rules(&composition.tool_lists())?;
        let registration = self.tool_arguments(composition, folder, true)?;
        let permission_args = composition
            .permission_mode
            .map(|mode| self.arguments(mode))
            .unwrap_or_default();
        let session_id = match resume {
            Some(id) => id.to_owned(),
            None => super::new_conversation_id(),
        };
        let plugin_dirs: Vec<PathBuf> = built
            .all()
            .map(|overlay| overlay.dir.clone())
            .chain(shipped.map(|shipped| shipped.plugin))
            .collect();
        let args = argv::build(&argv::Argv {
            extra_folders: &extra_folders,
            resume,
            name,
            plugin_dirs: &plugin_dirs,
            instructions_file: instructions_file.as_deref(),
            settings_file: Some(&settings_file),
            session_id: Some(&session_id),
            tool_args: &registration.args,
            model: composition.model.as_deref(),
            effort: composition.effort.as_ref(),
            permission_args: &permission_args,
            agent: composition.agent.as_deref(),
            remote_control: composition
                .remote_control
                .as_deref()
                .filter(|name| !name.trim().is_empty()),
            prompt,
        });

        let program = self.program(args);
        let mut env = self.session_env();
        env.extend(registration.env);
        env.extend(program.env);
        Ok(Launch {
            spec: LaunchSpec {
                program: program.program,
                args: program.args,
                cwd: cwd.to_path_buf(),
                env,
                conversation_id: Some(session_id),
                launch_folder: Some(folder.path().to_path_buf()),
            },
            // The projects composed in: the folder's own skills are its own.
            overlays: built
                .overlays
                .iter()
                .map(|overlay| overlay.name.clone())
                .collect(),
            composed_instructions: instructions.is_some(),
            warnings,
            not_taken: layer.not_taken(&self.workspace()),
            first_message: None,
        })
    }
}

/// One launch's inputs, new or resumed.
struct Composed<'a> {
    cwd: &'a Path,
    name: &'a str,
    prompt: Option<&'a str>,
    resume: Option<&'a str>,
    composition: &'a Composition,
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

impl AgentBackend for ClaudeCodeBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Claude Code"
    }

    fn launch(&self, request: &LaunchRequest, folder: &LaunchFolder) -> Result<Launch> {
        self.compose(
            Composed {
                cwd: &request.folder,
                name: &request.name,
                prompt: request.prompt.as_deref(),
                resume: None,
                composition: &request.composition,
            },
            folder,
        )
    }

    fn resumer(&self) -> Option<&dyn Resumer> {
        Some(self)
    }

    fn status(&self) -> Option<&dyn StatusSource> {
        Some(self)
    }

    /// Its rules are Floti's, decided by `floti hook` from the per-launch
    /// settings file. Its status stays on its own session records: a turn
    /// ended by Esc at a prompt fires no hook event.
    fn hook(&self) -> Option<&dyn HookBinding> {
        Some(self)
    }

    fn agent_tools(&self) -> Option<&dyn AgentTools> {
        Some(self)
    }

    fn remote_control(&self) -> bool {
        true
    }

    fn permissions(&self) -> Option<&dyn Permissions> {
        Some(self)
    }

    fn history(&self) -> Option<&dyn HistorySource> {
        Some(self)
    }

    fn live_conversations(&self) -> Option<&dyn LiveConversations> {
        Some(self)
    }

    fn config(&self) -> Option<&dyn ConfigSource> {
        Some(self)
    }

    fn commands(&self) -> Option<&dyn AgentCommands> {
        Some(self)
    }

    fn sign_in(&self) -> Option<&dyn SignInCheck> {
        Some(self)
    }

    fn background(&self) -> Option<&dyn BackgroundSessions> {
        Some(self)
    }

    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        Some(self)
    }

    /// `.credentials.json`, and every `<pid>.<hash>.key` beside the session
    /// records, found by name from a listing that opens none of them.
    fn credential_paths(&self) -> Vec<PathBuf> {
        let mut paths = vec![self.settings.config_dir.join(".credentials.json")];
        if let Ok(entries) = std::fs::read_dir(self.sessions_dir()) {
            let mut keys: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| status::is_session_key(path))
                .collect();
            keys.sort();
            paths.extend(keys);
        }
        paths
    }

    fn tested_range(&self) -> Option<TestedVersions> {
        Some(TESTED_VERSIONS)
    }

    /// The aliases `--model` takes, each naming the newest model of its
    /// family.
    fn models(&self) -> Vec<String> {
        MODELS.iter().map(|&model| model.to_owned()).collect()
    }

    /// Its five levels, each passed with `--effort`.
    fn efforts(&self) -> Vec<EffortLevel> {
        efforts()
    }

    /// The composed instructions (an agent's body a headed section of them)
    /// are a file `--append-system-prompt-file` passes; skills are plugin
    /// folders `--plugin-dir` passes, linked to the real ones.
    fn portable(&self) -> Option<PortableDelivery> {
        Some(PortableDelivery {
            instructions: Delivery::Text,
            skills: Delivery::Folder,
        })
    }

    /// Claude Code moves a long tool call to the background, has MCP tools,
    /// and supports MCP tasks from [`MCP_TASKS_FROM`] on, by the version the
    /// installed executable reports. A version that cannot be read is not
    /// taken to support them.
    fn tool_support(&self) -> ToolSupport {
        ToolSupport {
            backgrounds_long_calls: true,
            keeps_long_calls: false,
            background_command_wakes: true,
            mcp_tasks: self
                .version_check()
                .version()
                .is_some_and(|version| version >= MCP_TASKS_FROM),
            mcp_tools: self.agent_tools().is_some(),
        }
    }

    /// Claude Code's own SendMessage reaches another session on the same
    /// computer between its tool calls. Floti delivers nothing through it:
    /// the socket it uses is documented for a session's own hooks and
    /// commands, and a message there arrives as another session's, under
    /// that session's own rules for messages, not as its user's next turn.
    fn messaging_guidance(&self) -> Option<&'static str> {
        Some(CLAUDE_CODE_MESSAGING)
    }

    /// A bracketed paste, submitted by Enter (CR) after [`INPUT_PAUSE`], and
    /// stopped by Escape; its turns show within [`TURN_SHOWS_WITHIN`]. At its
    /// permission prompt Enter takes the first choice, yes to this one call,
    /// and Escape denies it. In a plan approval and a question the first
    /// choice is something else, so neither is among the tools. No hook runs
    /// for its other dialogs, the sandbox's for the network among them, and
    /// its record waits on them under other words than a permission prompt's.
    ///
    /// Entered during a turn, a message waits in Claude Code's own queue for
    /// the running tool call. Ctrl+X Ctrl+S has it read at once: what runs
    /// goes on in the background, and an answer being written is cut off.
    /// Where the user has bound the chord to something else, the message is
    /// still in that queue. Ctrl+X by itself does nothing: it begins a chord,
    /// which Claude Code drops when no key of one follows within
    /// [`CHORD_LAPSES_AFTER`].
    fn input(&self) -> Option<AgentInput> {
        Some(
            AgentInput::bracketed(b"\r", Some(b"\x1b"), INPUT_PAUSE, TURN_SHOWS_WITHIN)
                .during_a_turn(
                    b"\r",
                    Some(Chord {
                        keys: vec![b"\x18".to_vec(), b"\x13".to_vec()],
                        lapses_after: CHORD_LAPSES_AFTER,
                    }),
                )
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
}

/// How Claude Code takes a workspace. It reads `CLAUDE.md` and `AGENTS.md`
/// itself; the portable skills and its own `.claude` skills, commands,
/// subagents and workflows come through the overlay. Every other agent's own
/// folder is not taken. What it keeps in a project is its `.claude/` (and the
/// settings and hooks in it), `CLAUDE.md` and the project's `.mcp.json`.
pub fn workspace_support() -> WorkspaceSupport {
    WorkspaceSupport::taking(
        ["CLAUDE.md", "AGENTS.md"],
        [
            WorkspacePart::Instructions,
            WorkspacePart::Skills,
            WorkspacePart::ClaudeSkills,
            WorkspacePart::Commands,
            WorkspacePart::Subagents,
            WorkspacePart::Workflows,
        ],
    )
    .keeping([
        ".claude/",
        "CLAUDE.md",
        ".claude/settings.json",
        ".claude/settings.local.json",
        ".claude/hooks/",
        ".mcp.json",
    ])
}

impl Resumer for ClaudeCodeBackend {
    /// `--resume <id>` in the folder history recorded, with this launch's
    /// overlays, agent tools and settings file, and never `-n` or
    /// `--session-id`. A prompt is passed behind `--` as the next turn.
    fn resume(&self, request: &ResumeRequest, folder: &LaunchFolder) -> Result<Launch> {
        if request.conversation_id.trim().is_empty() {
            return Err(Error::backend(&self.id, "resume a conversation with no id"));
        }
        self.compose(
            Composed {
                cwd: &request.folder,
                name: "",
                prompt: request.prompt.as_deref(),
                resume: Some(&request.conversation_id),
                composition: &request.composition,
            },
            folder,
        )
    }

    fn command(&self) -> &'static str {
        "claude --resume"
    }
}

/// `claude --bg` sessions: `claude attach <job>` shows one in a terminal and
/// `claude stop <job>` ends it, keeping its conversation. Its records say
/// which sessions are these (`status::parse_record`).
impl BackgroundSessions for ClaudeCodeBackend {
    fn attach(&self, job: &str) -> AgentCommand {
        self.own_command(["attach", job])
    }

    fn stop(&self, job: &str) -> AgentCommand {
        self.own_command(["stop", job])
    }
}

impl ClaudeCodeBackend {
    /// `claude` with `args` after its leading ones, and the variables every
    /// launch of it carries, before the OS's way of starting it.
    fn own_command<const N: usize>(&self, args: [&str; N]) -> AgentCommand {
        let (program, leading) = self.command();
        AgentCommand {
            program,
            args: leading
                .into_iter()
                .chain(args.into_iter().map(OsString::from))
                .collect(),
            env: self.session_env(),
        }
    }
}

impl StatusSource for ClaudeCodeBackend {
    fn status(&self, session: &SessionRef) -> Knowable<Option<SessionActivity>> {
        status::status(&self.sessions_dir(), self.tree.as_ref(), session)
    }

    fn registry(&self) -> Knowable<Vec<super::LiveRecord>> {
        status::registry(&self.sessions_dir(), self.tree.as_ref())
    }
}

impl ClaudeCodeBackend {
    /// A launch's tool arguments: `--strict-mcp-config` for an unattended
    /// launch; one `--mcp-config` file in the launch folder naming each
    /// family with the session's bearer token; then `--disallowedTools`
    /// holding the agent's deny rules as Claude Code spells them
    /// ([`deny_backstop`]) and, for a launch (`launch`), the deny of every
    /// write into the launch folder. Each flag is left out when it would
    /// hold nothing.
    /// The last two are variadic, so they come in that order before the next
    /// flag (see `argv`).
    ///
    /// What a launch allows (each family's read-only tools and named shell
    /// commands, and the agent's allowed tools) is `floti hook`'s to decide,
    /// from the launch's rules, and never a flag. The deny rules are the
    /// hook's too; they are also passed as flags because a hook that cannot
    /// run at all (no `floti` where the settings name it) is to Claude Code
    /// an error it goes on past, under its own mode and rules. A deny flag
    /// is never looser than the hook's deny, and Claude Code applies it
    /// whatever a hook answers.
    ///
    /// `--strict-mcp-config` makes the session load the servers its
    /// `--mcp-config` names and no others: not the project's `.mcp.json`,
    /// whose servers Claude Code asks a person to approve once per folder
    /// before the first turn, and every agent worktree is a new folder. A
    /// session a person starts keeps loading the project's servers.
    fn tool_arguments(
        &self,
        composition: &Composition,
        folder: &LaunchFolder,
        launch: bool,
    ) -> Result<Registration> {
        let servers = &composition.agent_tools;
        let mut args: Vec<OsString> = Vec::new();
        if composition.unattended {
            args.push("--strict-mcp-config".into());
        }
        if !servers.is_empty() {
            let mut document = serde_json::Map::new();
            for server in servers {
                document.insert(
                    server.name.clone(),
                    serde_json::json!({
                        "type": "http",
                        "url": server.url,
                        "headers": { "Authorization": format!("Bearer {}", server.token) },
                    }),
                );
            }
            let json = serde_json::json!({ "mcpServers": document });
            let file = folder.write("mcp.json", serde_json::to_vec_pretty(&json).expect("json"))?;
            args.extend(["--mcp-config".into(), file.into_os_string()]);
        }
        // The launch folder's own deny, which the launch's rules end with,
        // so the agent cannot rewrite them even without the hook.
        let own = folder.path().to_string_lossy();
        let own = format!("{}/**", claude_path(own.trim_end_matches(['\\', '/'])));
        let denied: Vec<OsString> = composition
            .disallowed_tools
            .iter()
            .flat_map(|rule| deny_backstop(rule))
            .chain(launch.then(|| format!("{WRITE_PATH_TOOL}({own})")))
            .map(OsString::from)
            .collect();
        if !denied.is_empty() {
            args.push("--disallowedTools".into());
            args.extend(denied);
        }
        Ok(Registration {
            args,
            env: Vec::new(),
        })
    }
}

/// `floti hook`, given as command hooks in the launch's settings file, which
/// every launch passes with `--settings`: Claude Code runs it at every one of
/// [`HOOK_EVENTS`], and reads nothing of it from its own config.
impl HookBinding for ClaudeCodeBackend {
    fn format(&self) -> &'static dyn EventFormat {
        &hook::ClaudeCodeFormat
    }

    /// Writes the settings file, hooks and all, which the launch then
    /// passes: no argument or variable of its own.
    fn give(&self, hook: &HookCommand, folder: &LaunchFolder) -> Result<Registration> {
        folder.write(SETTINGS_FILE, launch_settings(Some(hook)))?;
        Ok(Registration::default())
    }

    /// Its plugin folders link to the projects' skills, so it may name one by
    /// either path.
    fn skill_folders(
        &self,
        cwd: &Path,
        launch_folder: &Path,
        overlays: &[PathBuf],
    ) -> Vec<(PathBuf, PathBuf)> {
        overlay::skill_folders(cwd, launch_folder, overlays)
    }
}

/// The rule names Floti's grammar gives its own kinds.
const FLOTI_KINDS: [&str; 5] = ["read(", "write(", "command(", "web(", "tool("];

/// The tools a write rule on every path is spelled for in Claude Code's own
/// rules, each named, so the deny holds for every tool that writes a file.
const WRITE_TOOLS: [&str; 3] = ["Edit", "Write", "NotebookEdit"];

/// The one tool a write rule on a path is spelled for. Claude Code applies
/// an `Edit(<path>)` rule to every built-in tool that edits files (`Write`
/// and `NotebookEdit` too), in every tested version, and from 2.1.346 it
/// warns at the top of the session that a `Write(<path>)` or
/// `NotebookEdit(<path>)` deny never matches.
const WRITE_PATH_TOOL: &str = "Edit";

/// A deny rule as Claude Code's own `--disallowedTools` spells it, for the
/// backstop that still refuses when floti cannot start (Claude Code takes a
/// hook that fails to start as a non-blocking error). A Claude Code allow
/// rule never beats them, so each refuses what the Floti rule refuses.
///
/// A rule written in Claude Code's spelling is passed as it was written, as
/// it always was. One in Floti's grammar is spelled in Claude Code's: a read
/// as `Read`, a write as `Edit` alone ([`WRITE_PATH_TOOL`]), with the path
/// in Claude Code's form ([`claude_path`]), or as `Edit`, `Write` and
/// `NotebookEdit` each when the path is `**`; a command
/// by its leading words; the web by search, fetch or one host; and a tool by
/// its name. A pattern Claude Code's rules cannot hold is left to the hook
/// alone.
pub fn deny_backstop(rule: &str) -> Vec<String> {
    let rule = rule.trim();
    let Ok(parsed) = Rule::parse(rule) else {
        return Vec::new();
    };
    if !FLOTI_KINDS.iter().any(|kind| rule.starts_with(kind)) {
        return vec![rule.to_owned()];
    }
    let shown = parsed.to_string();
    let subject = shown
        .split_once('(')
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .unwrap_or_default();
    let plain = |text: &str| !text.contains('*');
    let one = |text: String| vec![text];
    match parsed.kind() {
        Kind::Read => path_rules(&["Read"], subject),
        Kind::Write if subject == "**" => path_rules(&WRITE_TOOLS, subject),
        Kind::Write => path_rules(&[WRITE_PATH_TOOL], subject),
        Kind::Command => match subject.strip_suffix(" *") {
            _ if subject == "*" => one("Bash".to_owned()),
            Some(words) if plain(words) => one(format!("Bash({words}:*)")),
            None if plain(subject) => one(format!("Bash({subject})")),
            _ => Vec::new(),
        },
        Kind::Web => match subject {
            "*" => vec!["WebFetch".to_owned(), "WebSearch".to_owned()],
            "search" => one("WebSearch".to_owned()),
            "fetch" => one("WebFetch".to_owned()),
            host if plain(host) => one(format!("WebFetch(domain:{host})")),
            _ => Vec::new(),
        },
        Kind::Tool => match subject.split_once('/') {
            Some((server, "*")) if plain(server) => one(format!("mcp__{server}")),
            Some((server, tool)) if plain(server) && plain(tool) => {
                one(format!("mcp__{server}__{tool}"))
            }
            None if plain(subject) => one(subject.to_owned()),
            _ => Vec::new(),
        },
    }
}

/// `tools` each with `path`, a Floti path pattern, as Claude Code spells a
/// rule on it: the bare tool for `**`, nothing for a path its rule syntax
/// cannot hold.
fn path_rules(tools: &[&str], path: &str) -> Vec<String> {
    if path == "**" {
        return tools.iter().map(|tool| (*tool).to_owned()).collect();
    }
    if path.contains(')') {
        return Vec::new();
    }
    let path = claude_path(path);
    tools.iter().map(|tool| format!("{tool}({path})")).collect()
}

/// A Floti path pattern in the form Claude Code's path rules read: an
/// absolute path begins `//` (`/` alone is its project root), a Windows one
/// with its drive as the first folder (`C:\work` is `//c/work`, as Claude
/// Code matches it), with forward slashes; `~/`, `./` and a bare pattern
/// mean the same in both.
pub fn claude_path(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    let bytes = slashed.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = slashed[2..].trim_start_matches('/');
        return format!("//{drive}/{rest}");
    }
    if slashed.starts_with('/') && !slashed.starts_with("//") {
        return format!("/{slashed}");
    }
    slashed
}

impl AgentTools for ClaudeCodeBackend {
    /// The families' arguments alone: see `tool_arguments`.
    fn register(&self, servers: &[AgentToolServer], folder: &LaunchFolder) -> Result<Registration> {
        self.tool_arguments(
            &Composition {
                agent_tools: servers.to_vec(),
                ..Composition::default()
            },
            folder,
            false,
        )
    }

    fn tool_rule(&self, server: &str, tool: &str) -> String {
        format!("mcp__{server}__{tool}")
    }

    /// `Bash(<command>:*)`: the command and any arguments after it, and
    /// nothing named by a shorter prefix.
    fn command_rule(&self, command: &str) -> String {
        format!("Bash({command}:*)")
    }
}

impl Permissions for ClaudeCodeBackend {
    fn arguments(&self, mode: PermissionMode) -> Vec<OsString> {
        vec![
            "--permission-mode".into(),
            argv::permission_mode_name(mode).into(),
        ]
    }

    /// Every mode has a name for `--permission-mode`, Auto Claude Code's own
    /// judge among them. A tool rule is `floti hook`'s to decide, so it is
    /// one Floti's grammar reads, in Floti's spelling or Claude Code's.
    fn can_enforce(&self, rule: &ToolRule) -> bool {
        match rule {
            ToolRule::PermissionMode(_) => true,
            ToolRule::AllowedTool(tool) | ToolRule::DisallowedTool(tool) => {
                Rule::parse(tool).is_ok()
            }
        }
    }
}

/// The settings files a session in `cwd` reads, the one that decides first.
/// One that is not JSON is passed over, as Claude Code does; `None` where one
/// is there and cannot be read, whose settings are not known.
fn settings_values(cwd: &Path, config_dir: &Path) -> Option<Vec<Value>> {
    let mut values = Vec::new();
    for (_, file) in settings_files(cwd, config_dir) {
        match std::fs::read(&file) {
            Ok(text) => values.extend(serde_json::from_slice(&text)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
    }
    Some(values)
}

impl LiveConversations for ClaudeCodeBackend {
    fn root(&self) -> PathBuf {
        history::projects_dir(&self.settings.config_dir)
    }

    fn records(&self, conversation_id: &str) -> Result<Vec<PathBuf>> {
        history::records(&self.settings.config_dir, conversation_id)
    }

    fn reader(&self, _conversation_id: &str, _file: &Path) -> Box<dyn RecordReader> {
        Box::<live::Reader>::default()
    }

    fn reader_at(&self, _: &str, _: &Path, _: LineAt) -> Option<Box<dyn RecordReader>> {
        Some(Box::new(live::Reader::within()))
    }

    fn counted(&self, using: ModelUse, version: Option<&str>, launched: &LaunchedWith) -> ModelUse {
        let ModelUse {
            model: Some(model),
            context: Some(context),
        } = &using
        else {
            return using;
        };
        let told = launched.folder.as_deref().and_then(read_context);
        let window = settings_values(&launched.cwd, &self.settings.config_dir).and_then(|files| {
            let from = window::Sources {
                told: told.as_ref(),
                env: &|name| std::env::var(name).ok(),
                argv: &launched.argv,
                settings: &files,
            };
            window::counted_against(model, context.window, version, &from)
        });
        ModelUse {
            context: Some(ContextUse {
                // One that holds more is not of that size.
                window: window.filter(|window| context.tokens <= *window),
                ..*context
            }),
            ..using
        }
    }
}

impl HistorySource for ClaudeCodeBackend {
    fn conversations(&self) -> Result<Vec<Conversation>> {
        history::conversations(&self.settings.config_dir)
    }

    fn listed(&self) -> Result<Vec<Listed>> {
        history::listed(&self.settings.config_dir)
    }

    fn read_on(&self, listed: &Listed, held: Option<Reading>) -> Result<Option<ReadOn>> {
        Ok(history::read_on(&listed.file, held))
    }

    fn transcript(&self, conversation_id: &str) -> Result<Option<Transcript>> {
        history::transcript(&self.settings.config_dir, conversation_id)
    }

    fn holds(&self, conversation_id: &str) -> Result<bool> {
        history::holds(&self.settings.config_dir, conversation_id)
    }

    fn prompt_record(&self) -> Option<&dyn PromptRecord> {
        Some(self)
    }
}

/// `history.jsonl`, the prompt record the history list is built from.
impl PromptRecord for ClaudeCodeBackend {
    fn prompt_file(&self) -> PathBuf {
        prompts::history_file(&self.settings.config_dir)
    }

    fn prompts_since(&self, offset: u64) -> PromptTail {
        prompts::read_since(&self.prompt_file(), offset)
    }
}

impl ConfigSource for ClaudeCodeBackend {
    fn config_files(&self, project: Option<&Path>) -> Result<Vec<ConfigFile>> {
        config::config_files(&self.settings.config_dir, project, &self.credential_paths())
    }

    fn agent_config(&self) -> Option<crate::agent_config::AgentConfig> {
        Some(ClaudeCodeBackend::agent_config(self))
    }

    fn effective_view(
        &self,
        input: &crate::agent_config::EffectiveInput,
    ) -> Option<floti_protocol::channels::workspace::EffectiveView> {
        Some(crate::agent_config::effective_view(
            self,
            &ClaudeCodeBackend::agent_config(self),
            input,
        ))
    }

    /// Everything in `~/.claude` has its place in a project's `.claude`.
    fn in_project(&self, rel_path: &str) -> Option<String> {
        Some(format!(".claude/{rel_path}"))
    }
}

impl SignInCheck for ClaudeCodeBackend {
    fn signed_in(&self) -> SignIn {
        sign_in::signed_in(&self.settings.config_dir, self.settings.sign_in_var)
    }

    /// Claude Code signs in from its own prompt.
    fn sign_in_command(&self) -> &str {
        "claude"
    }
}

/// `claude` as setup finds it: a bare name in the user's program folders
/// first, then on `PATH`; a path where it names one.
impl ExecutableSetup for ClaudeCodeBackend {
    fn discovered(&self) -> Option<PathBuf> {
        let program = &self.settings.program;
        let bare =
            Path::new(program).components().count() == 1 && !Path::new(program).is_absolute();
        if bare
            && let Some(found) = self
                .settings
                .search_first
                .iter()
                .find_map(|folder| launcher::Native.find(folder.join(program).as_os_str()))
        {
            return Some(found);
        }
        launcher::Native.find(program)
    }

    /// What that executable says, kept while the file it runs is unchanged
    /// and asked again once it changes, as a launch's check keeps it: setup,
    /// doctor and a launch's warning hear the same answer, and asking twice
    /// runs it once.
    fn version(&self, chosen: Option<&Path>) -> Option<String> {
        let (program, leading) = match chosen {
            Some(chosen) => (chosen.as_os_str().to_owned(), Vec::new()),
            None => (self.found_program(), self.settings.leading_args.clone()),
        };
        self.said_version(&program, &leading)
    }

    fn version_command(&self) -> &str {
        "claude --version"
    }

    fn use_executable(&self, chosen: Option<PathBuf>) {
        // A different executable answers for itself: its version is kept
        // for its own path and file.
        *self.chosen.write().unwrap_or_else(PoisonError::into_inner) = chosen;
    }

    fn config_dir(&self) -> Option<PathBuf> {
        Some(self.settings.config_dir.clone())
    }

    fn fixes(&self, shell: ShellFamily) -> ExecutableFixes {
        fixes(shell, self.settings.search_first.clone())
    }
}
