//! Each backend under test, with the adapter that reads its fake's run logs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use floti_host::agent::codex::server_name;
use floti_host::platform::process_tree::Native as NativeTree;
use floti_host::testkit::{
    FakeAntigravity, FakeCodex, FakeOpenCode, FakePi, HookRun, OtherAgent, OtherAgentRecord,
    TestDirs,
};
use floti_protocol::channels::common::SessionRecord;
use serde_json::Value;

use super::subject::{Acted, Run, Subject, ToolCalled, fake_script, resolved};

// ---------------------------------------------------------------------------
// Claude Code, on the fake `claude`
// ---------------------------------------------------------------------------

/// Claude Code, running `test/fake-agents/claude-code.mjs` under Node with a
/// config folder of the test's own.
pub struct ClaudeCode {
    /// `CLAUDE_CONFIG_DIR` for its runs.
    config: PathBuf,
}

impl Subject for ClaudeCode {
    const ID: &'static str = "claude-code";
    const BEGINS_ANOTHER: Option<&'static str> = Some("/clear");
    const RECORDS_TASKS: &'static [&'static str] = &["command", "monitor", "agent"];
    const RECORDS_OUTPUT: bool = true;

    fn new(dirs: &TestDirs) -> Self {
        Self {
            config: resolved(&dirs.folder("claude config")),
        }
    }

    fn backend(&self) -> Arc<dyn AgentBackend> {
        let settings = ClaudeCodeSettings {
            search_first: Vec::new(),
            program: floti_host::testkit::node().into(),
            leading_args: vec![fake_script("claude-code.mjs").into_os_string()],
            config_dir: self.config.clone(),
            pass_config_dir: true,
            // Signed in, as an agent's child takes only a backend that is.
            sign_in_var: Some("ANTHROPIC_API_KEY"),
        };
        Arc::new(ClaudeCodeBackend::new(settings, Arc::new(NativeTree)))
    }

    fn runs(&self) -> Vec<Run> {
        let Ok(entries) = std::fs::read_dir(self.config.join("fake-agent")) else {
            return Vec::new();
        };
        let mut runs: Vec<Run> = entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok())
            .map(|log: Value| claude_run(&log))
            .collect();
        runs.sort_by_key(|run| run.pid);
        runs
    }

    /// Its transcript, wherever under `projects` its folder put it, holds
    /// the fake's answer to `line`, which it writes last.
    fn kept(&self, conversation: &str, line: &str) -> bool {
        let Ok(folders) = std::fs::read_dir(self.config.join("projects")) else {
            return false;
        };
        folders.flatten().any(|folder| {
            std::fs::read_to_string(folder.path().join(format!("{conversation}.jsonl")))
                .is_ok_and(|transcript| transcript.contains(&format!("You said: {line}")))
        })
    }

    fn reading_hold(&self) -> PathBuf {
        self.config.join("fake-hold-reading")
    }

    /// Its status is its own records.
    fn turn_end_hook_hold(&self) -> Option<PathBuf> {
        None
    }

    fn tool_hold(&self) -> Option<PathBuf> {
        None
    }

    fn hook_delay(&self) -> Option<PathBuf> {
        None
    }

    fn report_version(&self, version: &str) {
        std::fs::write(self.config.join("fake-version"), version).expect("write fake-version");
    }
}

/// A run of the fake `claude`: its instructions are the files its own walk
/// loads then what it is told to append, and its skills are the plugin
/// folders it is pointed at, each `skills/<name>` a link to a real skill.
fn claude_run(log: &Value) -> Run {
    let mut instructions = String::new();
    for file in strings(&log["instructionFiles"]) {
        instructions.push_str(&std::fs::read_to_string(&file).unwrap_or_default());
        instructions.push('\n');
    }
    instructions.push_str(log["composedInstructions"].as_str().unwrap_or_default());
    let skill_folders: Vec<PathBuf> = strings(&log["argv"])
        .windows(2)
        .filter(|pair| pair[0] == "--plugin-dir")
        .map(|pair| PathBuf::from(&pair[1]))
        .collect();
    let mut skills = BTreeMap::new();
    for plugin in &skill_folders {
        let Ok(entries) = std::fs::read_dir(plugin.join("skills")) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path().join("SKILL.md");
            if file.is_file() {
                skills.insert(
                    entry.file_name().to_string_lossy().into_owned(),
                    resolved(&file),
                );
            }
        }
    }
    let servers = log["mcpServers"]
        .as_object()
        .map(|servers| {
            servers
                .iter()
                .filter_map(|(name, server)| {
                    let url = server["url"].as_str()?.to_owned();
                    let token = server["headers"]["Authorization"]
                        .as_str()?
                        .strip_prefix("Bearer ")?
                        .to_owned();
                    Some((name.clone(), (url, token)))
                })
                .collect()
        })
        .unwrap_or_default();
    let tool_calls = log["mcpCalls"]
        .as_array()
        .map(|calls| {
            calls
                .iter()
                .map(|call| ToolCalled {
                    server: call["server"].as_str().unwrap_or_default().to_owned(),
                    tool: call["tool"].as_str().unwrap_or_default().to_owned(),
                    is_error: call["isError"].as_bool(),
                    text: call["text"].as_str().map(str::to_owned),
                })
                .collect()
        })
        .unwrap_or_default();
    Run {
        id: log["runId"].as_str().expect("a run's id").to_owned(),
        pid: u32::try_from(log["pid"].as_u64().expect("a pid")).expect("a pid"),
        conversation: log["sessionId"].as_str().unwrap_or_default().to_owned(),
        cwd: PathBuf::from(log["cwd"].as_str().unwrap_or_default()),
        resumed: log["resumed"].as_bool().unwrap_or(false),
        opening_prompt: log["openingPrompt"].as_str().map(str::to_owned),
        received: strings(&log["received"]),
        prompts: strings(&log["prompts"]),
        queued: strings(&log["queued"]),
        joined: strings(&log["joined"]),
        pastes: log["pastes"]
            .as_array()
            .map(|pastes| {
                pastes
                    .iter()
                    .map(|paste| {
                        (
                            paste["text"].as_str().unwrap_or_default().to_owned(),
                            paste["withSubmit"].as_bool().unwrap_or(false),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        submit_keys: strings(&log["submitKeys"]),
        interrupts: log["interrupts"].as_u64().unwrap_or(0),
        listening: log["listening"].as_bool().unwrap_or(false),
        model: option_value(&log["argv"], "--model"),
        effort: option_value(&log["argv"], "--effort"),
        instructions,
        skills,
        skill_folders,
        servers,
        tool_calls,
        actions: log["actions"]
            .as_array()
            .map(|actions| {
                actions
                    .iter()
                    .map(|acted| Acted {
                        kind: acted["kind"].as_str().unwrap_or_default().to_owned(),
                        target: acted["target"].as_str().unwrap_or_default().to_owned(),
                        answer: acted["answer"].as_str().map(str::to_owned),
                        outcome: acted["outcome"].as_str().map(str::to_owned),
                        asked: acted["asked"].as_bool().unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        launch_dir: log["launchDir"].as_str().map(PathBuf::from),
        hooks: hook_runs(log),
        hook_events: log["hooks"]
            .as_array()
            .map(|hooks| {
                hooks
                    .iter()
                    .filter_map(|ran| claude_event(ran["event"].as_str()?))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// The hook runs a fake logged.
fn hook_runs(log: &Value) -> Vec<HookRun> {
    let logged = log["hooks"].as_array().cloned().unwrap_or_default();
    serde_json::from_value(logged.into()).expect("the hook runs the fake logged")
}

/// A Claude Code or Codex hook event in Floti's terms, as the other fake
/// names its events, or `None` for one the contract does not speak of.
fn claude_event(event: &str) -> Option<&'static str> {
    Some(match event {
        "SessionStart" => "start",
        "UserPromptSubmit" => "prompt",
        "PreToolUse" => "tool",
        "PostToolUse" | "PostToolUseFailure" => "after-tool",
        "PermissionRequest" => "blocked",
        "Stop" | "Interrupt" => "turn-end",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Codex, on the fake `codex` installed as npm installs it
// ---------------------------------------------------------------------------

/// Codex, running `test/fake-agents/codex.mjs` through npm's layout with a
/// `CODEX_HOME` of the test's own. Its catalog is the one 0.174.0 printed
/// with one more listed model, which takes only the lower levels: the
/// models 0.174.0 lists all take every level, and the suite needs one that
/// lacks a level to see it refused.
pub struct Codex {
    install: FakeCodex,
}

/// A model of the catalog `codex debug models` prints.
fn catalog_model(slug: &str, visibility: &str, priority: u32, levels: &[&str]) -> Value {
    serde_json::json!({
        "slug": slug,
        "display_name": slug,
        "default_reasoning_level": "medium",
        "supported_reasoning_levels": levels
            .iter()
            .map(|effort| serde_json::json!({ "effort": effort, "description": effort }))
            .collect::<Vec<_>>(),
        "visibility": visibility,
        "priority": priority,
    })
}

impl Subject for Codex {
    const ID: &'static str = "codex";
    const RECORDS_TASKS: &'static [&'static str] = &["command"];

    fn new(dirs: &TestDirs) -> Self {
        let install = FakeCodex::install(dirs);
        let every = ["low", "medium", "high", "xhigh", "max"];
        install.use_catalog(&serde_json::json!({ "models": [
            catalog_model("gpt-reserve", "hide", 1, &every),
            catalog_model("gpt-6-luna", "list", 2, &every),
            catalog_model("gpt-5.6-luna", "list", 4, &every),
            catalog_model("codex-auto-review", "hide", 5, &every),
            catalog_model("fake-narrow", "list", 6, &["low", "medium"]),
        ]}));
        Self { install }
    }

    fn backend(&self) -> Arc<dyn AgentBackend> {
        Arc::new(self.install.backend())
    }

    fn runs(&self) -> Vec<Run> {
        let mut runs: Vec<Run> = self.install.logs().iter().map(codex_run).collect();
        runs.sort_by_key(|run| run.pid);
        runs
    }

    /// Its rollout holds the turn.
    fn kept(&self, conversation: &str, line: &str) -> bool {
        self.install.logs().iter().any(|log| {
            log["conversation"].as_str() == Some(conversation)
                && log["rollout"]
                    .as_str()
                    .and_then(|file| std::fs::read_to_string(file).ok())
                    .is_some_and(|rollout| rollout.contains(&serde_json::to_string(line).unwrap()))
        })
    }

    fn reading_hold(&self) -> PathBuf {
        self.install.home().join("hold-reading")
    }

    /// Its status is its own reports.
    fn turn_end_hook_hold(&self) -> Option<PathBuf> {
        None
    }

    fn tool_hold(&self) -> Option<PathBuf> {
        Some(self.install.home().join("hold-tool"))
    }

    fn hook_delay(&self) -> Option<PathBuf> {
        Some(self.install.home().join("hook-delay-ms"))
    }

    fn report_version(&self, version: &str) {
        self.install.report_version(version);
    }
}

/// A run of the fake `codex`: its instructions as it orders them (the
/// developer instructions, the skills its walk found, then each `AGENTS.md`
/// it walked to), its skills every line of an index there, and its servers
/// by the Floti name each key stands for.
fn codex_run(log: &Value) -> Run {
    let instructions = log["instructions"].as_str().unwrap_or_default().to_owned();
    let skills = index_skills(&instructions);
    let servers = log["mcpServers"]
        .as_object()
        .map(|servers| {
            servers
                .iter()
                .filter_map(|(key, server)| {
                    let url = server["url"].as_str()?.to_owned();
                    let token = server["bearer"].as_str()?.to_owned();
                    Some((server_name::floti(key), (url, token)))
                })
                .collect()
        })
        .unwrap_or_default();
    let tool_calls = log["mcpCalls"]
        .as_array()
        .map(|calls| {
            calls
                .iter()
                .map(|call| ToolCalled {
                    server: server_name::floti(call["server"].as_str().unwrap_or_default()),
                    tool: call["tool"].as_str().unwrap_or_default().to_owned(),
                    is_error: call["isError"].as_bool(),
                    text: call["text"].as_str().map(str::to_owned),
                })
                .collect()
        })
        .unwrap_or_default();
    Run {
        id: log["runId"].as_str().expect("a run's id").to_owned(),
        pid: u32::try_from(log["pid"].as_u64().expect("a pid")).expect("a pid"),
        conversation: log["conversation"].as_str().unwrap_or_default().to_owned(),
        cwd: PathBuf::from(log["cwd"].as_str().unwrap_or_default()),
        resumed: log["resumed"].as_bool().unwrap_or(false),
        opening_prompt: log["openingPrompt"].as_str().map(str::to_owned),
        received: strings(&log["received"]),
        prompts: strings(&log["prompts"]),
        queued: strings(&log["queued"]),
        joined: strings(&log["joined"]),
        pastes: log["pastes"]
            .as_array()
            .map(|pastes| {
                pastes
                    .iter()
                    .map(|paste| {
                        (
                            paste["text"].as_str().unwrap_or_default().to_owned(),
                            paste["withSubmit"].as_bool().unwrap_or(false),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        submit_keys: strings(&log["submitKeys"]),
        interrupts: log["interrupts"].as_u64().unwrap_or(0),
        listening: log["listening"].as_bool().unwrap_or(false),
        model: log["model"].as_str().map(str::to_owned),
        effort: log["effort"].as_str().map(str::to_owned),
        instructions,
        skills,
        skill_folders: Vec::new(),
        servers,
        tool_calls,
        actions: log["actions"]
            .as_array()
            .map(|actions| {
                actions
                    .iter()
                    .map(|acted| Acted {
                        kind: acted["kind"].as_str().unwrap_or_default().to_owned(),
                        target: acted["target"].as_str().unwrap_or_default().to_owned(),
                        answer: acted["answer"].as_str().map(str::to_owned),
                        outcome: acted["outcome"].as_str().map(str::to_owned),
                        asked: acted["asked"].as_bool().unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        launch_dir: log["launchDir"].as_str().map(PathBuf::from),
        hooks: hook_runs(log),
        hook_events: log["hooks"]
            .as_array()
            .map(|hooks| {
                hooks
                    .iter()
                    .filter_map(|ran| claude_event(ran["event"].as_str()?))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// Antigravity, on the fake `agy`
// ---------------------------------------------------------------------------

/// Antigravity, running `test/fake-agents/antigravity.mjs` under Node with a
/// state root of the test's own.
pub struct Antigravity {
    install: FakeAntigravity,
}

impl Subject for Antigravity {
    const ID: &'static str = "antigravity";

    /// agy runs SessionStart, which names its conversation, at its first
    /// prompt (1.6.0).
    const STARTS_AT_FIRST_PROMPT: bool = true;

    const RECORDS_TASKS: &'static [&'static str] = &["command", "agent"];
    const RECORDS_OUTPUT: bool = true;

    /// agy was seen to load its walk's files and the launch folder's, in an
    /// order nobody measured.
    const ORDERS_ITS_OWN_INSTRUCTIONS: bool = true;

    /// A line typed at its prompt, unless it was launched with one (`-i`).
    fn first_prompt(record: &SessionRecord) -> Option<&'static str> {
        (!record.argv.iter().any(|arg| arg == "-i")).then_some("Begin.")
    }

    fn new(dirs: &TestDirs) -> Self {
        Self {
            install: FakeAntigravity::install(dirs),
        }
    }

    fn backend(&self) -> Arc<dyn AgentBackend> {
        Arc::new(self.install.backend())
    }

    fn runs(&self) -> Vec<Run> {
        let mut runs: Vec<Run> = self.install.logs().iter().map(antigravity_run).collect();
        runs.sort_by_key(|run| run.pid);
        runs
    }

    /// Its transcript holds the turn: the prompt and the fake's answer to
    /// it, which it writes before its turn ends.
    fn kept(&self, conversation: &str, line: &str) -> bool {
        let file = floti_host::agent::antigravity::history::transcript_file(
            self.install.state_dir(),
            conversation,
        );
        std::fs::read_to_string(file).is_ok_and(|text| {
            text.lines()
                .filter_map(|step| serde_json::from_str::<Value>(step).ok())
                .any(|step| {
                    step["type"] == "PLANNER_RESPONSE"
                        && step["content"] == format!("Noted: {line}")
                })
        })
    }

    fn reading_hold(&self) -> PathBuf {
        self.install.state_dir().join("hold-reading")
    }

    /// Its status is its own reports.
    fn turn_end_hook_hold(&self) -> Option<PathBuf> {
        None
    }

    fn tool_hold(&self) -> Option<PathBuf> {
        None
    }

    fn hook_delay(&self) -> Option<PathBuf> {
        Some(self.install.state_dir().join("hook-delay-ms"))
    }

    fn report_version(&self, version: &str) {
        self.install.report_version(version);
    }
}

/// A run of the fake `agy`: the run log Codex's fake writes, with agy's own
/// hook events.
fn antigravity_run(log: &Value) -> Run {
    run_as_named(log, antigravity_event)
}

/// A run in the log Codex's fake writes, of an agent that calls each tool
/// server by the name Floti gives it, and names its hook's events as `event`
/// reads them.
fn run_as_named(log: &Value, event: fn(&str) -> Option<&'static str>) -> Run {
    let mut run = codex_run(log);
    run.servers = log["mcpServers"]
        .as_object()
        .map(|servers| {
            servers
                .iter()
                .filter_map(|(name, server)| {
                    let url = server["url"].as_str()?.to_owned();
                    let token = server["bearer"].as_str()?.to_owned();
                    Some((name.clone(), (url, token)))
                })
                .collect()
        })
        .unwrap_or_default();
    for (call, logged) in run
        .tool_calls
        .iter_mut()
        .zip(log["mcpCalls"].as_array().into_iter().flatten())
    {
        call.server = logged["server"].as_str().unwrap_or_default().to_owned();
    }
    run.hooks = hook_runs(log);
    run.hook_events = log["hooks"]
        .as_array()
        .map(|hooks| {
            hooks
                .iter()
                .filter_map(|ran| event(ran["event"].as_str()?))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    run
}

/// An Antigravity hook event in Floti's terms, or `None` for one the
/// contract does not speak of.
fn antigravity_event(event: &str) -> Option<&'static str> {
    Some(match event {
        "SessionStart" => "start",
        "PreInvocation" => "prompt",
        "PreToolUse" => "tool",
        "PostToolUse" => "after-tool",
        "Stop" => "turn-end",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Pi, on the fake `pi` installed as npm installs it
// ---------------------------------------------------------------------------

/// Pi, running `test/fake-agents/pi.mjs` through npm's layout with a folder
/// of the test's own, on Floti's own extension.
pub struct Pi {
    install: FakePi,
}

impl Subject for Pi {
    const ID: &'static str = "pi";

    /// What it is given to add comes before the files it walks to.
    const ORDERS_ITS_OWN_INSTRUCTIONS: bool = true;

    const BEGINS_ANOTHER: Option<&'static str> = Some("/new");

    /// Pi has no tool for one.
    const RECORDS_TODOS: bool = false;

    /// Its catalog has a model that does not think, and so takes no level.
    fn new(dirs: &TestDirs) -> Self {
        let install = FakePi::install(dirs);
        install.list_models(&[
            ("openai-codex", "gpt-6-luna", true),
            ("ollama", "demo-model:7b", false),
        ]);
        Self { install }
    }

    fn backend(&self) -> Arc<dyn AgentBackend> {
        Arc::new(self.install.backend())
    }

    fn runs(&self) -> Vec<Run> {
        let mut runs: Vec<Run> = self.install.logs().iter().map(pi_run).collect();
        runs.sort_by_key(|run| run.pid);
        runs
    }

    /// Its session file holds the turn.
    fn kept(&self, conversation: &str, line: &str) -> bool {
        self.install.logs().iter().any(|log| {
            log["conversation"].as_str() == Some(conversation)
                && log["sessionFile"]
                    .as_str()
                    .and_then(|file| std::fs::read_to_string(file).ok())
                    .is_some_and(|text| text.contains(&format!("Noted: {line}")))
        })
    }

    fn reading_hold(&self) -> PathBuf {
        self.install.agent_dir().join("hold-reading")
    }

    /// Its status is its own reports.
    fn turn_end_hook_hold(&self) -> Option<PathBuf> {
        None
    }

    fn tool_hold(&self) -> Option<PathBuf> {
        Some(self.install.agent_dir().join("hold-tool"))
    }

    fn hook_delay(&self) -> Option<PathBuf> {
        Some(self.install.agent_dir().join("hook-delay-ms"))
    }

    fn report_version(&self, version: &str) {
        self.install.report_version(version);
    }
}

/// A run of the fake `pi`: the run log Codex's fake writes, with the events
/// Floti's extension runs the hook at, and the skills it loaded by name.
fn pi_run(log: &Value) -> Run {
    let mut run = run_as_named(log, |event| {
        Some(match event {
            "session_start" => "start",
            "agent_start" => "prompt",
            "tool_call" => "tool",
            "ui_prompt_start" => "blocked",
            "agent_settled" => "turn-end",
            _ => return None,
        })
    });
    run.skills = log["skills"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, file)| Some((name.clone(), resolved(Path::new(file.as_str()?)))))
        .collect();
    run
}

// ---------------------------------------------------------------------------
// OpenCode, on the fake `opencode` installed as npm installs it
// ---------------------------------------------------------------------------

/// OpenCode, running `test/fake-agents/opencode.mjs` through npm's layout with
/// folders of the test's own, on Floti's own plugin.
pub struct OpenCode {
    pub install: FakeOpenCode,
}

impl Subject for OpenCode {
    const ID: &'static str = "opencode";

    const ALLOWS: &'static str = "\r";

    const DECLINES: &'static str = "\u{1b}";

    /// Its config's instructions beside the files it walks to.
    const ORDERS_ITS_OWN_INSTRUCTIONS: bool = true;

    const BEGINS_ANOTHER: Option<&'static str> = Some("/new");

    /// A subagent there keeps its parent's turn from ending.
    const RECORDS_TASKS: &'static [&'static str] = &["command"];

    /// Its to-do tool is off unless the user turns it on.
    const RECORDS_TODOS: bool = false;

    fn new(dirs: &TestDirs) -> Self {
        Self {
            install: FakeOpenCode::install(dirs),
        }
    }

    fn backend(&self) -> Arc<dyn AgentBackend> {
        Arc::new(self.install.backend())
    }

    fn runs(&self) -> Vec<Run> {
        let mut runs: Vec<Run> = self.install.logs().iter().map(opencode_run).collect();
        runs.sort_by_key(|run| run.pid);
        runs
    }

    /// Its store holds the turn.
    fn kept(&self, conversation: &str, line: &str) -> bool {
        self.install
            .session(conversation)
            .is_some_and(|session| session.to_string().contains(&format!("Noted: {line}")))
    }

    fn reading_hold(&self) -> PathBuf {
        self.install.dir().join("hold-reading")
    }

    /// Its status is its own reports.
    fn turn_end_hook_hold(&self) -> Option<PathBuf> {
        None
    }

    fn tool_hold(&self) -> Option<PathBuf> {
        Some(self.install.dir().join("hold-tool"))
    }

    fn hook_delay(&self) -> Option<PathBuf> {
        Some(self.install.dir().join("hook-delay-ms"))
    }

    fn report_version(&self, version: &str) {
        self.install.report_version(version);
    }
}

/// A run of the fake `opencode`: the run log Codex's fake writes, with the
/// events Floti's plugin runs the hook at. Its first message is typed into it,
/// as every other.
fn opencode_run(log: &Value) -> Run {
    let mut run = run_as_named(log, |event| {
        Some(match event {
            "session" => "start",
            "evaluate" => "tool",
            _ => return None,
        })
    });
    run.opening_prompt = run.received.first().cloned();
    run
}

// ---------------------------------------------------------------------------
// The other agent, on its own fake
// ---------------------------------------------------------------------------

/// The other agent (`test/fake-agents/other-agent.mjs`), whose rules and
/// status come from `floti hook`.
pub struct OtherAgentSubject {
    agent: OtherAgent,
}

impl Subject for OtherAgentSubject {
    const ID: &'static str = "other-agent";

    fn new(dirs: &TestDirs) -> Self {
        Self {
            agent: OtherAgent::new(dirs),
        }
    }

    fn backend(&self) -> Arc<dyn AgentBackend> {
        Arc::new(self.agent.backend())
    }

    fn runs(&self) -> Vec<Run> {
        self.agent.records().iter().map(other_run).collect()
    }

    /// It records its conversation when it starts.
    fn kept(&self, conversation: &str, _line: &str) -> bool {
        self.agent
            .home()
            .join("conversations")
            .join(format!("{conversation}.json"))
            .is_file()
    }

    fn reading_hold(&self) -> PathBuf {
        self.agent.home().join("hold-reading")
    }

    fn turn_end_hook_hold(&self) -> Option<PathBuf> {
        Some(self.agent.home().join("hold-turn-end-hook"))
    }

    fn tool_hold(&self) -> Option<PathBuf> {
        None
    }

    fn hook_delay(&self) -> Option<PathBuf> {
        Some(self.agent.home().join("hook-delay-ms"))
    }

    /// It has no tested range, so it is never asked.
    fn report_version(&self, _version: &str) {}
}

/// A run of the other fake: its instructions are its instructions file, and
/// its skills the skill index in it, "- `<name>`: <description> (<path of
/// its SKILL.md>)".
fn other_run(record: &OtherAgentRecord) -> Run {
    let instructions = record.instructions.clone().unwrap_or_default();
    let skills = index_skills(&instructions);
    Run {
        id: record.run_id.clone(),
        pid: record.pid,
        conversation: record.conversation.clone(),
        cwd: PathBuf::from(&record.cwd),
        resumed: record.resumed,
        opening_prompt: record.opening_prompt.clone(),
        received: record.received.clone(),
        prompts: record.prompts.clone(),
        queued: record.queued.clone(),
        joined: Vec::new(),
        pastes: record
            .pastes
            .iter()
            .map(|paste| (paste.text.clone(), paste.with_submit))
            .collect(),
        submit_keys: record.submit_keys.clone(),
        interrupts: u64::from(record.interrupts),
        listening: record.listening,
        model: record.model.clone(),
        // It has no effort setting.
        effort: None,
        instructions,
        skills,
        skill_folders: Vec::new(),
        servers: record
            .mcp_servers
            .iter()
            .map(|(name, server)| (name.clone(), (server.url.clone(), server.bearer.clone())))
            .collect(),
        tool_calls: record
            .mcp_calls
            .iter()
            .map(|call| ToolCalled {
                server: call.server.clone(),
                tool: call.tool.clone(),
                is_error: call.is_error,
                text: call.text.clone(),
            })
            .collect(),
        actions: record
            .actions
            .iter()
            .map(|acted| Acted {
                kind: acted.kind.clone(),
                target: acted.target.clone(),
                answer: acted.answer.clone(),
                outcome: acted.outcome.clone(),
                // It asks only at its hook's ask: it has no mode of its own.
                asked: acted.answer.as_deref() == Some("ask"),
            })
            .collect(),
        launch_dir: record.launch_dir.as_deref().map(PathBuf::from),
        hooks: record.hooks.clone(),
        hook_events: record.hooks.iter().map(|ran| ran.event.clone()).collect(),
    }
}

/// The value `argv` gives the option `name`, the last time it gives one.
fn option_value(argv: &Value, name: &str) -> Option<String> {
    strings(argv)
        .windows(2)
        .rev()
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}

/// Each skill a skill index in `instructions` lists, "- `<name>`:
/// <description> (<path of its SKILL.md>)".
fn index_skills(instructions: &str) -> BTreeMap<String, PathBuf> {
    instructions
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("- `")?;
            let (name, rest) = rest.split_once('`')?;
            let path = rest.rsplit_once(" (")?.1.strip_suffix(')')?;
            Some((name.to_owned(), resolved(Path::new(path))))
        })
        .collect()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}
