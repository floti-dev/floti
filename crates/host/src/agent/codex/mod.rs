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
//!   launch allows up front is marked `approval_mode = "approve"`.
//! - Codex reads `AGENTS.md` and `.agents/skills` itself, walking from its
//!   project's root down to its working folder. Inside a workspace the root
//!   is the workspace (`project_root_markers` names its manifest); elsewhere
//!   it is the repository (`.git`), else the working folder alone
//!   ([`walk_root`]). Whatever that walk does not reach (another project's
//!   instructions and skills, an agent's body, Floti's own sections) goes as
//!   `developer_instructions`.
//! - Its status is the OSC 7501 reports it writes itself
//!   ([`StatusOrigin::OwnReports`]); the hook's record names its
//!   conversation, which Codex picks and the hook's `SessionStart` reports.
//! - A conversation reopens with `codex resume <id> -C <folder>` and this
//!   launch's options, and History reads Codex's rollouts ([`history`]).
//!
//! On Windows Codex is an npm shim (`codex.cmd`), which the platform
//! launcher runs as Node on its script, so no argument passes through
//! `cmd.exe`. Its credentials (`auth.json` and `.sandbox-secrets`) are
//! named in [`AgentBackend::credential_paths`] and never opened.

pub mod argv;
pub mod history;
pub mod hook;
pub mod server_name;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{PoisonError, RwLock};
use std::time::Duration;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::{BackendId, WorkspacePart, WorkspaceSupport};
use toml::Value;

use super::rules::Rule;
use super::workspace::{PortableLayer, launch_instructions};
use super::{
    AgentBackend, AgentInput, AgentToolServer, AgentTools, Composition, Delivery, EventFormat,
    ExecutableFixes, ExecutableSetup, HistorySource, HookBinding, HookCommand, Launch,
    LaunchFolder, LaunchRequest, LaunchSpec, Permissions, PortableDelivery, Registration,
    ResumeRequest, Resumer, StatusOrigin, TestedVersions, ToolRule, Transcript, Version,
};
use crate::agent_cli::TOKEN_VAR;
use crate::platform::command_shell::{Native as NativeShell, ShellFamily};
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, Program, ProgramLauncher};
use crate::workspace::discovery::scan::manifest_of;
use crate::workspace::discovery::suggest::find_enclosing_workspace;
use crate::{Error, Result};

/// The backend's id.
pub const ID: &str = "codex";

/// The versions this backend was tested against: 0.174.0, the version the
/// proof was recorded on.
pub const TESTED_VERSIONS: TestedVersions = TestedVersions {
    min: Version(0, 174, 0),
    below: Version(0, 175, 0),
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

/// How long its reports may take to show the turn a submit key began: a
/// chosen default.
pub const TURN_SHOWS_WITHIN: Duration = Duration::from_secs(2);

/// The most a Codex command line may hold, in UTF-16 units: Windows starts no
/// program whose command line is longer than 32,767, and the program and
/// its script come before the arguments.
const MAX_COMMAND_LINE: usize = 30_000;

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
}

impl CodexBackend {
    pub fn new(settings: CodexSettings) -> Self {
        Self {
            id: BackendId::new(ID),
            settings,
            chosen: RwLock::new(None),
        }
    }

    pub fn settings(&self) -> &CodexSettings {
        &self.settings
    }

    /// The executable launched now: the one the user chose, else the one
    /// setup finds, else the bare name for the OS to refuse.
    fn executable_now(&self) -> OsString {
        self.chosen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or_else(|| self.discovered())
            .map_or_else(|| self.settings.program.clone(), PathBuf::into_os_string)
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
        let overlays = existing(&composition.overlays, |path| {
            warnings.push(format!(
                "Overlay skipped - {} is not there any more.",
                path.display()
            ));
        });
        let extra_folders = existing(&composition.extra_folders, |path| {
            warnings.push(format!(
                "Access directory skipped - {} is not there any more.",
                path.display()
            ));
        });
        let walk = walk_root(cwd);
        let layer = PortableLayer::read(&overlays, cwd).walked_from(walk.root.clone());
        let instructions = launch_instructions(self, &layer, composition);

        self.check_rules(&composition.tool_lists())?;
        let registration = self.tool_arguments(&composition.agent_tools, composition)?;
        let permission_args = composition
            .permission_mode
            .map(argv::permission_args)
            .unwrap_or_default();
        let args = argv::build(&argv::Argv {
            resume: resume.map(|conversation_id| argv::Resume {
                conversation_id,
                folder: cwd,
            }),
            extra_folders: &extra_folders,
            root_markers: walk.marker.as_deref(),
            developer_instructions: instructions.as_deref(),
            tool_args: &registration.args,
            permission_args: &permission_args,
            model: composition.model.as_deref(),
            prompt,
        });
        let program = self.program(&args);
        let length: usize = std::iter::once(&program.program)
            .chain(&program.args)
            .map(|arg| arg.to_string_lossy().encode_utf16().count() + 3)
            .sum();
        if length > MAX_COMMAND_LINE {
            return Err(Error::Refused(format!(
                "Codex cannot be started with this session's instructions: Floti gives them on its command line, and with them it would be {length} characters long, past the {MAX_COMMAND_LINE} a command line may hold."
            )));
        }
        let mut env = self.session_env();
        env.extend(registration.env);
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
        })
    }

    /// The overrides that register `servers` for one launch, and the
    /// variable holding the session's token: each family's URL and the name
    /// of that variable, then `approval_mode = "approve"` for each tool the
    /// launch allows up front, the family's read-only tools and those
    /// `composition`'s allow rules name one by one.
    fn tool_arguments(
        &self,
        servers: &[AgentToolServer],
        composition: &Composition,
    ) -> Result<Registration> {
        let mut args = Vec::new();
        let Some(token) = servers.first().map(|server| server.token.clone()) else {
            return Ok(Registration::default());
        };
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

    /// Its own OSC 7501 reports, with the hook naming its conversation.
    fn status_origin(&self) -> StatusOrigin {
        StatusOrigin::OwnReports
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

    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        Some(self)
    }

    /// `auth.json` and the sandbox's own secrets, `.sandbox-secrets`.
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

    /// The composed instructions go as `developer_instructions`; skills are
    /// the ones its own walk finds, and the index of the rest.
    fn portable(&self) -> Option<PortableDelivery> {
        Some(PortableDelivery {
            instructions: Delivery::Text,
            skills: Delivery::Walked,
        })
    }

    /// A bracketed paste, submitted by Enter (CR) after [`INPUT_PAUSE`], and
    /// stopped by Escape, which ends a turn as an interrupt.
    fn input(&self) -> Option<AgentInput> {
        Some(AgentInput::bracketed(
            b"\r",
            Some(b"\x1b"),
            INPUT_PAUSE,
            TURN_SHOWS_WITHIN,
        ))
    }

    /// It reads `AGENTS.md` itself, and the portable skills.
    fn workspace(&self) -> WorkspaceSupport {
        WorkspaceSupport::taking(
            ["AGENTS.md"],
            [WorkspacePart::Instructions, WorkspacePart::Skills],
        )
    }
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
impl HistorySource for CodexBackend {
    fn conversations(&self) -> Result<Vec<super::Conversation>> {
        history::conversations(&self.sessions_dir())
    }

    fn transcript(&self, conversation_id: &str) -> Result<Option<Transcript>> {
        history::transcript(&self.sessions_dir(), conversation_id)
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

    fn version(&self, chosen: Option<&Path>) -> Option<String> {
        let executable = chosen.map_or_else(|| self.executable_now(), |path| path.into());
        let program = launcher::Native.resolve(&executable, &["--version".into()]);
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
