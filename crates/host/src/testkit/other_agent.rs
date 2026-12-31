//! A second fake agent, shaped unlike Claude Code, and the backend that runs
//! it: the stand-in for any agent the host must not assume is Claude Code,
//! and the second backend the contract suite runs every scenario against.
//!
//! The fake CLI is `test/fake-agents/other-agent.mjs`, run under Node. Its
//! opening prompt is a positional argument, its agent tools come from its own
//! config flag and it reopens a conversation with `--continue`. It has no
//! permission flags: its rules are decided by `floti hook`, in Floti's own
//! event format, which it runs from a hooks file in the launch folder at
//! every point a real agent's hooks run, as Codex and Antigravity are bound.
//! Its status comes from the hook's record. Its backend, `other-agent`, has
//! MCP tools, moves no long call to the background and supports no MCP
//! tasks, and has no Auto of its own. It takes a workspace's portable layer
//! as text alone: instructions and the skill index in its instructions file,
//! and no agent's own folder.
//!
//! A host built with the `testkit` feature also offers it as a second backend
//! where its environment names a folder for it in
//! [`DRIVE_AGENT_ENV`](crate::session::env::DRIVE_AGENT_ENV), as a
//! `pnpm dev --drive` window's does ([`OtherAgentBackend::for_drive`]). There
//! it runs as an installed program, `other-agent`, chosen in the host's
//! settings the way Claude Code's is.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};

use floti_protocol::{BackendId, WorkspacePart, WorkspaceSupport};
use serde::Deserialize;

use super::{TestDirs, unique_name};
use crate::Result;
use crate::agent::hook::FlotiFormat;
use crate::agent::rules::{Effect, LaunchRules, RULES_FILE};
use crate::agent::shipped_skills;
use crate::agent::workspace::{PortableLayer, launch_instructions};
use crate::agent::{
    AgentBackend, AgentInput, AgentToolServer, AgentTools, Composition, Delivery, EventFormat,
    ExecutableFixes, ExecutableSetup, HookBinding, HookCommand, Launch, LaunchFolder,
    LaunchRequest, LaunchSpec, PortableDelivery, Registration, ResumeRequest, Resumer,
    StatusOrigin,
};
use crate::platform::command_shell::ShellFamily;
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, ProgramLauncher};
use crate::session::env::DRIVE_AGENT_ENV;

/// The variable naming the folder the fake keeps its conversations and run
/// logs in.
pub const OTHER_AGENT_HOME_VAR: &str = "OTHER_AGENT_HOME";

/// The pause its adapter declares between a paste and the submit key: not
/// Claude Code's.
pub const INPUT_PAUSE: Duration = Duration::from_millis(50);

/// How long its signals may take to show a turn, as its adapter declares it.
pub const TURN_SHOWS_WITHIN: Duration = Duration::from_secs(2);

/// The models its adapter lists.
pub const OTHER_AGENT_MODELS: [&str; 2] = ["small", "large"];

/// The models it lists in a drive window, for the model picker to be looked
/// at with a long list of several providers. Made up, but for how they are
/// spelled.
const DRIVE_MODELS: [&str; 24] = [
    "anthropic/claude-large",
    "anthropic/claude-medium",
    "anthropic/claude-small",
    "openai/gpt-large",
    "openai/gpt-medium",
    "openai/gpt-mini",
    "openai/gpt-codex",
    "openai/gpt-codex-mini",
    "google/gemini-pro",
    "google/gemini-flash",
    "google/gemini-flash-lite",
    "mistral/mistral-large-latest",
    "mistral/codestral-latest",
    "router/anthropic/claude-large",
    "router/openai/gpt-large",
    "router/deepseek/deepseek-chat-with-a-long-name-of-its-own:free",
    "router/qwen/qwen-coder",
    "router/meta/llama-instruct",
    "ollama/qwen2.5-coder:7b",
    "ollama/qwen2.5-coder:32b",
    "ollama/llama3.2:3b",
    "ollama/mistral:latest",
    "lmstudio/local-coder",
    "in-house",
];

/// The provider of the one whose id does not say it.
const DRIVE_PROVIDER: (&str, &str) = ("in-house", "Company");

/// The favorites among [`DRIVE_MODELS`].
const DRIVE_FAVORITES: [&str; 3] = [
    "ollama/qwen2.5-coder:7b",
    "anthropic/claude-large",
    "openai/gpt-codex",
];

/// The file in a launch folder naming the hook program, as its
/// `--hooks-config` takes it.
pub const HOOKS_FILE: &str = "hooks.json";

/// The file in a launch folder with the way to the local models, as `url` and
/// `token`. The fake asks them nothing; a test does.
pub const LOCAL_MODELS_FILE: &str = "local-models.json";

/// One server the fake loaded from its tools config.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OtherAgentServer {
    pub url: String,
    pub bearer: String,
}

/// One command a fake ran for a typed `/shell`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ShellRun {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    /// `None` while it runs.
    pub code: Option<i32>,
}

/// One bracketed paste a fake took as one block.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pasted {
    /// What was pasted, newlines and all.
    pub text: String,
    /// Whether the submit key arrived in the same read as the paste's end,
    /// which makes it part of the paste.
    pub with_submit: bool,
}

/// One run of its hook: the event, and what the hook answered (`allow`,
/// `ask`, `deny`, or `none` for no answer).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HookRun {
    pub event: String,
    pub answer: String,
    /// How each command it ran for the event ended.
    #[serde(default)]
    pub runs: Vec<HookEnd>,
}

/// How one run of a hook ended.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HookEnd {
    /// Its exit code, or `None` when it never ran or was ended.
    pub code: Option<i32>,
    pub stderr: String,
    /// Why it never ran or was ended.
    pub error: Option<String>,
}

/// One of its own tools, typed as `/act <kind> <target>`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Acted {
    /// `read`, `write`, `run` or `fetch`.
    pub kind: String,
    pub target: String,
    /// What its hook answered.
    pub answer: Option<String>,
    /// `ran`, `refused`, `allowed` (by a person) or `declined`; `None` while
    /// it is asked.
    pub outcome: Option<String>,
}

/// One call of an agent tool, typed as `/mcp <server> <tool> [json]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpCalled {
    pub server: String,
    pub tool: String,
    /// What its hook answered.
    pub answer: Option<String>,
    /// `None` until it is answered.
    pub is_error: Option<bool>,
    pub text: Option<String>,
}

/// What one run of the fake recorded.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherAgentRecord {
    /// This run's alone, where a later run can have its pid.
    pub run_id: String,
    pub pid: u32,
    /// Its arguments, without the program.
    pub argv: Vec<String>,
    /// The folder it ran in.
    pub cwd: String,
    pub conversation: String,
    /// Whether it reopened a conversation.
    pub resumed: bool,
    pub title: Option<String>,
    pub model: Option<String>,
    /// What its `--instructions-file` held, when it was given one.
    #[serde(default)]
    pub instructions: Option<String>,
    /// The launch folder it was told of (`FLOTI_LAUNCH_DIR`).
    #[serde(default)]
    pub launch_dir: Option<String>,
    /// Every run of its hook, in order.
    #[serde(default)]
    pub hooks: Vec<HookRun>,
    /// Every one of its own tools it was asked to use, in order.
    #[serde(default)]
    pub actions: Vec<Acted>,
    /// Every agent tool it called, in order.
    #[serde(default)]
    pub mcp_calls: Vec<McpCalled>,
    /// The servers its tools config named, by name.
    pub mcp_servers: BTreeMap<String, OtherAgentServer>,
    /// The prompt it started with.
    pub opening_prompt: Option<String>,
    /// Every line typed at its prompt, in order.
    pub received: Vec<String>,
    /// Every command a typed `/shell` ran, in order.
    #[serde(default)]
    pub shell: Vec<ShellRun>,
    /// Every bracketed paste it took, in order.
    #[serde(default)]
    pub pastes: Vec<Pasted>,
    /// The key that submitted each of `received`, in order.
    #[serde(default)]
    pub submit_keys: Vec<String>,
    /// Each line it took as a turn, in the order the turns ran.
    #[serde(default)]
    pub prompts: Vec<String>,
    /// Each line typed while a turn was running, which it took as the next
    /// turn once that one ended.
    #[serde(default)]
    pub queued: Vec<String>,
    /// How many times its stop key ended a turn.
    #[serde(default)]
    pub interrupts: u32,
    /// Each y or n pressed at its own prompt, in order.
    #[serde(default)]
    pub answers: Vec<String>,
    /// Whether it reads its terminal yet: until then what is typed waits in
    /// the terminal and a paste and the key after it arrive in one read.
    #[serde(default)]
    pub listening: bool,
    /// `None` while it runs.
    pub exit_code: Option<i32>,
}

impl OtherAgentRecord {
    /// The rules its launch wrote for `floti hook`, each in Floti's grammar:
    /// what it may do without asking, then what it may never do, less the
    /// deny every launch has on its own launch folder. `None` for a run that
    /// was given no hook.
    pub fn rules(&self) -> Option<(Vec<String>, Vec<String>)> {
        launch_rules_in(Path::new(self.launch_dir.as_deref()?))
    }
}

/// The rules the launch whose launch folder is `folder` wrote for `floti
/// hook`, each in Floti's grammar: what it may do without asking, then what
/// it may never do, less the deny every launch has on its own launch folder.
/// `None` where the folder holds no rules.
pub fn launch_rules_in(folder: &Path) -> Option<(Vec<String>, Vec<String>)> {
    let text = std::fs::read_to_string(folder.join(RULES_FILE)).ok()?;
    let rules = LaunchRules::from_json(&text).expect("rules Floti reads");
    let own = folder.file_name()?.to_string_lossy().into_owned();
    let spelled = |effect| -> Vec<String> {
        rules
            .rules
            .rules(effect)
            .iter()
            .map(ToString::to_string)
            .filter(|rule| !(rule.starts_with("write(") && rule.contains(&own)))
            .collect()
    };
    Some((spelled(Effect::Allow), spelled(Effect::Deny)))
}

/// The other fake agent CLI, keeping its state in a folder of a test's tree.
#[derive(Debug, Clone)]
pub struct OtherAgent {
    script: PathBuf,
    home: PathBuf,
}

impl OtherAgent {
    /// The fake, with a home folder of its own in `dirs`. It exits once the
    /// test process that owns `dirs` is gone.
    pub fn new(dirs: &TestDirs) -> Self {
        Self {
            script: script_path(),
            home: dirs.folder("other agent home"),
        }
    }

    /// The folder it keeps its conversations and run logs in.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// A backend that runs this agent.
    pub fn backend(&self) -> OtherAgentBackend {
        OtherAgentBackend {
            id: BackendId::new(OtherAgentBackend::ID),
            agent: self.clone(),
            tools: true,
            program: Program::Script,
        }
    }

    /// A backend whose program is not on this computer: a session on it
    /// fails to launch.
    pub fn backend_that_cannot_start(&self) -> OtherAgentBackend {
        OtherAgentBackend {
            id: BackendId::new(OtherAgentBackend::MISSING_ID),
            agent: self.clone(),
            tools: true,
            program: Program::Missing,
        }
    }

    /// A backend that runs this agent as one with no MCP tools: it is given no
    /// agent tools, whatever the host would offer, and reports what it does
    /// only through its program's own status (OSC 7501). Its rules are still
    /// decided by `floti hook`, so it can be a child.
    pub fn backend_without_tools(&self) -> OtherAgentBackend {
        OtherAgentBackend {
            id: BackendId::new(OtherAgentBackend::BARE_ID),
            agent: self.clone(),
            tools: false,
            program: Program::Script,
        }
    }

    /// Every run recorded so far, in pid order.
    pub fn records(&self) -> Vec<OtherAgentRecord> {
        let Ok(entries) = std::fs::read_dir(self.home.join("fake-agent")) else {
            return Vec::new();
        };
        let mut records: Vec<OtherAgentRecord> = entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                if path.extension()? != "json" {
                    return None;
                }
                serde_json::from_slice(&std::fs::read(path).ok()?).ok()
            })
            .collect();
        records.sort_by_key(|record| record.pid);
        records
    }

    /// The record of run `pid`, if it has written one.
    pub fn record(&self, pid: u32) -> Option<OtherAgentRecord> {
        let path = self.home.join("fake-agent").join(format!("{pid}.json"));
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// Waits up to `timeout` for a record of run `pid` that `done` accepts,
    /// and panics naming the last one seen when none does.
    pub fn wait_for_record(
        &self,
        pid: u32,
        timeout: Duration,
        done: impl Fn(&OtherAgentRecord) -> bool,
    ) -> OtherAgentRecord {
        let deadline = Instant::now() + timeout;
        loop {
            let record = self.record(pid);
            if let Some(record) = &record
                && done(record)
            {
                return record.clone();
            }
            assert!(
                Instant::now() < deadline,
                "the other fake agent's run {pid} did not record what was expected within {timeout:?}; last record: {record:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The fake script, with links resolved and without the `\\?\` form Node's
/// own folder reporting does not use.
fn script_path() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test")
        .join("fake-agents")
        .join("other-agent.mjs");
    let canonical = std::fs::canonicalize(&path).unwrap_or(path);
    match canonical.to_string_lossy().strip_prefix(r"\\?\") {
        Some(plain) => PathBuf::from(plain),
        None => canonical,
    }
}

/// What a backend running the other fake agent starts.
#[derive(Debug, Clone)]
enum Program {
    /// Its script under this computer's Node, as a test runs it.
    Script,
    /// A program that is not on this computer: the variant that cannot start.
    Missing,
    /// An installed program, as a drive window's host runs it: the one chosen
    /// in the host's settings, else [`OtherAgentBackend::PROGRAM`] on `PATH`.
    Installed(Arc<RwLock<Option<PathBuf>>>),
}

/// A backend that runs the other fake agent.
#[derive(Debug, Clone)]
pub struct OtherAgentBackend {
    id: BackendId,
    agent: OtherAgent,
    /// Whether it takes MCP tools. The variant that does not has none, and
    /// reports its status only through its program's own reports.
    tools: bool,
    program: Program,
}

impl OtherAgentBackend {
    pub const ID: &'static str = "other-agent";
    /// The id of the variant with no MCP tools.
    pub const BARE_ID: &'static str = "other-agent-bare";
    /// The id of the variant whose program is missing.
    pub const MISSING_ID: &'static str = "other-agent-missing";

    /// The program name `pnpm dev --drive` writes the fake as.
    pub const PROGRAM: &'static str = "other-agent";

    /// The fake as a second backend of a drive window's host: an installed
    /// program, keeping its conversations in the absolute folder `env` names
    /// in [`DRIVE_AGENT_ENV`]. `None` where it names none, or one that is not
    /// absolute, as a host started by anything but a drive window has.
    pub fn for_drive(env: &UserEnv) -> Option<Self> {
        let home = PathBuf::from(env.var(DRIVE_AGENT_ENV)?);
        if !home.is_absolute() {
            return None;
        }
        Some(Self {
            id: BackendId::new(Self::ID),
            agent: OtherAgent {
                script: script_path(),
                home,
            },
            tools: true,
            program: Program::Installed(Arc::default()),
        })
    }

    /// Whether it is a drive window's: the one that is an installed program.
    fn in_drive_window(&self) -> bool {
        matches!(self.program, Program::Installed(_))
    }

    /// The program a launch runs and what comes before the agent's own
    /// arguments, as the OS has to start it.
    fn command(&self, args: Vec<OsString>) -> launcher::Program {
        let script = || self.agent.script.clone().into_os_string();
        let (program, leading): (OsString, Vec<OsString>) = match &self.program {
            Program::Script => (super::node().into(), vec![script()]),
            Program::Missing => (
                "floti-test-program-that-is-not-installed".into(),
                vec![script()],
            ),
            // A batch-file install on Windows goes through `cmd.exe`.
            Program::Installed(chosen) => {
                let program = self.installed_program(chosen);
                return launcher::Native.resolve(&program, &args);
            }
        };
        launcher::Program {
            program,
            args: leading.into_iter().chain(args).collect(),
            env: Vec::new(),
        }
    }

    /// The installed program launched now: the one chosen, else the one
    /// found on `PATH`, else the bare name for the OS to refuse.
    fn installed_program(&self, chosen: &RwLock<Option<PathBuf>>) -> OsString {
        chosen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or_else(|| self.discovered())
            .map_or_else(|| Self::PROGRAM.into(), PathBuf::into_os_string)
    }

    fn spec(
        &self,
        cwd: &Path,
        conversation_args: Vec<OsString>,
        conversation_id: String,
        composition: &Composition,
        prompt: Option<&str>,
        folder: &LaunchFolder,
    ) -> Result<Launch> {
        // A rule Floti's grammar does not read is refused before anything is
        // written; the rest are the hook's to decide, from the launch folder.
        self.check_rules(&composition.tool_lists())?;
        let mut args = conversation_args;
        if let Some(model) = composition
            .model
            .as_deref()
            .filter(|model| !model.trim().is_empty())
        {
            args.extend(["--model".into(), model.into()]);
        }
        // The workspace's and the project's instructions, the skill index, an
        // agent's body and Floti's own sections, in that order, go in a file
        // of the launch's own, passed with the flag it has for that; none of
        // it is ever typed to the session. It reads no instruction file and
        // no skills folder itself. It has no effort setting, so a
        // composition's effort is not passed.
        let shipped = shipped_skills::write(folder, composition)?;
        let layer = PortableLayer::read(&composition.overlays, cwd).with_shipped(shipped.as_ref());
        if let Some(text) = launch_instructions(self, &layer, composition) {
            let file = folder.write("instructions.md", text)?;
            args.extend(["--instructions-file".into(), file.into_os_string()]);
        }
        if let Some(access) = &composition.local_models {
            let access = serde_json::json!({ "url": access.url, "token": access.token });
            folder.write(LOCAL_MODELS_FILE, access.to_string())?;
        }
        let tools = self.register(&composition.agent_tools, folder)?;
        args.extend(tools.args);
        // The variant with no tools tells its status by its program's own
        // reports; the other's comes from its hook alone.
        if !self.tools {
            args.push("--status-reports".into());
        }
        if let Some(prompt) = prompt.map(str::trim).filter(|prompt| !prompt.is_empty()) {
            // A prompt that starts with a dash would be read as an option.
            if prompt.starts_with('-') {
                args.push("--".into());
            }
            args.push(prompt.into());
        }
        let command = self.command(args);
        let mut env: Vec<(OsString, OsString)> = vec![(
            OTHER_AGENT_HOME_VAR.into(),
            self.agent.home.clone().into_os_string(),
        )];
        env.extend(tools.env);
        env.extend(command.env);
        let mut launch = Launch::plain(LaunchSpec {
            program: command.program,
            args: command.args,
            cwd: cwd.to_path_buf(),
            env,
            conversation_id: Some(conversation_id),
            launch_folder: Some(folder.path().to_path_buf()),
        });
        launch.not_taken = layer.not_taken(&self.workspace());
        Ok(launch)
    }
}

impl AgentTools for OtherAgentBackend {
    /// One tools config in the launch's own folder, a list of servers each
    /// with its bearer token, passed with `--tools-config`. What a family
    /// allows up front is a rule the hook decides, never a flag. No families,
    /// nothing at all.
    fn register(&self, servers: &[AgentToolServer], folder: &LaunchFolder) -> Result<Registration> {
        if servers.is_empty() {
            return Ok(Registration::default());
        }
        let document = serde_json::json!({
            "servers": servers
                .iter()
                .map(|server| serde_json::json!({
                    "name": server.name,
                    "url": server.url,
                    "bearer": server.token,
                }))
                .collect::<Vec<_>>(),
        });
        let file = folder.write(
            "tools.json",
            serde_json::to_vec_pretty(&document).expect("json"),
        )?;
        Ok(Registration {
            args: vec!["--tools-config".into(), file.into_os_string()],
            env: Vec::new(),
        })
    }

    /// Its rules are Floti's, so a tool is allowed as Floti's grammar
    /// spells it.
    fn tool_rule(&self, server: &str, tool: &str) -> String {
        format!("tool({server}/{tool})")
    }

    fn command_rule(&self, command: &str) -> String {
        format!("command({command} *)")
    }
}

impl HookBinding for OtherAgentBackend {
    fn format(&self) -> &'static dyn EventFormat {
        &FlotiFormat
    }

    /// A hooks file in the launch folder naming `floti` and its arguments,
    /// passed with `--hooks-config`: the agent runs the program itself, with
    /// no shell between, so nothing in its path needs quoting.
    fn give(&self, hook: &HookCommand, folder: &LaunchFolder) -> Result<Registration> {
        let document = serde_json::json!({
            "command": hook.program,
            "args": hook
                .args()
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
        });
        let file = folder.write(
            HOOKS_FILE,
            serde_json::to_vec_pretty(&document).expect("json"),
        )?;
        Ok(Registration {
            args: vec!["--hooks-config".into(), file.into_os_string()],
            env: Vec::new(),
        })
    }
}

impl AgentBackend for OtherAgentBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Other agent"
    }

    /// A new conversation is given an id of its own, as `--conversation`
    /// takes one, so its session can be restored.
    fn launch(&self, request: &LaunchRequest, folder: &LaunchFolder) -> Result<Launch> {
        let conversation = format!("other-conversation-{}", unique_name());
        let mut conversation_args: Vec<OsString> =
            vec!["--conversation".into(), conversation.clone().into()];
        let title = request.name.trim();
        if !title.is_empty() {
            conversation_args.extend(["--title".into(), title.into()]);
        }
        self.spec(
            &request.folder,
            conversation_args,
            conversation,
            &request.composition,
            request.prompt.as_deref(),
            folder,
        )
    }

    fn resumer(&self) -> Option<&dyn Resumer> {
        Some(self)
    }

    /// Only the installed program has an executable to choose.
    fn executable(&self) -> Option<&dyn ExecutableSetup> {
        self.in_drive_window()
            .then_some(self as &dyn ExecutableSetup)
    }

    fn agent_tools(&self) -> Option<&dyn AgentTools> {
        self.tools.then_some(self as &dyn AgentTools)
    }

    fn hook(&self) -> Option<&dyn HookBinding> {
        Some(self)
    }

    /// The hook's record, except for the variant with no tools, which
    /// reports itself through its program's own status.
    fn status_origin(&self) -> StatusOrigin {
        if self.tools {
            StatusOrigin::Hook
        } else {
            StatusOrigin::Reports
        }
    }

    /// Instructions and skills both as text in its `--instructions-file`: it
    /// is pointed at no folder, so its skills come as the skill index. It has
    /// no effort setting: it lists no levels, so [`Self::takes_effort`] stays
    /// false.
    fn portable(&self) -> Option<PortableDelivery> {
        Some(PortableDelivery {
            instructions: Delivery::Text,
            skills: Delivery::Text,
        })
    }

    /// The portable layer and nothing of any agent's own: it reads no
    /// instruction file itself, so every one is composed.
    fn workspace(&self) -> WorkspaceSupport {
        WorkspaceSupport::taking(Vec::<String>::new(), WorkspacePart::PORTABLE)
    }

    /// What `--model` takes: two names unlike any of Claude Code's, and in a
    /// drive window many, of several providers.
    fn models(&self) -> Vec<String> {
        let models: &[&str] = if self.in_drive_window() {
            &DRIVE_MODELS
        } else {
            &OTHER_AGENT_MODELS
        };
        models.iter().map(|&model| model.to_owned()).collect()
    }

    fn local_models(&self) -> bool {
        self.tools
    }

    fn model_providers(&self) -> Vec<(String, String)> {
        if !self.in_drive_window() {
            return Vec::new();
        }
        let (model, provider) = DRIVE_PROVIDER;
        vec![(model.to_owned(), provider.to_owned())]
    }

    fn favorite_models(&self) -> Vec<String> {
        if !self.in_drive_window() {
            return Vec::new();
        }
        DRIVE_FAVORITES.map(str::to_owned).to_vec()
    }

    /// A bracketed paste, submitted by LF after [`INPUT_PAUSE`] and stopped
    /// by Ctrl-X: unlike Claude Code's CR, Escape and pause, so a test can
    /// show that the keys a send presses come from the adapter.
    fn input(&self) -> Option<AgentInput> {
        Some(
            AgentInput::bracketed(b"\n", Some(b"\x18"), INPUT_PAUSE, TURN_SHOWS_WITHIN)
                .with_commands('/'),
        )
    }
}

/// `other-agent` as a drive window's host finds it: chosen in its settings,
/// else on `PATH`.
impl ExecutableSetup for OtherAgentBackend {
    fn discovered(&self) -> Option<PathBuf> {
        launcher::Native.find(Self::PROGRAM.as_ref())
    }

    fn version(&self, chosen: Option<&Path>) -> Option<String> {
        let program = match (chosen, &self.program) {
            (Some(chosen), _) => chosen.as_os_str().to_owned(),
            (None, Program::Installed(current)) => self.installed_program(current),
            (None, _) => return None,
        };
        let program = launcher::Native.resolve(&program, &["--version".into()]);
        let mut command = Command::new(&program.program);
        command
            .args(&program.args)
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
        "other-agent --version"
    }

    fn use_executable(&self, chosen: Option<PathBuf>) {
        if let Program::Installed(current) = &self.program {
            *current.write().unwrap_or_else(PoisonError::into_inner) = chosen;
        }
    }

    /// Nothing installs it but `pnpm dev --drive`, which writes it again on
    /// every launch.
    fn fixes(&self, _shell: ShellFamily) -> ExecutableFixes {
        let again = "pnpm dev --drive".to_owned();
        ExecutableFixes {
            program: Self::PROGRAM.to_owned(),
            looked_in: Vec::new(),
            install: again.clone(),
            update: again.clone(),
            downgrade: again,
            newer: None,
        }
    }
}

impl Resumer for OtherAgentBackend {
    /// `--continue <id>` in the folder history recorded, with this launch's
    /// tools and rules, and the prompt as the next turn when there is one.
    fn resume(&self, request: &ResumeRequest, folder: &LaunchFolder) -> Result<Launch> {
        if request.conversation_id.trim().is_empty() {
            return Err(crate::Error::backend(
                &self.id,
                "resume a conversation with no id",
            ));
        }
        self.spec(
            &request.folder,
            vec!["--continue".into(), request.conversation_id.clone().into()],
            request.conversation_id.clone(),
            &request.composition,
            request.prompt.as_deref(),
            folder,
        )
    }

    fn command(&self) -> &'static str {
        "other-agent --continue"
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::process::{Child, Command, Stdio};

    use floti_protocol::BackendFeature;
    use floti_protocol::channels::common::PermissionMode;

    use super::*;
    use crate::agent::{AgentInstructions, ToolRules, ToolSupport};
    use crate::testkit::PATIENCE;

    struct World {
        agent: OtherAgent,
        backend: OtherAgentBackend,
        /// Last: fields drop in order, and the folder goes only once nothing in it is open.
        dirs: TestDirs,
    }

    /// A drive window's host: the fake as an installed program, keeping its
    /// conversations in the folder the variable names, and running the
    /// program the host's settings choose for it.
    #[test]
    fn a_drive_windows_backend_runs_the_program_chosen_for_it_with_its_home_from_the_variable() {
        let dirs = TestDirs::new();
        let home = dirs.folder("drive other agent");
        let mut env = dirs.user_env();
        env.vars
            .insert(DRIVE_AGENT_ENV.into(), home.clone().into_os_string());
        let backend = OtherAgentBackend::for_drive(&env).expect("the variable names a folder");
        assert_eq!(backend.id().as_str(), OtherAgentBackend::ID);
        assert_eq!(backend.models(), DRIVE_MODELS);
        assert!(!backend.capabilities().auto);

        let bin = dirs.folder("bin");
        let file = launcher::Native.write_wrapper_script(
            &bin,
            OtherAgentBackend::PROGRAM,
            Path::new(&crate::testkit::node()),
            &[&script_path()],
        );
        let program = bin.join(file);
        let executable = backend.executable().expect("an executable to choose");
        assert_eq!(
            executable.version(Some(&program)).as_deref(),
            Some("other-agent 1.4.0")
        );
        executable.use_executable(Some(program));

        let folder = LaunchFolder::create(&dirs.data).unwrap();
        let launch = backend
            .launch(&request(dirs.folder("work")), &folder)
            .unwrap();
        let mut command = Command::new(&launch.spec.program);
        command
            .args(&launch.spec.args)
            .current_dir(&launch.spec.cwd)
            .env_remove(crate::session::LAUNCH_DIR_ENV)
            .envs(launch.spec.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("run the chosen program");
        let _ = child.stdin.take().unwrap().write_all(b"/exit\n");
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let records = backend.agent.records();
        assert_eq!(
            records.len(),
            1,
            "one run, recorded under the variable's folder"
        );
        assert_eq!(records[0].received, ["/exit"]);
        assert!(records[0].argv.iter().any(|arg| arg == "--conversation"));
    }

    #[test]
    fn a_host_whose_environment_names_no_absolute_folder_has_no_drive_backend() {
        let dirs = TestDirs::new();
        let mut env = dirs.user_env();
        assert!(OtherAgentBackend::for_drive(&env).is_none());
        env.vars.insert(DRIVE_AGENT_ENV.into(), "".into());
        assert!(OtherAgentBackend::for_drive(&env).is_none());
        env.vars
            .insert(DRIVE_AGENT_ENV.into(), "relative folder".into());
        assert!(OtherAgentBackend::for_drive(&env).is_none());
        // Only the installed program has an executable to choose.
        assert!(OtherAgent::new(&dirs).backend().executable().is_none());
    }

    #[test]
    fn the_other_agent_takes_text_as_a_paste_submitted_by_lf_and_stopped_by_ctrl_x() {
        let world = World::new();
        let input = world.backend.input().expect("it takes typed turns");
        assert_eq!(input.submit, b"\n");
        assert_eq!(input.stop.as_deref(), Some(&b"\x18"[..]));
        assert_eq!(input.pause, INPUT_PAUSE);
        assert_eq!(input.turn_shows_within, Some(TURN_SHOWS_WITHIN));
        assert_eq!(input.paste("a\nb"), b"\x1b[200~a\nb\x1b[201~".to_vec());
    }

    impl World {
        fn new() -> Self {
            let dirs = TestDirs::new();
            let agent = OtherAgent::new(&dirs);
            Self {
                backend: agent.backend(),
                agent,
                dirs,
            }
        }

        fn launch_folder(&self) -> LaunchFolder {
            LaunchFolder::create(&self.dirs.data).unwrap()
        }

        fn launch(&self, request: &LaunchRequest) -> (Launch, LaunchFolder) {
            let folder = self.launch_folder();
            let launch = self.backend.launch(request, &folder).unwrap();
            (launch, folder)
        }

        /// The agent's own arguments in a launch, after the script.
        fn args(&self, launch: &Launch) -> Vec<String> {
            assert_eq!(launch.spec.program, OsString::from(crate::testkit::node()));
            launch.spec.args[1..]
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect()
        }

        fn command(&self, spec: &LaunchSpec) -> Command {
            let mut command = Command::new(&spec.program);
            command.args(&spec.args).current_dir(&spec.cwd);
            command.env_remove("FAKE_AGENT_VERSION");
            command.env_remove(crate::session::LAUNCH_DIR_ENV);
            command.envs(spec.env.iter().map(|(name, value)| (name, value)));
            command
        }

        /// Runs `spec` to its end with `input` typed.
        fn run(&self, spec: &LaunchSpec, input: &str) -> (std::process::Output, u32) {
            let mut child = self
                .command(spec)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("run node");
            let pid = child.id();
            // A run that fails at once has closed its input already.
            let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
            (child.wait_with_output().unwrap(), pid)
        }
    }

    fn request(folder: PathBuf) -> LaunchRequest {
        LaunchRequest {
            folder,
            name: "child".into(),
            ..LaunchRequest::default()
        }
    }

    fn server(name: &str) -> AgentToolServer {
        AgentToolServer {
            name: name.to_owned(),
            description: String::new(),
            url: format!("http://127.0.0.1:41000/mcp/{name}"),
            token: "secret-token".to_owned(),
            allowed_tools: Vec::new(),
            allowed_commands: Vec::new(),
        }
    }

    fn rules(mode: Option<PermissionMode>, allowed: &[&str], disallowed: &[&str]) -> ToolRules {
        ToolRules {
            permission_mode: mode,
            allowed_tools: allowed.iter().map(|rule| (*rule).to_owned()).collect(),
            disallowed_tools: disallowed.iter().map(|rule| (*rule).to_owned()).collect(),
        }
    }

    #[test]
    fn it_has_mcp_tools_and_status_from_its_hook_and_moves_no_call_to_the_background() {
        let world = World::new();
        assert_eq!(world.backend.id().as_str(), OtherAgentBackend::ID);
        assert_eq!(
            world.backend.tool_support(),
            ToolSupport {
                backgrounds_long_calls: false,
                keeps_long_calls: false,
                background_command_wakes: false,
                mcp_tasks: false,
                mcp_tools: true,
            }
        );
        assert_eq!(world.backend.status_origin(), StatusOrigin::Hook);
        let descriptor = world.backend.capabilities();
        for feature in [
            BackendFeature::Run,
            BackendFeature::Resume,
            BackendFeature::Status,
            BackendFeature::AgentTools,
        ] {
            assert_eq!(
                descriptor.support(feature),
                floti_protocol::Support::Declared,
                "{feature:?}"
            );
        }
        // Rules from the hook, status from its program's own reports.
        let bare = world.agent.backend_without_tools();
        assert!(bare.hook().is_some());
        assert_eq!(bare.status_origin(), StatusOrigin::Reports);
        assert!(bare.agent_tools().is_none());
    }

    #[test]
    fn the_opening_prompt_is_the_last_positional_argument_with_no_separator() {
        let world = World::new();
        let (launch, _folder) = world.launch(&LaunchRequest {
            prompt: Some("  review the change  ".into()),
            ..request(world.dirs.folder("work"))
        });
        let args = world.args(&launch);
        assert_eq!(args.last().unwrap(), "review the change");
        assert!(!args.iter().any(|arg| arg == "--"), "{args:?}");
        assert!(args.iter().any(|arg| arg == "--conversation"));
        assert_eq!(
            launch.spec.conversation_id.as_deref(),
            Some(args[args.iter().position(|arg| arg == "--conversation").unwrap() + 1].as_str())
        );

        // A prompt that starts with a dash is not an option.
        let (dashed, _folder) = world.launch(&LaunchRequest {
            prompt: Some("--not-a-flag".into()),
            ..request(world.dirs.folder("work"))
        });
        let args = world.args(&dashed);
        assert_eq!(args[args.len() - 2..], ["--", "--not-a-flag"]);

        // No prompt, or a blank one, passes none.
        for prompt in [None, Some("   ".to_owned())] {
            let (bare, _folder) = world.launch(&LaunchRequest {
                prompt,
                ..request(world.dirs.folder("work"))
            });
            assert_eq!(world.args(&bare).last().unwrap(), "child");
        }
    }

    #[test]
    fn agent_tools_come_from_its_own_config_flag_and_nothing_is_allowed_by_a_flag() {
        let world = World::new();
        let mut agents = server("floti-agents");
        agents.allowed_tools = vec!["agents_start".into(), "agents_stop".into()];
        agents.allowed_commands = vec!["floti agent start".into(), "floti agent stop".into()];
        let (launch, folder) = world.launch(&LaunchRequest {
            composition: Composition {
                agent_tools: vec![server("floti-sessions"), agents.clone()],
                permission_mode: Some(PermissionMode::Plan),
                allowed_tools: vec!["Read".into()],
                ..Composition::default()
            },
            prompt: Some("go".into()),
            ..request(world.dirs.folder("work"))
        });
        let args = world.args(&launch);
        let at = args.iter().position(|arg| arg == "--tools-config").unwrap();
        assert_eq!(
            args[at + 1],
            folder.path().join("tools.json").display().to_string()
        );
        // The prompt comes straight after: no mode and no allowance is a flag.
        assert_eq!(args[at + 2..], ["go"]);
        for flag in [
            "--mode",
            "--allow-tool",
            "--allow-shell",
            "--mcp-config",
            "--allowedTools",
            "--disallowedTools",
            "--permission-mode",
        ] {
            assert!(!args.iter().any(|arg| arg == flag), "{flag} in {args:?}");
        }
        let file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(folder.path().join("tools.json")).unwrap())
                .unwrap();
        assert_eq!(file["servers"][1]["name"], "floti-agents");
        assert_eq!(file["servers"][1]["bearer"], "secret-token");
        assert!(file.get("mcpServers").is_none());

        // What a family allows up front it spells in Floti's grammar, each
        // tool and command on its own.
        assert_eq!(
            agents.allow_rules(&world.backend),
            [
                "tool(floti-agents/agents_start)",
                "tool(floti-agents/agents_stop)",
                "command(floti agent start *)",
                "command(floti agent stop *)",
            ]
        );

        // No families, no file and no flag.
        let (bare, folder) = world.launch(&request(world.dirs.folder("work")));
        assert!(!world.args(&bare).iter().any(|arg| arg == "--tools-config"));
        assert!(!folder.path().join("tools.json").exists());
    }

    #[test]
    fn floti_hook_is_given_in_a_hooks_file_in_the_launch_folder_and_run_with_no_shell() {
        let world = World::new();
        let folder = world.launch_folder();
        let program = world.dirs.folder("floti's folder").join("floti.exe");
        let binding = world.backend.hook().expect("its rules are the hook's");
        assert_eq!(binding.format().name(), "floti");
        let given = binding
            .give(&HookCommand::new(&program, binding.format()), &folder)
            .unwrap();
        let file = folder.path().join(HOOKS_FILE);
        assert_eq!(
            given.args,
            [
                OsString::from("--hooks-config"),
                file.clone().into_os_string()
            ]
        );
        assert!(given.env.is_empty());
        let document: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(document["command"], program.to_str().unwrap());
        assert_eq!(document["args"], serde_json::json!(["hook", "floti"]));
    }

    #[test]
    fn it_takes_every_rule_floti_reads_and_every_mode_but_auto_and_runs_children_in_dont_ask() {
        let world = World::new();
        for mode in [
            None,
            Some(PermissionMode::Plan),
            Some(PermissionMode::Manual),
            Some(PermissionMode::AcceptEdits),
            Some(PermissionMode::DontAsk),
            Some(PermissionMode::BypassPermissions),
        ] {
            world
                .backend
                .check_rules(&rules(
                    mode,
                    &["Bash(git status:*)", "read(**)", "WebFetch"],
                    &[
                        "write(.env*)",
                        "Bash(rm:*)",
                        "mcp__floti-agents__agents_stop",
                    ],
                ))
                .unwrap_or_else(|err| panic!("{mode:?}: {err}"));
        }
        // Auto is the agent's own judge, which this one has none of.
        assert!(!world.backend.has_auto());
        assert_eq!(
            world
                .backend
                .check_rules(&rules(Some(PermissionMode::Auto), &[], &[]))
                .unwrap_err()
                .to_string(),
            "other-agent cannot enforce the permission mode auto"
        );
        // A rule Floti's grammar does not read is refused by name, before
        // anything is written.
        assert_eq!(
            world
                .backend
                .check_rules(&rules(None, &[], &["frobnicate(x)"]))
                .unwrap_err()
                .to_string(),
            "other-agent cannot enforce the disallowed_tools rule frobnicate(x)"
        );
        let folder = world.launch_folder();
        let refused = world
            .backend
            .launch(
                &LaunchRequest {
                    composition: Composition {
                        allowed_tools: vec!["frobnicate(x)".into()],
                        agent_tools: vec![server("floti-sessions")],
                        ..Composition::default()
                    },
                    ..request(world.dirs.folder("work"))
                },
                &folder,
            )
            .unwrap_err();
        assert_eq!(
            refused.to_string(),
            "other-agent cannot enforce the allowed_tools rule frobnicate(x)"
        );
        assert!(!folder.path().join("tools.json").exists());

        // A child that names no mode runs on its rules, refusing the rest.
        assert_eq!(
            world.backend.unattended_mode(),
            Some(PermissionMode::DontAsk)
        );
    }

    #[test]
    fn a_run_records_what_it_was_given_and_answers_what_is_typed() {
        let world = World::new();
        let mut agents = server("floti-agents");
        agents.allowed_tools = vec!["agents_start".into()];
        let work = world.dirs.folder("work");
        let (launch, _folder) = world.launch(&LaunchRequest {
            composition: Composition {
                agent_tools: vec![agents],
                model: Some("small".into()),
                ..Composition::default()
            },
            prompt: Some("check the build".into()),
            ..request(work)
        });
        let (output, pid) = world.run(&launch.spec, "what now\n/exit\n");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let screen = String::from_utf8_lossy(&output.stdout);
        assert!(screen.contains("Noted: check the build"), "{screen}");
        assert!(screen.contains("Noted: what now"), "{screen}");

        let record = world.agent.record(pid).expect("the run is recorded");
        assert_eq!(record.opening_prompt.as_deref(), Some("check the build"));
        assert_eq!(record.received, ["what now", "/exit"]);
        assert_eq!(record.model.as_deref(), Some("small"));
        assert_eq!(record.title.as_deref(), Some("child"));
        assert_eq!(
            record.mcp_servers["floti-agents"],
            OtherAgentServer {
                url: "http://127.0.0.1:41000/mcp/floti-agents".into(),
                bearer: "secret-token".into(),
            }
        );
        assert_eq!(
            Some(record.conversation.as_str()),
            launch.spec.conversation_id.as_deref()
        );
        // Given no hook, it runs none and is told of no launch folder.
        assert!(record.hooks.is_empty(), "{:?}", record.hooks);
        assert_eq!(record.launch_dir, None);
        assert_eq!(record.exit_code, Some(0));
        assert_eq!(world.agent.records().len(), 1);
    }

    #[test]
    fn with_no_hook_to_decide_it_asks_before_each_of_its_tools_and_does_only_what_a_person_allows()
    {
        let world = World::new();
        let work = world.dirs.folder("work");
        let (launch, _folder) = world.launch(&request(work.clone()));
        let (output, pid) = world.run(
            &launch.spec,
            "/act write allowed.txt\ny/act write declined.txt\nn/exit\n",
        );
        assert!(output.status.success());
        let record = world.agent.record(pid).unwrap();
        let outcomes: Vec<(&str, Option<&str>, Option<&str>)> = record
            .actions
            .iter()
            .map(|acted| {
                (
                    acted.target.as_str(),
                    acted.answer.as_deref(),
                    acted.outcome.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            outcomes,
            [
                ("allowed.txt", Some("none"), Some("allowed")),
                ("declined.txt", Some("none"), Some("declined")),
            ]
        );
        assert!(work.join("allowed.txt").is_file());
        assert!(!work.join("declined.txt").exists());
        assert_eq!(record.answers, ["y", "n"]);
    }

    #[test]
    fn an_agents_body_goes_in_an_instructions_file_it_loads_and_is_never_typed() {
        let world = World::new();
        let (launch, folder) = world.launch(&LaunchRequest {
            composition: Composition {
                model: Some("small".into()),
                instructions: Some(AgentInstructions {
                    agent: "reviewer".into(),
                    body: "Read the code before you give findings.\n".into(),
                }),
                ..Composition::default()
            },
            prompt: Some("review the change".into()),
            ..request(world.dirs.folder("work"))
        });
        let args = world.args(&launch);
        let file = folder.path().join("instructions.md");
        let at = args
            .iter()
            .position(|arg| arg == "--instructions-file")
            .expect("the flag is passed");
        assert_eq!(args[at + 1], file.display().to_string());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "# Agent: reviewer\n\nRead the code before you give findings.\n"
        );
        // The prompt stays the last argument, and is only the task.
        assert_eq!(args.last().unwrap(), "review the change");

        let (output, pid) = world.run(&launch.spec, "/exit\n");
        assert!(output.status.success());
        let record = world.agent.record(pid).expect("the run is recorded");
        assert_eq!(
            record.instructions.as_deref(),
            Some("# Agent: reviewer\n\nRead the code before you give findings.\n")
        );
        assert_eq!(record.model.as_deref(), Some("small"));
        assert_eq!(record.received, ["/exit"]);
        assert_eq!(record.opening_prompt.as_deref(), Some("review the change"));

        // No agent, no file and no flag.
        let (bare, folder) = world.launch(&request(world.dirs.folder("work")));
        assert!(
            !world
                .args(&bare)
                .iter()
                .any(|arg| arg == "--instructions-file")
        );
        assert!(!folder.path().join("instructions.md").exists());
    }

    #[test]
    fn it_takes_the_portable_layer_as_text_and_no_agents_own_part() {
        let world = World::new();
        assert_eq!(
            world.backend.portable(),
            Some(PortableDelivery {
                instructions: Delivery::Text,
                skills: Delivery::Text,
            })
        );
        assert!(world.backend.takes_instructions());
        let workspace = world.backend.capabilities().workspace;
        assert!(workspace.instruction_files.is_empty());
        assert_eq!(workspace.takes, WorkspacePart::PORTABLE);

        let project = world.dirs.folder("work");
        std::fs::write(project.join("AGENTS.md"), "# project rules\n").unwrap();
        let skill = project.join(".agents").join("skills").join("plan");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\ndescription: Plan first\n---\n",
        )
        .unwrap();
        let (launch, folder) = world.launch(&request(project));
        let text = std::fs::read_to_string(folder.path().join("instructions.md")).unwrap();
        let rules = text
            .find("# project rules")
            .expect("its own folder's rules");
        let index = text.find("- `plan`: Plan first").expect("the skill index");
        assert!(rules < index, "{text}");
        assert!(launch.not_taken.is_empty());
    }

    #[test]
    fn a_conversation_reopens_only_in_the_folder_it_was_recorded_in() {
        let world = World::new();
        let work = world.dirs.folder("work");
        let elsewhere = world.dirs.folder("elsewhere");
        let (first, _folder) = world.launch(&request(work.clone()));
        let (output, _pid) = world.run(&first.spec, "/exit\n");
        assert!(output.status.success());
        let conversation = first.spec.conversation_id.clone().unwrap();

        let reopen = |folder: PathBuf| {
            let launch_folder = world.launch_folder();
            world
                .backend
                .resumer()
                .expect("it resumes")
                .resume(
                    &ResumeRequest {
                        conversation_id: conversation.clone(),
                        folder,
                        prompt: None,
                        composition: Composition::default(),
                    },
                    &launch_folder,
                )
                .unwrap()
        };
        let again = reopen(work);
        assert_eq!(
            world.args(&again)[..2],
            ["--continue", conversation.as_str()]
        );
        assert_eq!(
            again.spec.conversation_id.as_deref(),
            Some(conversation.as_str())
        );
        let (output, pid) = world.run(&again.spec, "/exit\n");
        assert!(output.status.success());
        assert!(world.agent.record(pid).unwrap().resumed);

        let (output, pid) = world.run(&reopen(elsewhere).spec, "/exit\n");
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains(&format!("no conversation {conversation} in this folder"))
        );
        assert_eq!(world.agent.record(pid).unwrap().exit_code, Some(1));
    }

    /// Ends when dropped, so a failed assertion leaves nothing running.
    struct Kill(Child);

    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn it_exits_once_the_process_that_owns_it_is_gone() {
        let world = World::new();
        // The owner: a process that ends itself when this test process does,
        // so a failure here leaves it nothing to wait for.
        let test_pid = std::process::id();
        let mut owner = Kill(
            Command::new(crate::testkit::node())
                .arg("-e")
                .arg(format!(
                    "setInterval(() => {{ try {{ process.kill({test_pid}, 0) }} \
                     catch (error) {{ if (error.code !== 'EPERM') process.exit(0) }} }}, 250)"
                ))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .expect("run node"),
        );
        // Nearer to the fake than the test's own owner file, so it is the one found.
        std::fs::write(
            world.agent.home().join("test-owner"),
            owner.0.id().to_string(),
        )
        .unwrap();

        let (launch, _folder) = world.launch(&request(world.dirs.folder("work")));
        let mut fake = Kill(
            world
                .command(&launch.spec)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("run node"),
        );
        let pid = fake.0.id();
        // Its input stays open, so only its owner going can end it.
        let _held = fake.0.stdin.take();
        world
            .agent
            .wait_for_record(pid, PATIENCE, |record| record.exit_code.is_none());

        owner.0.kill().unwrap();
        owner.0.wait().unwrap();
        let deadline = Instant::now() + PATIENCE;
        let status = loop {
            if let Some(status) = fake.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "the fake kept running after its owner was gone"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(status.success());
        world
            .agent
            .wait_for_record(pid, PATIENCE, |record| record.exit_code == Some(0));
    }
}
