//! Agents that start, list and stop their own children on the host: a host
//! whose sessions run the fake `claude` (`test/fake-agents/claude-code.mjs`)
//! and the other fake agent (`test/fake-agents/other-agent.mjs`), never a real
//! agent. A session's agent tools are called over HTTP with the URL and bearer
//! token the session itself was given, and `floti agent` is run from a
//! session's own shell, so nothing here is more than the session could do.
//!
//! No client is attached while a session works: a client starts the session
//! and goes, and comes back only to type into a session or to quit.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use floti_host::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use floti_host::agent::{AgentBackend, PlainCommandBackend};
use floti_host::agent_cli::{
    self, Command as Subcommand, ReadScreen as ReadCommand, Run as RunCommand,
    SendText as SendCommand, Start as StartCommand, Stop as StopCommand,
};
use floti_host::agent_definitions::{AgentDefinition, DefinitionSource, FixedDefinitions};
use floti_host::platform::launcher::{Native as NativeLauncher, ProgramLauncher};
use floti_host::platform::links::{FolderLinks, Native as NativeLinks};
use floti_host::platform::process_tree::{Native as NativeTree, ProcessTree};
use floti_host::platform::socket::Endpoint;
use floti_host::server::HostConfig;
use floti_host::testkit::{
    FakeAntigravity, FakeCodex, FakePi, GitRepo, OtherAgent, OtherAgentRecord, PATIENCE,
    RunningHost, ShellRun, TestClient, TestDirs, link_folder,
};
use floti_protocol::channel::{EventChannel, from_payload, to_payload};
use floti_protocol::channels::agent_desktop::{
    AgentDesktopAnswer, AgentDesktopCalls, AgentDesktopOutcome, AgentDesktopToolAnswer,
    AgentDesktopToolCall, DesktopOpen,
};
use floti_protocol::channels::common::{PermissionMode, SessionRecord};
use floti_protocol::channels::host::{
    HostQuit, HostQuitRequest, HostStop, HostStopReason, HostStopRequest,
};
use floti_protocol::channels::pi_setup::{PiSetupUndo, PiUndo};
use floti_protocol::channels::sessions::{
    CloseSessionRequest, HistoryRefresh, HistoryResume, Profile, ProfileRestore,
    RemoveSessionsRequest, RestoreSessionsRequest, RestoreSessionsResult, ResumeSessionRequest,
    SessionActivity, SessionActivityState, SessionClose, SessionConfirmAnswer,
    SessionConfirmRequest, SessionConfirmed, SessionExit, SessionFocus, SessionFocusRequest,
    SessionInterrupt, SessionInterruptRequest, SessionLastLines, SessionLastLinesRequest,
    SessionList, SessionRemove, SessionRestore, SessionStart, SessionToRestore,
    StartSessionRequest,
};
use floti_protocol::channels::workspace::{
    HostSettings, HostSettingsPatch, SettingsChanged, WriteSettings,
};
use floti_protocol::{BackendId, Knowable, Message};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::common::typed::is_line;

const TERMINAL: &[&str] = &["terminal"];

/// The two backends the host has, by id: the fake `claude` and the other fake.
const CLAUDE: &str = "claude-code";
const OTHER: &str = "other-agent";

/// The agents family, as a session's tool file names it.
const FAMILY: &str = "floti-agents";

// ---------------------------------------------------------------------------
// The agents the host is given
// ---------------------------------------------------------------------------

fn agents() -> Vec<AgentDefinition> {
    let mut builder = AgentDefinition::new("builder", [BackendId::new(CLAUDE)]);
    builder.permission = Some(PermissionMode::BypassPermissions);
    // One backend the host lacks, then one it has.
    let reviewer = AgentDefinition::new(
        "reviewer",
        [BackendId::new("missing-agent"), BackendId::new(OTHER)],
    );
    // A rule no backend's rules can read, and a mode the other fake lacks.
    let mut locked = AgentDefinition::new("locked", [BackendId::new(OTHER)]);
    locked.disallowed_tools = vec!["frobnicate(x)".to_owned()];
    let mut automatic = AgentDefinition::new("automatic", [BackendId::new(OTHER)]);
    automatic.permission = Some(PermissionMode::Auto);
    // A rule the user denies, which stays denied beside what is allowed.
    let mut careful = AgentDefinition::new("careful", [BackendId::new(CLAUDE)]);
    careful.disallowed_tools = vec!["Bash(floti agent stop:*)".to_owned()];
    // A body its backends are given as instructions on every launch.
    let mut briefed =
        AgentDefinition::new("briefed", [BackendId::new(CLAUDE), BackendId::new(OTHER)]);
    briefed.instructions = "Answer in one line.".to_owned();
    vec![builder, reviewer, locked, automatic, careful, briefed]
}

// ---------------------------------------------------------------------------
// A host with two backends
// ---------------------------------------------------------------------------

/// A host on the fake `claude` and the other fake, with a workspace profile
/// whose folder holds the projects the tests start sessions in.
struct World {
    endpoint: Endpoint,
    /// The fake `claude`'s config folder: `CLAUDE_CONFIG_DIR` for its runs.
    claude: PathBuf,
    other: OtherAgent,
    /// The workspace profile's folder: every project is in it.
    work: PathBuf,
    /// Last: fields drop in order.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let other = OtherAgent::new(&dirs);
        Self {
            endpoint: dirs.endpoint(),
            claude: resolved(&dirs.folder("claude config")),
            work: resolved(&dirs.folder("workspace")),
            other,
            dirs,
        }
    }

    /// The host's configuration with `extra` backends after the two fakes.
    fn config_with(&self, extra: Vec<Arc<dyn AgentBackend>>) -> HostConfig {
        let claude = ClaudeCodeSettings {
            search_first: Vec::new(),
            program: floti_host::testkit::node().into(),
            leading_args: vec![fake_claude().into_os_string()],
            config_dir: self.claude.clone(),
            pass_config_dir: true,
            // Signed in, as an agent's child takes only a backend that is.
            sign_in_var: Some("ANTHROPIC_API_KEY"),
        };
        let mut backends: Vec<Arc<dyn AgentBackend>> = vec![
            Arc::new(ClaudeCodeBackend::new(claude, Arc::new(NativeTree))),
            Arc::new(self.other.backend()),
        ];
        backends.extend(extra);
        HostConfig {
            run: Default::default(),
            folders: self.dirs.folders(),
            endpoint: self.endpoint.clone(),
            backends,
            inherited_env: std::env::vars_os()
                .filter(|(key, _)| {
                    !["SHELL", "HOME", "USERPROFILE"].contains(&&*key.to_string_lossy())
                })
                .chain([
                    (OsString::from("SHELL"), OsString::from("/bin/sh")),
                    (
                        OsString::from("HOME"),
                        self.dirs.home.clone().into_os_string(),
                    ),
                    (
                        OsString::from("USERPROFILE"),
                        self.dirs.home.clone().into_os_string(),
                    ),
                ])
                .collect(),
        }
    }

    /// A host that serves once this returns, with the agents above, and the
    /// workspace tracked.
    async fn host(&self) -> RunningHost {
        self.host_with(Vec::new()).await
    }

    /// As [`Self::host`], with `extra` backends after the two fakes.
    async fn host_with(&self, extra: Vec<Arc<dyn AgentBackend>>) -> RunningHost {
        self.host_on(self.config_with(extra)).await
    }

    /// As [`Self::host`], with the backends `config` gives.
    async fn host_on(&self, config: HostConfig) -> RunningHost {
        let source: Arc<dyn DefinitionSource> = Arc::new(FixedDefinitions(agents()));
        let (host, ()) = RunningHost::start_with(config, move |host| host.use_agents(source));
        // A client is welcomed once the host serves.
        drop(self.client().await);
        let known: i64 = self
            .db()
            .query_row(
                "SELECT count(*) FROM profiles WHERE name = 'workspace'",
                [],
                |row| row.get(0),
            )
            .expect("count the profiles");
        if known == 0 {
            self.profile("workspace", &self.work, None, None);
        }
        host
    }

    async fn client(&self) -> TestClient {
        TestClient::connect(&self.endpoint, TERMINAL).await
    }

    /// A folder in the workspace, which Floti tracks.
    fn project(&self, name: &str) -> PathBuf {
        resolved(&self.dirs.folder(&format!("workspace/{name}")))
    }

    /// A folder outside everything Floti tracks.
    fn outside(&self, name: &str) -> PathBuf {
        resolved(&self.dirs.folder(name))
    }

    /// The host's database, as a test reads it and writes fixtures into it.
    fn db(&self) -> rusqlite::Connection {
        let db =
            rusqlite::Connection::open(self.dirs.data.join("floti.db")).expect("open floti.db");
        db.busy_timeout(PATIENCE)
            .expect("wait for the host's writes");
        db
    }

    /// A saved profile, as the profiles editor writes one.
    fn profile(&self, name: &str, root: &Path, mode: Option<&str>, agents: Option<bool>) -> u64 {
        let db = self.db();
        db.execute(
            "INSERT INTO profiles (name, root, overlays, access, permission_mode, \
             agent, opening_prompt, session_agents) \
             VALUES (?1, ?2, '[]', '[]', ?3, NULL, NULL, ?4)",
            rusqlite::params![name, text(root), mode, agents],
        )
        .expect("insert a profile");
        u64::try_from(db.last_insert_rowid()).unwrap()
    }

    /// A saved profile that turns Remote Control on.
    fn remote_control_profile(&self, name: &str, root: &Path) -> u64 {
        let db = self.db();
        db.execute(
            "INSERT INTO profiles (name, root, overlays, access, remote_control)              VALUES (?1, ?2, '[]', '[]', 1)",
            rusqlite::params![name, text(root)],
        )
        .expect("insert a profile");
        u64::try_from(db.last_insert_rowid()).unwrap()
    }

    // -- sessions -----------------------------------------------------------

    /// A session on `backend` in `folder`, started by a client that is gone
    /// once the session is.
    async fn session(&self, backend: &str, folder: &Path, name: &str) -> Agent {
        self.session_as(request(folder, name, backend)).await
    }

    async fn session_as(&self, request: StartSessionRequest) -> Agent {
        let mut client = self.client().await;
        let record = client
            .request::<SessionStart>(&request)
            .await
            .expect("the session starts");
        drop(client);
        self.agent_of(record).await
    }

    /// The agent behind `record`, once its fake has logged its run.
    async fn agent_of(&self, record: SessionRecord) -> Agent {
        self.agent_after(record, &[]).await
    }

    /// As [`Self::agent_of`], for a run other than those in `seen`: a
    /// conversation reopened.
    async fn agent_after(&self, record: SessionRecord, seen: &[&Run]) -> Agent {
        let conversation = record
            .conversation_id
            .clone()
            .expect("the session has a conversation");
        let run = eventually("the agent to log its run", async || {
            self.runs_of(&conversation)
                .into_iter()
                .rev()
                .find(|run| seen.iter().all(|before| before.id != run.id))
        })
        .await;
        Agent { record, run }
    }

    /// The child `parent` started under `name`.
    async fn child_of(&self, parent: &Agent, name: &str) -> Agent {
        let id = self
            .child_id(parent.id(), name)
            .unwrap_or_else(|| panic!("{} has no child named {name}", parent.name()));
        let record = self.record(id).await;
        self.agent_of(record).await
    }

    fn child_id(&self, parent: u64, name: &str) -> Option<u64> {
        self.db()
            .query_row(
                "SELECT id FROM sessions WHERE parent_session_id = ?1 AND child_name = ?2",
                rusqlite::params![i64::try_from(parent).unwrap(), name],
                |row| row.get::<_, i64>(0),
            )
            .ok()
            .and_then(|id| u64::try_from(id).ok())
    }

    /// The newest row `parent` started under `name`: a resume adds a row
    /// under the same name.
    fn newest_child_id(&self, parent: u64, name: &str) -> Option<u64> {
        self.db()
            .query_row(
                "SELECT id FROM sessions WHERE parent_session_id = ?1 AND child_name = ?2 \
                 ORDER BY id DESC LIMIT 1",
                rusqlite::params![i64::try_from(parent).unwrap(), name],
                |row| row.get::<_, i64>(0),
            )
            .ok()
            .and_then(|id| u64::try_from(id).ok())
    }

    /// What column `column` of session `id`'s row holds, as text.
    fn row_text(&self, id: u64, column: &str) -> Option<String> {
        self.db()
            .query_row(
                &format!("SELECT CAST({column} AS TEXT) FROM sessions WHERE id = ?1"),
                [i64::try_from(id).unwrap()],
                |row| row.get(0),
            )
            .unwrap_or_else(|err| panic!("read {column} of session {id}: {err}"))
    }

    /// A child of `parent` that has said something, so its conversation is on
    /// record, and has then been stopped and is gone. `arguments` start it and
    /// name it.
    async fn ended_child(&self, parent: &Agent, arguments: Value) -> Agent {
        const SAID: &str = "remember this";
        let name = arguments["name"].as_str().expect("a name").to_owned();
        parent.start(arguments).await.done();
        let child = self.child_of(parent, &name).await;
        self.say_on_record(&child, SAID).await;
        parent.stop(&name).await.done();
        self.ended("the child to end", &[child.id()]).await;
        self.gone("its process to end", &[&child]).await;
        child
    }

    /// The run `parent` has under `name` now, which is not `before`'s.
    async fn resumed(&self, parent: &Agent, name: &str, before: &Agent) -> Agent {
        let id = self
            .newest_child_id(parent.id(), name)
            .unwrap_or_else(|| panic!("{} has no child named {name}", parent.name()));
        assert_ne!(id, before.id(), "a resume is a row of its own");
        let record = self.record(id).await;
        self.agent_after(record, &[&before.run]).await
    }

    /// Every session the host has a row for.
    async fn sessions(&self) -> Vec<SessionRecord> {
        let mut client = self.client().await;
        client
            .request::<SessionList>(&())
            .await
            .expect("the sessions are listed")
    }

    async fn record(&self, id: u64) -> SessionRecord {
        self.sessions()
            .await
            .into_iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("no session {id}"))
    }

    /// What the row of session `id` says: `running` or `exited`.
    fn status(&self, id: u64) -> String {
        self.db()
            .query_row(
                "SELECT status FROM sessions WHERE id = ?1",
                [i64::try_from(id).unwrap()],
                |row| row.get(0),
            )
            .unwrap_or_else(|err| panic!("read session {id}: {err}"))
    }

    fn mode_of(&self, id: u64) -> Option<String> {
        self.db()
            .query_row(
                "SELECT permission_mode FROM sessions WHERE id = ?1",
                [i64::try_from(id).unwrap()],
                |row| row.get(0),
            )
            .expect("read a session's mode")
    }

    /// Every row's id, status and place in a chain, as one text: what a call
    /// that reached a session it was not to would have changed.
    fn fingerprint(&self) -> String {
        let db = self.db();
        let mut select = db
            .prepare(
                "SELECT id, status, coalesce(child_name, ''), coalesce(parent_session_id, 0) \
                 FROM sessions ORDER BY id",
            )
            .expect("prepare");
        select
            .query_map([], |row| {
                Ok(format!(
                    "{}:{}:{}:{}",
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?
                ))
            })
            .expect("query")
            .map(|row| row.expect("a row"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// How many rows were started by an agent tool.
    fn children_made(&self) -> i64 {
        self.db()
            .query_row(
                "SELECT count(*) FROM sessions WHERE child_name IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .expect("count the children")
    }

    /// Waits until every session in `ids` has ended.
    async fn ended(&self, what: &str, ids: &[u64]) {
        eventually(what, async || {
            ids.iter()
                .all(|id| self.status(*id) != "running")
                .then_some(())
        })
        .await;
    }

    /// Waits until every process of `agents` is gone.
    async fn gone(&self, what: &str, agents: &[&Agent]) {
        eventually(what, async || {
            agents
                .iter()
                .all(|agent| !alive(agent.run.pid))
                .then_some(())
        })
        .await;
    }

    // -- runs ---------------------------------------------------------------

    /// Every run of a conversation either fake logged, by pid.
    fn runs_of(&self, conversation: &str) -> Vec<Run> {
        let mut runs: Vec<Run> = self
            .claude_logs()
            .iter()
            .filter(|log| log["sessionId"].as_str() == Some(conversation))
            .map(Run::of_claude)
            .collect();
        runs.extend(
            self.other
                .records()
                .iter()
                .filter(|record| record.conversation == conversation)
                .map(Run::of_other),
        );
        runs.sort_by_key(|run| run.pid);
        runs
    }

    /// Whether the fake `claude` ran `conversation`, rather than the other
    /// fake.
    fn is_claude_run(&self, conversation: &str) -> bool {
        self.claude_logs()
            .iter()
            .any(|log| log["sessionId"].as_str() == Some(conversation))
    }

    /// Whether the fake `claude`'s transcript of `conversation`, wherever
    /// under `projects` its folder put it, holds `text`.
    fn transcript_holds(&self, conversation: &str, text: &str) -> bool {
        let Ok(folders) = std::fs::read_dir(self.claude.join("projects")) else {
            return false;
        };
        folders.flatten().any(|folder| {
            std::fs::read_to_string(folder.path().join(format!("{conversation}.jsonl")))
                .is_ok_and(|transcript| transcript.contains(text))
        })
    }

    fn claude_logs(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.claude.join("fake-agent")) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                if path.extension()? != "json" {
                    return None;
                }
                serde_json::from_slice(&std::fs::read(path).ok()?).ok()
            })
            .collect()
    }

    /// The run `agent` was read from, read again.
    fn reread(&self, agent: &Agent) -> Run {
        let conversation = agent
            .record
            .conversation_id
            .as_deref()
            .expect("a conversation");
        self.runs_of(conversation)
            .into_iter()
            .find(|run| run.pid == agent.run.pid)
            .expect("the run's log")
    }

    /// Every run of either fake: one more than before means a process started.
    fn run_count(&self) -> usize {
        self.claude_logs().len() + self.other.records().len()
    }

    // -- a client at work ----------------------------------------------------

    async fn settings(&self, patch: HostSettingsPatch) {
        let mut client = self.client().await;
        client
            .request::<WriteSettings>(&patch)
            .await
            .expect("the settings are written");
    }

    /// Ends `agent` as Floti's End does.
    async fn close(&self, agent: &Agent) {
        let mut client = self.client().await;
        client
            .request::<SessionClose>(&CloseSessionRequest {
                id: agent.id(),
                force: true,
            })
            .await
            .expect("the session closes");
    }

    /// A client quits, and the sessions its device started end with it when
    /// `end` says so.
    async fn quit(&self, end: bool) {
        let mut client = self.client().await;
        client
            .request::<HostQuit>(&HostQuitRequest { end })
            .await
            .expect("the quit is taken");
    }

    /// Types `line` at `agent`'s prompt and waits until it took it.
    /// Types `line` into `agent` as a prompt and waits until its
    /// conversation holds it, so a stop or a crash that follows leaves a
    /// conversation to index and resume. The fake `claude` logs a line as
    /// taken before it writes it to its history and transcript, and writes
    /// its answer last, so the answer in the transcript is the mark; the
    /// other fake records its conversation when it starts.
    async fn say_on_record(&self, agent: &Agent, line: &str) {
        self.type_line(agent, line).await;
        let conversation = agent
            .record
            .conversation_id
            .clone()
            .expect("a conversation");
        if self.is_claude_run(&conversation) {
            eventually("the prompt to be in its transcript", async || {
                self.transcript_holds(&conversation, &format!("You said: {line}"))
                    .then_some(())
            })
            .await;
        }
    }

    async fn type_line(&self, agent: &Agent, line: &str) {
        // A line typed before is taken again only when it is counted again.
        let taken = |agent: &Agent| {
            self.reread(agent)
                .received
                .iter()
                .filter(|got| *got == line)
                .count()
        };
        let before = taken(agent);
        let mut client = self.client().await;
        client.attach(1, agent.id()).await;
        client.type_into(1, format!("{line}\r").as_bytes()).await;
        eventually("the agent to take the line", async || {
            (taken(agent) > before).then_some(())
        })
        .await;
        drop(client);
    }

    /// Runs `command` in `agent`'s own shell, as its shell tool does, and
    /// waits for it to finish.
    async fn shell(&self, agent: &Agent, command: &str) -> ShellRun {
        let before = self.reread(agent).shell.len();
        self.type_line(agent, &format!("/shell {command}")).await;
        eventually(
            &format!("the shell command {command:?} to finish"),
            async || {
                self.reread(agent)
                    .shell
                    .get(before)
                    .filter(|ran| ran.code.is_some())
                    .cloned()
            },
        )
        .await
    }
}

fn request(folder: &Path, name: &str, backend: &str) -> StartSessionRequest {
    StartSessionRequest {
        cwd: text(folder),
        cols: 80,
        rows: 24,
        name: Some(name.to_owned()),
        backend: Some(BackendId::new(backend)),
        ..StartSessionRequest::default()
    }
}

// ---------------------------------------------------------------------------
// A session, and what it was given
// ---------------------------------------------------------------------------

/// One run of either fake, as it logged itself.
#[derive(Debug, Clone)]
struct Run {
    /// This run's alone, where a later run can have its pid.
    id: String,
    pid: u32,
    argv: Vec<String>,
    opening_prompt: Option<String>,
    /// Whether it reopened a conversation.
    resumed: bool,
    /// The name it was told to run Remote Control under, when it was.
    remote_control: Option<String>,
    /// The instructions it was given to add to its own, when it was given any.
    instructions: Option<String>,
    /// The tool servers it loaded, by name: URL and bearer token.
    servers: BTreeMap<String, (String, String)>,
    received: Vec<String>,
    shell: Vec<ShellRun>,
    /// Each bracketed paste it took as one block: the text, and whether the
    /// submit key arrived in the same read.
    pastes: Vec<(String, bool)>,
    /// The key that submitted each of `received`.
    submit_keys: Vec<String>,
    /// Each line it took as a turn, in the order the turns ran.
    prompts: Vec<String>,
    /// Each line typed while a turn was running.
    queued: Vec<String>,
    /// How many times its stop key ended a turn.
    interrupts: u64,
    /// Whether it reads its terminal yet.
    listening: bool,
    /// The rules its launch wrote for `floti hook`, in Floti's grammar:
    /// allowed, then denied. `None` for an agent whose argv carries its rules.
    rules: Option<(Vec<String>, Vec<String>)>,
}

impl Run {
    fn of_claude(log: &Value) -> Self {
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
        Self {
            id: log["runId"].as_str().expect("a run's id").to_owned(),
            pid: u32::try_from(log["pid"].as_u64().expect("a pid")).unwrap(),
            argv: strings(&log["argv"]),
            opening_prompt: log["openingPrompt"].as_str().map(str::to_owned),
            resumed: log["resumed"].as_bool().unwrap_or(false),
            remote_control: log["remoteControl"].as_str().map(str::to_owned),
            instructions: log["composedInstructions"].as_str().map(str::to_owned),
            servers,
            received: strings(&log["received"]),
            shell: serde_json::from_value(log["shell"].clone()).unwrap_or_default(),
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
            prompts: strings(&log["prompts"]),
            queued: strings(&log["queued"]),
            interrupts: log["interrupts"].as_u64().unwrap_or(0),
            listening: log["listening"].as_bool().unwrap_or(false),
            rules: log["launchDir"]
                .as_str()
                .and_then(|dir| floti_host::testkit::launch_rules_in(std::path::Path::new(dir))),
        }
    }

    fn of_other(record: &OtherAgentRecord) -> Self {
        Self {
            id: record.run_id.clone(),
            pid: record.pid,
            argv: record.argv.clone(),
            opening_prompt: record.opening_prompt.clone(),
            resumed: record.resumed,
            remote_control: None,
            instructions: record.instructions.clone(),
            servers: record
                .mcp_servers
                .iter()
                .map(|(name, server)| (name.clone(), (server.url.clone(), server.bearer.clone())))
                .collect(),
            received: record.received.clone(),
            shell: record.shell.clone(),
            pastes: record
                .pastes
                .iter()
                .map(|paste| (paste.text.clone(), paste.with_submit))
                .collect(),
            submit_keys: record.submit_keys.clone(),
            prompts: record.prompts.clone(),
            queued: record.queued.clone(),
            interrupts: u64::from(record.interrupts),
            listening: record.listening,
            rules: record.rules(),
        }
    }

    /// The tools and commands its launch lets it use without asking.
    fn allowed(&self) -> Vec<String> {
        match &self.rules {
            Some((allowed, _)) => allowed.clone(),
            None => values_after(&self.argv, "--allowedTools"),
        }
    }

    /// The tools its launch never lets it use.
    fn disallowed(&self) -> Vec<String> {
        match &self.rules {
            Some((_, denied)) => denied.clone(),
            None => values_after(&self.argv, "--disallowedTools"),
        }
    }

    /// The tool servers it was given, sorted.
    fn server_names(&self) -> Vec<String> {
        self.servers.keys().cloned().collect()
    }
}

/// A session and the run it started, with the token it was given.
#[derive(Debug, Clone)]
struct Agent {
    record: SessionRecord,
    run: Run,
}

/// A tool's answer: whether it failed, and the blocks of text it gave.
#[derive(Debug)]
struct Called {
    failed: bool,
    blocks: Vec<String>,
}

impl Called {
    fn text(&self) -> &str {
        self.blocks.first().map_or("", String::as_str)
    }

    /// The JSON block of an answer that succeeded.
    fn done(&self) -> Value {
        assert!(!self.failed, "the call was refused: {self:?}");
        serde_json::from_str(self.blocks.get(1).expect("a JSON block")).expect("JSON")
    }

    /// The sentence of an answer that was refused.
    fn refused(&self) -> &str {
        assert!(self.failed, "the call was not refused: {self:?}");
        self.text()
    }
}

impl Agent {
    fn id(&self) -> u64 {
        self.record.id
    }

    fn name(&self) -> &str {
        &self.record.name
    }

    /// The agents family's URL and the session's token. A session without the
    /// family has the route all the same, at the address of its other tools,
    /// and only its token to try there.
    fn route(&self) -> (String, String) {
        if let Some((url, token)) = self.run.servers.get(FAMILY) {
            return (url.clone(), token.clone());
        }
        let (url, token) = self
            .run
            .servers
            .values()
            .next()
            .expect("the session was given some tool server");
        let (base, _) = url.rsplit_once("/mcp").expect("a route");
        (format!("{base}/mcp/agents"), token.clone())
    }

    /// The HTTP status of `method` at the agents route with this token.
    async fn status_of(&self, method: &str) -> u16 {
        let (url, token) = self.route();
        rpc(&url, Some(&token), method, json!({})).await.status
    }

    async fn call(&self, tool: &str, arguments: Value) -> Called {
        let (url, token) = self.route();
        called(&url, &token, tool, arguments).await
    }

    async fn start(&self, arguments: Value) -> Called {
        self.call("agents_start", arguments).await
    }

    async fn list(&self) -> Called {
        self.call("agents_list", json!({})).await
    }

    async fn stop(&self, child: &str) -> Called {
        self.call("agents_stop", json!({ "child": child })).await
    }

    /// The names of its running children, as `agents_list` shows them.
    async fn children(&self) -> Vec<String> {
        self.list().await.done()["children"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|child| child["name"].as_str().expect("a name").to_owned())
            .collect()
    }

    /// The names of the tools it lists, sorted.
    async fn tool_names(&self) -> Vec<String> {
        let (url, token) = self.route();
        let result = rpc(&url, Some(&token), "tools/list", json!({}))
            .await
            .result();
        let mut names: Vec<String> = result["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .map(|tool| tool["name"].as_str().expect("a name").to_owned())
            .collect();
        names.sort();
        names
    }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The fake `claude`, run by Node.
fn fake_claude() -> PathBuf {
    resolved(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("test")
            .join("fake-agents")
            .join("claude-code.mjs"),
    )
}

/// `path` with links resolved, in the form a process reports its own folder
/// in (no `\\?\` on Windows).
fn resolved(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) => PathBuf::from(plain),
        None => canonical,
    }
}

fn same_folder(a: &Path, b: &Path) -> bool {
    a == b || resolved(a) == resolved(b)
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

/// What a Claude Code launch's `--disallowedTools` backs its deny rules up
/// with, less the deny of its own launch folder that every launch has.
fn backstop(argv: &[String]) -> Vec<String> {
    let own = value_of(argv, "--settings")
        .and_then(|file| std::path::Path::new(file).parent()?.file_name())
        .map(|name| format!("/{}/**)", name.to_string_lossy()))
        .expect("a launch folder");
    values_after(argv, "--disallowedTools")
        .into_iter()
        .filter(|rule| !rule.ends_with(&own))
        .collect()
}

/// The arguments after `flag` up to the next flag.
fn values_after(argv: &[String], flag: &str) -> Vec<String> {
    argv.iter()
        .skip_while(|arg| *arg != flag)
        .skip(1)
        .take_while(|arg| !arg.starts_with("--"))
        .cloned()
        .collect()
}

/// The argument after the first `flag`.
fn value_of<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    argv.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_str())
}

fn alive(pid: u32) -> bool {
    NativeTree.is_alive(pid) != Knowable::Known(false)
}

/// Waits until `check` passes, retrying a failure for the patience.
async fn eventually<T>(what: &str, mut check: impl AsyncFnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = check().await {
            return found;
        }
        assert!(Instant::now() < deadline, "{what} within {PATIENCE:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// ---------------------------------------------------------------------------
// HTTP, as an MCP client speaks it
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Reply {
    status: u16,
    body: Vec<u8>,
}

impl Reply {
    fn result(&self) -> Value {
        assert_eq!(self.status, 200, "{self:?}");
        // A call that may wait answers as an event stream: one `data:` line
        // holds the JSON-RPC answer.
        let text = String::from_utf8_lossy(&self.body);
        let json = text
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("data:"))
            .map_or(text.as_ref(), str::trim);
        let answer: Value =
            serde_json::from_str(json).unwrap_or_else(|err| panic!("{err}: {text}"));
        assert!(answer.get("error").is_none(), "{answer}");
        answer["result"].clone()
    }
}

/// `http://<address><path>` split.
fn split_url(url: &str) -> (SocketAddr, String) {
    let rest = url.strip_prefix("http://").expect("an http URL");
    let (address, path) = rest.split_at(rest.find('/').expect("a path"));
    (address.parse().expect("an address"), path.to_owned())
}

/// One POST of `body` to `url`, carrying `token` when there is one.
async fn post(url: &str, token: Option<&str>, body: &Value) -> Reply {
    let (address, path) = split_url(url);
    let body = body.to_string();
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\
         Accept: application/json, text/event-stream\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n",
        body.len()
    );
    if let Some(token) = token {
        head.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    head.push_str("\r\n");
    tokio::time::timeout(PATIENCE, async {
        let mut stream = TcpStream::connect(address).await.expect("connect");
        stream.write_all(head.as_bytes()).await.expect("send");
        stream.write_all(body.as_bytes()).await.expect("send");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.expect("read");
        parse_reply(&answer)
    })
    .await
    .expect("an answer within the patience")
}

fn parse_reply(answer: &[u8]) -> Reply {
    let end = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a head");
    let head = String::from_utf8_lossy(&answer[..end]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("a status");
    let chunked = head.lines().any(|line| {
        line.to_ascii_lowercase()
            .starts_with("transfer-encoding: chunked")
    });
    let mut body = answer[end + 4..].to_vec();
    if chunked {
        let mut plain = Vec::new();
        let mut rest = body.as_slice();
        while let Some(at) = rest.windows(2).position(|window| window == b"\r\n") {
            let size = usize::from_str_radix(std::str::from_utf8(&rest[..at]).unwrap().trim(), 16)
                .expect("a chunk size");
            if size == 0 {
                break;
            }
            plain.extend_from_slice(&rest[at + 2..at + 2 + size]);
            rest = &rest[at + 2 + size + 2..];
        }
        body = plain;
    }
    Reply { status, body }
}

async fn rpc(url: &str, token: Option<&str>, method: &str, params: Value) -> Reply {
    post(
        url,
        token,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }),
    )
    .await
}

async fn called(url: &str, token: &str, tool: &str, arguments: Value) -> Called {
    let result = rpc(
        url,
        Some(token),
        "tools/call",
        json!({ "name": tool, "arguments": arguments }),
    )
    .await
    .result();
    Called {
        failed: result["isError"].as_bool().unwrap_or(false),
        blocks: result["content"]
            .as_array()
            .expect("content")
            .iter()
            .filter_map(|block| block["text"].as_str().map(str::to_owned))
            .collect(),
    }
}

/// `floti agent`'s own code, run against the agents route with a token, off
/// the test's runtime: it speaks blocking HTTP, as the program does.
async fn subcommand(command: Subcommand, url: String, token: String) -> agent_cli::Outcome {
    tokio::task::spawn_blocking(move || agent_cli::execute(&command, &url, &token))
        .await
        .expect("the subcommand ran")
}

fn cli_start(task: &str) -> StartCommand {
    StartCommand {
        task: task.to_owned(),
        ..StartCommand::default()
    }
}

fn cli_send(child: &str, text: &str, interrupt: bool) -> SendCommand {
    SendCommand {
        child: child.to_owned(),
        text: text.to_owned(),
        cancel: None,
        interrupt,
        now: false,
        wait: false,
        json: false,
    }
}

fn cli_stop(child: &str) -> StopCommand {
    StopCommand {
        child: child.to_owned(),
        keep: false,
        json: false,
    }
}

// ---------------------------------------------------------------------------
// The family a session is given
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s1_a_session_on_either_backend_gets_a_floti_agents_entry_and_lists_its_eight_tools() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("alpha");

    for (backend, name) in [(CLAUDE, "one"), (OTHER, "two")] {
        let agent = world.session(backend, &folder, name).await;
        assert!(
            agent.run.server_names().contains(&FAMILY.to_owned()),
            "{backend}: {:?}",
            agent.run.server_names()
        );
        // A session a person started has no parent, so no `agents_report`.
        assert_eq!(
            agent.tool_names().await,
            [
                "agents_available",
                "agents_list",
                "agents_read",
                "agents_rename",
                "agents_run",
                "agents_send",
                "agents_start",
                "agents_stop",
                "agents_wait"
            ],
            "{backend}"
        );
        let (url, token) = agent.route();
        assert!(url.ends_with("/mcp/agents"), "{url}");
        let initialised = rpc(
            &url,
            Some(&token),
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" },
            }),
        )
        .await
        .result();
        assert_eq!(initialised["serverInfo"]["name"], FAMILY);
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s2_with_the_setting_off_or_the_profile_off_a_session_has_no_entry_no_tool_and_a_404_at_the_route()
 {
    let world = World::new();
    let host = world.host().await;
    let quiet_folder = world.project("quiet");
    let quiet = world.profile("quiet", &quiet_folder, None, Some(false));

    // The setting on, the profile off.
    for backend in [CLAUDE, OTHER] {
        let mut asked = request(&quiet_folder, &format!("quiet {backend}"), backend);
        asked.profile_id = Some(quiet);
        let agent = world.session_as(asked).await;
        assert!(
            !agent.run.server_names().contains(&FAMILY.to_owned()),
            "{backend}: {:?}",
            agent.run.server_names()
        );
        assert!(
            agent
                .run
                .allowed()
                .iter()
                .all(|rule| !rule.contains("floti-agents") && !rule.contains("floti agent")),
            "{backend}: {:?}",
            agent.run.allowed()
        );
        assert_eq!(agent.status_of("tools/list").await, 404, "{backend}");
        assert_eq!(agent.status_of("tools/call").await, 404, "{backend}");
    }

    // The profile off reaches a child too: it runs in that folder, under that
    // profile, and is given nothing.
    let parent = world.session(CLAUDE, &world.project("loud"), "loud").await;
    parent
        .start(json!({ "task": "work quietly", "folder": text(&quiet_folder), "name": "mouse" }))
        .await
        .done();
    let mouse = world.child_of(&parent, "mouse").await;
    assert!(!mouse.run.server_names().contains(&FAMILY.to_owned()));
    assert_eq!(mouse.status_of("tools/call").await, 404);

    // The setting off.
    world
        .settings(HostSettingsPatch {
            session_agents: Some(false),
            ..HostSettingsPatch::default()
        })
        .await;
    for backend in [CLAUDE, OTHER] {
        let agent = world
            .session(backend, &world.project("loud"), &format!("off {backend}"))
            .await;
        assert!(
            !agent.run.server_names().contains(&FAMILY.to_owned()),
            "{backend}: {:?}",
            agent.run.server_names()
        );
        assert_eq!(agent.status_of("tools/list").await, 404, "{backend}");
    }
    // A session that had the family loses its route at once, and has it back
    // with the setting.
    assert_eq!(parent.status_of("tools/list").await, 404);
    world
        .settings(HostSettingsPatch {
            session_agents: Some(true),
            ..HostSettingsPatch::default()
        })
        .await;
    assert_eq!(parent.status_of("tools/list").await, 200);
    host.stop(HostStopReason::Stop).await;
}

/// A client turns "Sessions can start agents" off on the host. Another client
/// attached to the same host hears it at once, and a session the host starts
/// after has no floti-agents, whichever client started it: the setting is the
/// host's, not any one device's.
#[tokio::test(flavor = "multi_thread")]
async fn agents_turned_off_by_one_client_reach_every_client_and_every_later_session() {
    const SETTINGS: u64 = 1;
    let world = World::new();
    let host = world.host().await;
    let mut other_device = world.client().await;
    let before: HostSettings = match other_device
        .subscribe_on(SETTINGS, SettingsChanged::NAME)
        .await
    {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("settings:changed starts with its state, not {other:?}"),
    };
    assert!(before.session_agents);

    world
        .settings(HostSettingsPatch {
            session_agents: Some(false),
            ..HostSettingsPatch::default()
        })
        .await;
    let deadline = Instant::now() + PATIENCE;
    let heard: HostSettings = loop {
        match other_device
            .next(deadline.saturating_duration_since(Instant::now()))
            .await
        {
            Some(Message::Event(event)) if event.subscription == SETTINGS => {
                break from_payload(&event.payload).unwrap();
            }
            Some(_) => {}
            None => panic!("the other client heard no settings:changed within {PATIENCE:?}"),
        }
    };
    assert!(!heard.session_agents);

    let agent = world
        .session(CLAUDE, &world.project("after"), "after")
        .await;
    assert!(
        !agent.run.server_names().contains(&FAMILY.to_owned()),
        "{:?}",
        agent.run.server_names()
    );
    assert_eq!(agent.status_of("tools/list").await, 404);
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Starting a child
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s4_a_child_starts_in_its_parents_folder_with_the_task_as_its_prompt_under_the_profile_holding_it()
 {
    let world = World::new();
    let host = world.host().await;
    let inner_root = world.project("inner");
    let inner = world.profile("inner", &inner_root, None, None);
    let folder = resolved(&world.dirs.folder("workspace/inner/src"));

    for (parent_backend, child_backend) in [(CLAUDE, OTHER), (OTHER, CLAUDE)] {
        let parent = world
            .session(parent_backend, &folder, &format!("parent {parent_backend}"))
            .await;
        let task = format!("write the release notes for {child_backend}");
        let started = parent
            .start(json!({ "task": task, "backend": child_backend }))
            .await;
        let answer = started.done();
        assert_eq!(answer["name"], "default", "{answer}");
        assert_eq!(answer["backend"], child_backend);
        assert!(
            started.text().starts_with("Started default."),
            "{started:?}"
        );
        assert!(same_folder(
            Path::new(answer["folder"].as_str().unwrap()),
            &folder
        ));

        let child = world.child_of(&parent, "default").await;
        assert!(same_folder(Path::new(&child.record.cwd), &folder));
        assert_eq!(child.record.backend, BackendId::new(child_backend));
        assert_eq!(
            child.record.profile_id,
            Some(inner),
            "the profile holding it"
        );
        assert_eq!(child.record.parent_id, Some(parent.id()));
        assert_eq!(child.record.agent.as_deref(), Some("default"));
        assert_eq!(child.run.opening_prompt.as_deref(), Some(task.as_str()));
        assert!(child.run.argv.contains(&task), "{:?}", child.run.argv);

        // A second child of the same name is numbered.
        let again = parent.start(json!({ "task": "again" })).await.done();
        assert_eq!(again["name"], "default-2");
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s5_a_folder_outside_everything_tracked_is_refused_by_name_by_dots_and_by_a_link_out() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("proj");
    let outside = world.outside("outside");
    let link = folder.join("escape");
    link_folder(&outside, &link);
    let parent = world.session(CLAUDE, &folder, "parent").await;
    let runs = world.run_count();

    let outside_text = text(&outside);
    let tries: [(&str, String); 6] = [
        ("named directly", outside_text.clone()),
        ("through ..", "../../outside".to_owned()),
        ("through a link", "escape".to_owned()),
        ("below a link", "escape/not-made-yet".to_owned()),
        ("through .. after a link", "escape/../proj".to_owned()),
        ("a link spelled absolute", text(&link)),
    ];
    for (how, folder_asked) in tries {
        let refused = parent
            .start(json!({ "task": "go there", "folder": folder_asked }))
            .await;
        assert!(
            refused.refused().contains("not a folder Floti tracks"),
            "{how}: {refused:?}"
        );
    }
    assert_eq!(world.children_made(), 0, "no session started");
    assert_eq!(world.run_count(), runs, "no process started");

    // A folder inside the project is tracked.
    resolved(&world.dirs.folder("workspace/proj/sub"));
    let started = parent
        .start(json!({ "task": "go there", "folder": "sub" }))
        .await
        .done();
    assert!(same_folder(
        Path::new(started["folder"].as_str().unwrap()),
        &folder.join("sub")
    ));

    // The link goes before the folders around it do.
    NativeLinks.unlink_folder(&link).expect("unlink");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s6_a_child_runs_in_auto_or_its_agents_mode_held_back_only_by_a_parent_in_plan_dont_ask_or_bypass()
 {
    let world = World::new();
    let host = world.host().await;
    let bypassy = world.project("bypassy");
    world.profile("bypassy", &bypassy, Some("bypassPermissions"), None);
    let manual = world.project("manual");
    world.profile("manual", &manual, Some("manual"), None);
    let plain = world.project("plain");

    let in_mode = |folder: &Path, mode: PermissionMode, name: &str| {
        let mut asked = request(folder, name, CLAUDE);
        asked.permission_mode = Some(mode);
        asked
    };

    // A parent in plan: the agent asks for bypass, and the child plans.
    let planner = world
        .session_as(in_mode(&plain, PermissionMode::Plan, "planner"))
        .await;
    planner
        .start(json!({ "task": "build", "agent": "builder", "name": "by-agent" }))
        .await
        .done();
    let by_agent = world.child_of(&planner, "by-agent").await;
    assert_eq!(world.mode_of(by_agent.id()).as_deref(), Some("plan"));
    assert_eq!(
        value_of(&by_agent.run.argv, "--permission-mode"),
        Some("plan")
    );

    // A parent in plan: the child's profile asks for bypass, and the child plans.
    let planner = world
        .session_as(in_mode(&bypassy, PermissionMode::Plan, "planner 2"))
        .await;
    planner
        .start(json!({ "task": "build", "name": "by-profile" }))
        .await
        .done();
    let by_profile = world.child_of(&planner, "by-profile").await;
    assert_eq!(world.mode_of(by_profile.id()).as_deref(), Some("plan"));

    // A parent in bypass whose child's profile says manual: manual.
    let bypasser = world
        .session_as(in_mode(
            &manual,
            PermissionMode::BypassPermissions,
            "bypasser",
        ))
        .await;
    bypasser
        .start(json!({ "task": "build", "name": "stricter" }))
        .await
        .done();
    let stricter = world.child_of(&bypasser, "stricter").await;
    assert_eq!(world.mode_of(stricter.id()).as_deref(), Some("manual"));
    assert_eq!(
        value_of(&stricter.run.argv, "--permission-mode"),
        Some("manual")
    );

    // A parent in bypass keeps what the agent asks for: nothing is above it.
    bypasser
        .start(
            json!({ "task": "build", "agent": "builder", "name": "equal", "folder": text(&plain) }),
        )
        .await
        .done();
    let equal = world.child_of(&bypasser, "equal").await;
    assert_eq!(
        world.mode_of(equal.id()).as_deref(),
        Some("bypassPermissions")
    );

    // A parent launched in no mode: an agent that names none runs in auto, and
    // one that asks for bypass gets auto too.
    let unset = world.session(CLAUDE, &plain, "unset").await;
    unset
        .start(json!({ "task": "build", "name": "plain-kid" }))
        .await
        .done();
    let plain_kid = world.child_of(&unset, "plain-kid").await;
    assert_eq!(world.mode_of(plain_kid.id()).as_deref(), Some("auto"));
    assert_eq!(
        value_of(&plain_kid.run.argv, "--permission-mode"),
        Some("auto")
    );
    unset
        .start(json!({ "task": "build", "agent": "builder", "name": "no-bypass" }))
        .await
        .done();
    let no_bypass = world.child_of(&unset, "no-bypass").await;
    assert_eq!(world.mode_of(no_bypass.id()).as_deref(), Some("auto"));
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A parent ends
// ---------------------------------------------------------------------------

/// A parent on the first backend, its child on the second with `can_start`,
/// and that child's own child on the first.
struct Chain {
    parent: Agent,
    child: Agent,
    grandchild: Agent,
}

async fn chain(world: &World, folder: &Path) -> Chain {
    let parent = world.session(CLAUDE, folder, "parent").await;
    parent
        .start(json!({ "task": "lead", "backend": OTHER, "can_start": true, "name": "middle" }))
        .await
        .done();
    let child = world.child_of(&parent, "middle").await;
    child
        .start(json!({ "task": "do the work", "backend": CLAUDE, "name": "leaf" }))
        .await
        .done();
    let grandchild = world.child_of(&child, "leaf").await;
    Chain {
        parent,
        child,
        grandchild,
    }
}

impl Chain {
    /// The child and grandchild end, processes included.
    async fn below_end(&self, world: &World) {
        world
            .ended(
                "the child and grandchild to end",
                &[self.child.id(), self.grandchild.id()],
            )
            .await;
        world
            .gone(
                "the child and grandchild processes to end",
                &[&self.child, &self.grandchild],
            )
            .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s7_when_a_parent_exits_on_its_own_its_child_and_grandchild_end_with_it() {
    let world = World::new();
    let host = world.host().await;
    let chain = chain(&world, &world.project("exit")).await;
    world.type_line(&chain.parent, "/exit").await;
    chain.below_end(&world).await;
    assert_ne!(world.status(chain.parent.id()), "running");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s7_when_a_parent_stops_a_child_the_agents_below_it_end_and_the_parent_runs_on() {
    let world = World::new();
    let host = world.host().await;
    let chain = chain(&world, &world.project("stop")).await;
    let stopped = chain.parent.stop("middle").await;
    let answer = stopped.done();
    assert_eq!(answer["stopped"], "middle");
    assert_eq!(answer["also"], json!(["leaf"]));
    assert!(stopped.text().contains("leaf"), "{stopped:?}");
    chain.below_end(&world).await;
    assert_eq!(world.status(chain.parent.id()), "running");
    assert!(chain.parent.children().await.is_empty());
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s7_when_floti_ends_a_parent_its_child_and_grandchild_end_with_it() {
    let world = World::new();
    let host = world.host().await;
    let chain = chain(&world, &world.project("end")).await;
    world.close(&chain.parent).await;
    chain.below_end(&world).await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s7_when_a_client_quits_ending_its_sessions_the_parents_child_and_grandchild_end_too() {
    let world = World::new();
    let host = world.host().await;
    let chain = chain(&world, &world.project("quit")).await;
    world.quit(true).await;
    world.ended("the parent to end", &[chain.parent.id()]).await;
    chain.below_end(&world).await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s8_an_outliving_child_runs_on_names_its_parent_and_is_the_resumed_parents_to_list_and_stop()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("resume");
    let parent = world.session(CLAUDE, &folder, "parent").await;
    // A conversation with a prompt in it is one history can reopen.
    world
        .say_on_record(&parent, "remember this conversation")
        .await;
    parent
        .start(json!({ "task": "long job", "name": "keeper", "outlive": true, "backend": OTHER }))
        .await
        .done();
    parent
        .start(json!({ "task": "short job", "name": "sibling" }))
        .await
        .done();
    let keeper = world.child_of(&parent, "keeper").await;
    let sibling = world.child_of(&parent, "sibling").await;
    let listed = parent.list().await.done();
    assert_eq!(listed["children"][0]["outlive"], true, "{listed}");

    world.type_line(&parent, "/exit").await;
    // The sibling ended with the parent: whatever was to end has ended.
    world
        .ended(
            "the parent and its sibling to end",
            &[parent.id(), sibling.id()],
        )
        .await;
    assert_eq!(world.status(keeper.id()), "running");
    assert!(alive(keeper.run.pid));
    assert_eq!(
        world.record(keeper.id()).await.parent_id,
        Some(parent.id()),
        "it still names its parent"
    );

    // The parent's conversation reopened in Floti.
    let conversation = parent.record.conversation_id.clone().unwrap();
    let mut client = world.client().await;
    client
        .request::<HistoryRefresh>(&())
        .await
        .expect("the history is read");
    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: conversation.clone(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("the conversation resumes");
    drop(client);
    assert_eq!(
        resumed.session.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    let again = world.agent_after(resumed.session, &[&parent.run]).await;
    assert_eq!(again.children().await, ["keeper"]);
    let stopped = again.stop("keeper").await;
    assert_eq!(stopped.done()["stopped"], "keeper");
    world.ended("the child to stop", &[keeper.id()]).await;
    world.gone("the child process to end", &[&keeper]).await;
    assert!(again.children().await.is_empty());
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s9_after_a_host_restart_that_takes_its_sessions_back_the_children_are_still_the_parents_and_end_with_it()
 {
    let world = World::new();
    let first = world.host().await;
    let chain = chain(&world, &world.project("restart")).await;
    first.crash().await;
    assert!(alive(chain.parent.run.pid), "the sessions outlive the host");

    let second = world.host().await;
    // The parent's token is answered by the next host, which knows its
    // children for its own.
    assert_eq!(chain.parent.children().await, ["middle"]);
    assert_eq!(chain.child.children().await, ["leaf"]);
    world.close(&chain.parent).await;
    chain.below_end(&world).await;
    second.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_floti_db_whose_children_rows_have_a_class_upgrades_in_place_and_the_next_host_takes_them_back()
 {
    let world = World::new();
    let first = world.host().await;
    let chain = chain(&world, &world.project("upgrade")).await;
    first.crash().await;
    assert!(alive(chain.parent.run.pid), "the sessions outlive the host");

    // What an earlier release left: each child's row with its class, a
    // refusal by its heavy limit standing, and the migration that drops the
    // column not yet applied.
    let dropping = floti_host::store::MIGRATIONS
        .iter()
        .find(|migration| migration.sql.contains("DROP COLUMN `child_class`"))
        .expect("a migration drops child_class");
    {
        let db = world.db();
        db.execute_batch("ALTER TABLE sessions ADD child_class text")
            .unwrap();
        let classed = db
            .execute(
                "UPDATE sessions SET child_class = 'heavy' WHERE child_name IS NOT NULL",
                [],
            )
            .unwrap();
        assert_eq!(classed, 2, "the child and the grandchild");
        db.execute(
            "INSERT INTO notices (kind, parent_session_id, parent_name, text, limit_kind) \
             VALUES ('limit', ?1, 'parent', 'The heavy limit of 1 holds.', 'heavy')",
            [i64::try_from(chain.parent.id()).unwrap()],
        )
        .unwrap();
        db.execute(
            "DELETE FROM __floti_migrations WHERE tag = ?1",
            [dropping.tag],
        )
        .unwrap();
    }

    let second = world.host().await;
    {
        let db = world.db();
        let columns: Vec<String> = db
            .prepare("SELECT name FROM pragma_table_info('sessions')")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(!columns.iter().any(|column| column == "child_class"));
        let heavy: i64 = db
            .query_row(
                "SELECT count(*) FROM notices WHERE limit_kind = 'heavy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(heavy, 0, "the heavy limit's notice went with it");
    }
    // The children are still the parents' and run on, as before.
    assert_eq!(chain.parent.children().await, ["middle"]);
    assert_eq!(chain.child.children().await, ["leaf"]);
    world.close(&chain.parent).await;
    chain.below_end(&world).await;
    second.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s10_a_fifth_child_is_refused_naming_the_limit_of_four_per_parent_and_the_children_that_hold_it()
 {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("limits"), "parent")
        .await;
    for number in 1..=4 {
        parent
            .start(json!({ "task": "work", "name": format!("kid{number}") }))
            .await
            .done();
    }
    let refused = parent.start(json!({ "task": "one too many" })).await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("limit of 4 running agents per parent"),
        "{sentence}"
    );
    for number in 1..=4 {
        assert!(sentence.contains(&format!("kid{number}")), "{sentence}");
    }
    assert_eq!(world.children_made(), 4);
    // Stopping one makes room.
    parent.stop("kid1").await.done();
    parent
        .start(json!({ "task": "now there is room", "name": "kid5" }))
        .await
        .done();
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s11_the_host_holds_eight_agent_sessions_whoever_started_them_and_people_start_any_number()
{
    let world = World::new();
    let host = world.host().await;
    let a = world.session(CLAUDE, &world.project("a"), "a").await;
    let b = world.session(OTHER, &world.project("b"), "b").await;
    let c = world.session(CLAUDE, &world.project("c"), "c").await;
    for number in 1..=4 {
        a.start(json!({ "task": "work", "name": format!("a{number}") }))
            .await
            .done();
    }
    for number in 1..=3 {
        b.start(json!({ "task": "work", "name": format!("b{number}") }))
            .await
            .done();
    }
    // Seven agents and three sessions of people are running: only the agents
    // count, so the eighth starts.
    c.start(json!({ "task": "work", "name": "c1" }))
        .await
        .done();

    for (who, parent) in [("b", &b), ("c", &c)] {
        let refused = parent.start(json!({ "task": "one too many" })).await;
        let sentence = refused.refused();
        assert!(
            sentence.contains("limit of 8 agent sessions running on this host"),
            "{who}: {sentence}"
        );
        // It says what the caller holds, and none of what is another's.
        assert!(!sentence.contains("a1"), "{who}: {sentence}");
    }
    assert_eq!(world.children_made(), 8);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s12_a_child_without_can_start_and_any_grandchild_is_refused_naming_the_depth_limit_of_two()
{
    let world = World::new();
    let host = world.host().await;
    let top = world.session(CLAUDE, &world.project("deep"), "top").await;

    top.start(json!({ "task": "plain", "name": "plain" }))
        .await
        .done();
    let plain = world.child_of(&top, "plain").await;
    let refused = plain.start(json!({ "task": "deeper" })).await;
    let sentence = refused.refused();
    assert!(sentence.contains("depth limit of 2"), "{sentence}");
    assert!(sentence.contains("without can_start"), "{sentence}");

    top.start(json!({ "task": "lead", "name": "lead", "can_start": true, "backend": OTHER }))
        .await
        .done();
    let lead = world.child_of(&top, "lead").await;
    lead.start(json!({ "task": "leaf", "name": "leaf", "can_start": true }))
        .await
        .done();
    let leaf = world.child_of(&lead, "leaf").await;
    let refused = leaf.start(json!({ "task": "deeper still" })).await;
    let sentence = refused.refused();
    assert!(sentence.contains("depth limit of 2"), "{sentence}");
    assert!(sentence.contains("depth 2"), "{sentence}");
    let limits = leaf.list().await.done()["limits"].clone();
    assert!(limits["cannotStart"].is_string(), "{limits}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s13_the_sixteenth_start_in_a_parents_life_is_the_last_with_none_running() {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("lifetime"), "parent")
        .await;
    // Fifteen starts that ended, and one made now and stopped.
    for number in 1..=15 {
        world.db().execute(
            "INSERT INTO sessions (name, cwd, argv, claude_session_id, backend, parent_session_id, \
             child_name, agent, status) VALUES (?1, ?2, '[]', ?3, 'claude-code', ?4, ?1, 'agent', 'exited')",
            rusqlite::params![
                format!("old{number}"),
                text(&world.work),
                format!("old-conversation-{number}"),
                i64::try_from(parent.id()).unwrap(),
            ],
        )
        .expect("insert an exited child");
    }
    let listed = parent.list().await;
    assert!(
        listed.text().contains("1 of 16 starts"),
        "{}",
        listed.text()
    );
    parent
        .start(json!({ "task": "the sixteenth", "name": "last" }))
        .await
        .done();
    parent.stop("last").await.done();
    assert!(parent.children().await.is_empty(), "fewer than four run");

    let refused = parent.start(json!({ "task": "the seventeenth" })).await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("limit of 16 starts per parent"),
        "{sentence}"
    );
    assert!(sentence.contains("16 starts"), "{sentence}");
    assert!(
        parent.list().await.text().contains("0 of 16 starts"),
        "the listing says none is left"
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s14_a_limit_told_to_the_host_applies_to_the_next_start() {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("settings"), "parent")
        .await;
    parent
        .start(json!({ "task": "one", "name": "one" }))
        .await
        .done();
    parent
        .start(json!({ "task": "two", "name": "two" }))
        .await
        .done();

    let limit = |children: u32| HostSettingsPatch {
        agent_children_per_parent: Some(children),
        ..HostSettingsPatch::default()
    };
    // Lowered under what runs: the next start is refused and nothing ends.
    world.settings(limit(2)).await;
    let refused = parent.start(json!({ "task": "three" })).await;
    assert!(
        refused.refused().contains("limit of 2 running agents"),
        "{refused:?}"
    );
    assert_eq!(parent.children().await, ["one", "two"]);

    // Raised: the next start goes through.
    world.settings(limit(3)).await;
    parent
        .start(json!({ "task": "three", "name": "three" }))
        .await
        .done();
    let refused = parent.start(json!({ "task": "four" })).await;
    assert!(
        refused.refused().contains("limit of 3 running agents"),
        "{refused:?}"
    );

    // The other limits are told the same way.
    world
        .settings(HostSettingsPatch {
            agent_starts_per_parent: Some(3),
            ..limit(8)
        })
        .await;
    let refused = parent.start(json!({ "task": "four" })).await;
    assert!(
        refused.refused().contains("limit of 3 starts per parent"),
        "{refused:?}"
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Whose children
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s17_a_parent_lists_and_stops_only_its_own_children_and_any_other_name_is_not_found() {
    let world = World::new();
    let host = world.host().await;
    let a = world
        .session(CLAUDE, &world.project("alpha"), "alpha")
        .await;
    let b = world.session(OTHER, &world.project("bravo"), "bravo").await;
    a.start(json!({ "task": "work", "name": "a-first" }))
        .await
        .done();
    a.start(json!({ "task": "work", "name": "a-second" }))
        .await
        .done();
    b.start(json!({ "task": "work", "name": "b-first" }))
        .await
        .done();
    let a_first = world.child_of(&a, "a-first").await;
    let a_second = world.child_of(&a, "a-second").await;
    let b_first = world.child_of(&b, "b-first").await;

    assert_eq!(a.children().await, ["a-first", "a-second"]);
    assert_eq!(b.children().await, ["b-first"]);

    let everyone = [a.id(), b.id(), a_first.id(), a_second.id(), b_first.id()];
    let still_running = |who: &str| {
        for id in everyone {
            assert_eq!(world.status(id), "running", "{who} stopped {id}");
        }
    };
    let before = world.fingerprint();
    // A names B's child, its own name, and a person's... B's name.
    for target in ["b-first", "alpha", "bravo", "B-FIRST "] {
        let refused = a.stop(target).await;
        let sentence = refused.refused();
        if target.trim().eq_ignore_ascii_case("b-first") {
            assert!(
                sentence.contains("No agent of yours is named"),
                "{sentence}"
            );
            assert!(!sentence.contains("b-first, "), "{sentence}");
        }
        assert!(sentence.contains("a-first"), "it lists its own: {sentence}");
        still_running(&format!("a naming {target}"));
    }
    // A child names its parent and its sibling.
    for (child, target) in [
        (&a_first, "alpha"),
        (&a_first, "a-second"),
        (&a_second, "a-first"),
        (&a_first, "b-first"),
        (&b_first, "a-first"),
        (&b_first, "bravo"),
    ] {
        let refused = child.stop(target).await;
        assert!(
            refused.refused().contains("No agent of yours is named"),
            "{target}: {refused:?}"
        );
        still_running(&format!("{} naming {target}", child.name()));
    }
    assert_eq!(world.fingerprint(), before, "nothing changed");
    assert_eq!(a.children().await, ["a-first", "a-second"]);
    assert_eq!(b.children().await, ["b-first"]);

    // Its own it stops.
    a.stop("a-second").await.done();
    world.ended("a-second to end", &[a_second.id()]).await;
    assert_eq!(a.children().await, ["a-first"]);
    assert_eq!(world.status(b_first.id()), "running");
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// No client attached
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s22_with_no_client_attached_a_session_starts_lists_and_stops_children_and_a_later_keep_quit_ends_none()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("alone");
    for (backend, other) in [(CLAUDE, OTHER), (OTHER, CLAUDE)] {
        // The client that started the session is gone: nothing is attached.
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        parent
            .start(json!({ "task": "work", "name": "first", "backend": backend }))
            .await
            .done();
        parent
            .start(json!({ "task": "work", "name": "second", "backend": other }))
            .await
            .done();
        assert_eq!(parent.children().await, ["first", "second"]);
        let first = world.child_of(&parent, "first").await;
        let second = world.child_of(&parent, "second").await;
        parent.stop("first").await.done();
        world.ended("first to stop", &[first.id()]).await;
        assert_eq!(parent.children().await, ["second"]);

        // A client quits choosing to keep its sessions running: none ends.
        world.quit(false).await;
        assert_eq!(world.status(parent.id()), "running");
        assert_eq!(world.status(second.id()), "running");
        assert_eq!(parent.children().await, ["second"]);

        // And choosing to end them: the parent ends, and the child with it.
        world.quit(true).await;
        world
            .ended("the parent and child to end", &[parent.id(), second.id()])
            .await;
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// How a session ended
// ---------------------------------------------------------------------------

/// A client listening for sessions to end, which reads each end's record as
/// the host sent it.
struct Ends(TestClient);

impl Ends {
    async fn listen(world: &World) -> Self {
        let mut client = world.client().await;
        client.subscribe_quietly(1, SessionExit::NAME).await;
        Self(client)
    }

    /// The record sent when session `id` ended.
    async fn of(&mut self, what: &str, id: u64) -> SessionRecord {
        self.0
            .event_on::<SessionRecord>(1, what, |row| row.id == id)
            .await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_child_its_parent_or_the_user_stops_is_recorded_stopped_and_one_that_exits_by_itself_is_not()
 {
    let world = World::new();
    let host = world.host().await;
    let mut ends = Ends::listen(&world).await;
    let folder = world.project("how it ended");
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(CLAUDE, &folder, &format!("parent of {backend}"))
            .await;
        for name in ["stopper", "ended", "finisher", "running"] {
            parent
                .start(json!({ "task": "work", "name": name, "backend": backend }))
                .await
                .done();
        }
        let stopper = world.child_of(&parent, "stopper").await;
        let ended = world.child_of(&parent, "ended").await;
        let finisher = world.child_of(&parent, "finisher").await;
        let running = world.child_of(&parent, "running").await;

        parent.stop("stopper").await.done();
        // Stop on the child's own card is a close the user forces.
        world.close(&ended).await;
        world.type_line(&finisher, "/exit").await;

        let stopped = ends.of("the stopped child to end", stopper.id()).await;
        assert!(stopped.stopped, "{backend}: stopped by its parent");
        let closed = ends
            .of("the child the user stopped to end", ended.id())
            .await;
        assert!(closed.stopped, "{backend}: stopped by the user");
        let finished = ends.of("the finished child to end", finisher.id()).await;
        assert!(
            !finished.stopped,
            "{backend}: a child whose agent exited by itself"
        );
        assert_eq!(world.status(running.id()), "running");
        assert!(
            !world.record(running.id()).await.stopped,
            "{backend}: a child still running"
        );

        world.close(&parent).await;
        let last = ends.of("the last child to end", running.id()).await;
        assert!(last.stopped, "{backend}: ended with its parent");
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_the_user_ends_or_whose_parent_ends_is_recorded_stopped_and_one_that_exits_by_itself_is_not()
 {
    let world = World::new();
    let host = world.host().await;
    let mut ends = Ends::listen(&world).await;
    for backend in [CLAUDE, OTHER] {
        // End, on the session itself.
        let ended = world.session(backend, &world.project("end"), "ended").await;
        world.close(&ended).await;
        let record = ends.of("the ended session", ended.id()).await;
        assert!(record.stopped, "{backend}: End");

        // An agent that exits by itself.
        let done = world.session(backend, &world.project("done"), "done").await;
        world.type_line(&done, "/exit").await;
        let record = ends.of("the session that exited", done.id()).await;
        assert!(!record.stopped, "{backend}: /exit");

        // A parent that exits by itself is not stopped, and the child the host
        // ends with it is.
        let parent = world
            .session(backend, &world.project("parent exits"), "parent")
            .await;
        parent
            .start(json!({ "task": "work", "name": "below", "backend": backend }))
            .await
            .done();
        let below = world.child_of(&parent, "below").await;
        world.type_line(&parent, "/exit").await;
        let record = ends.of("the parent that exited", parent.id()).await;
        assert!(!record.stopped, "{backend}: a parent that exited by itself");
        let record = ends.of("its child", below.id()).await;
        assert!(record.stopped, "{backend}: the child that ended with it");

        // A parent the user ends takes its child with it, both stopped.
        let lead = world
            .session(backend, &world.project("parent ends"), "lead")
            .await;
        lead.start(json!({ "task": "work", "name": "below", "backend": backend }))
            .await
            .done();
        let under = world.child_of(&lead, "below").await;
        world.close(&lead).await;
        let record = ends.of("the parent that was ended", lead.id()).await;
        assert!(record.stopped, "{backend}: the parent");
        let record = ends.of("its child", under.id()).await;
        assert!(record.stopped, "{backend}: its child");
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quit_that_ends_a_clients_sessions_records_them_and_their_children_stopped() {
    let world = World::new();
    let host = world.host().await;
    let mut ends = Ends::listen(&world).await;
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &world.project("quit"), "quitting")
            .await;
        parent
            .start(json!({ "task": "work", "name": "below", "backend": backend }))
            .await
            .done();
        let below = world.child_of(&parent, "below").await;
        world.quit(true).await;
        let record = ends.of("the parent to end", parent.id()).await;
        assert!(record.stopped, "{backend}: the parent");
        let record = ends.of("its child to end", below.id()).await;
        assert!(record.stopped, "{backend}: its child");
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Kept children
// ---------------------------------------------------------------------------

impl World {
    /// The listing every client draws its tree from: each session's id and
    /// whether it is a kept child.
    async fn listed(&self) -> BTreeMap<u64, bool> {
        self.sessions()
            .await
            .into_iter()
            .map(|row| (row.id, row.kept))
            .collect()
    }

    /// Whether `parent` has news of `child` ending, seen or not.
    fn heard_end(&self, parent: &Agent, child: &Agent) -> bool {
        self.db()
            .query_row(
                "SELECT count(*) FROM agent_inbox \
                 WHERE parent_session_id = ?1 AND child_session_id = ?2 AND event = 'ended'",
                rusqlite::params![
                    i64::try_from(parent.id()).unwrap(),
                    i64::try_from(child.id()).unwrap()
                ],
                |row| row.get::<_, i64>(0),
            )
            .expect("read the parent's news")
            > 0
    }

    /// Removes `ids` from every client's tree, as a row's Remove does.
    async fn remove(&self, ids: Vec<u64>) -> u32 {
        let mut client = self.client().await;
        client
            .request::<SessionRemove>(&RemoveSessionsRequest { ids })
            .await
            .expect("the sessions are removed")
            .removed
    }
}

impl Agent {
    async fn stop_keeping(&self, child: &str) -> Called {
        self.call("agents_stop", json!({ "child": child, "keep": true }))
            .await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_child_stopped_with_keep_or_by_a_person_stays_listed_and_any_other_ended_child_leaves_while_its_parent_hears_of_each()
 {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("kept"), "parent")
        .await;
    for name in ["kept", "dropped", "by-person", "finisher"] {
        parent
            .start(json!({ "task": "work", "name": name }))
            .await
            .done();
    }
    let kept = world.child_of(&parent, "kept").await;
    let dropped = world.child_of(&parent, "dropped").await;
    let by_person = world.child_of(&parent, "by-person").await;
    let finisher = world.child_of(&parent, "finisher").await;

    let called = parent.stop_keeping("kept").await;
    assert_eq!(called.done()["kept"], true, "{called:?}");
    assert!(called.text().contains("kept is kept"), "{called:?}");
    let called = parent.stop("dropped").await;
    assert_eq!(called.done()["kept"], false, "{called:?}");
    assert!(
        called.text().contains("left the user's window"),
        "{called:?}"
    );
    world.close(&by_person).await;
    world.type_line(&finisher, "/exit").await;
    let ended = [kept.id(), dropped.id(), by_person.id(), finisher.id()];
    world.ended("the four children to end", &ended).await;
    parent
        .start(json!({ "task": "work", "name": "staying", "outlive": true }))
        .await
        .done();
    let staying = world.child_of(&parent, "staying").await;

    let listed = world.listed().await;
    assert_eq!(listed.get(&kept.id()), Some(&true), "{listed:?}");
    assert_eq!(listed.get(&by_person.id()), Some(&true), "{listed:?}");
    assert!(!listed.contains_key(&dropped.id()), "{listed:?}");
    assert!(!listed.contains_key(&finisher.id()), "{listed:?}");
    assert_eq!(listed.get(&staying.id()), Some(&false), "{listed:?}");
    for child in [&kept, &dropped, &by_person, &finisher] {
        assert!(
            world.heard_end(&parent, child),
            "the parent hears how {} ended",
            child.name()
        );
    }

    // The parent ends: its kept children leave with it, and the child started
    // to outlive it stays, still naming it.
    world.close(&parent).await;
    world.ended("the parent to end", &[parent.id()]).await;
    let listed = world.listed().await;
    assert!(!listed.contains_key(&kept.id()), "{listed:?}");
    assert!(!listed.contains_key(&by_person.id()), "{listed:?}");
    assert!(!listed.contains_key(&parent.id()), "{listed:?}");
    let outliving = world.record(staying.id()).await;
    assert_eq!(outliving.parent_id, Some(parent.id()));
    assert_eq!(outliving.parent_name.as_deref(), Some("parent"));
    world.close(&staying).await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_child_stays_listed_across_a_host_restart_until_it_is_resumed_or_removed_and_stays_resumable()
 {
    let world = World::new();
    let first = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("kept restart"), "parent")
        .await;
    let mut children = Vec::new();
    for name in ["again", "removed"] {
        parent
            .start(json!({ "task": "work", "name": name }))
            .await
            .done();
        let child = world.child_of(&parent, name).await;
        world.say_on_record(&child, "remember this").await;
        parent.stop_keeping(name).await.done();
        children.push(child);
    }
    let [again, removed] = <[Agent; 2]>::try_from(children).ok().unwrap();
    world
        .ended("the children to end", &[again.id(), removed.id()])
        .await;
    first.crash().await;

    let second = world.host().await;
    let listed = world.listed().await;
    assert_eq!(listed.get(&again.id()), Some(&true), "{listed:?}");
    assert_eq!(listed.get(&removed.id()), Some(&true), "{listed:?}");

    // Remove takes only a kept child; the parent named with it is left be.
    assert_eq!(world.remove(vec![removed.id(), parent.id()]).await, 1);
    assert_eq!(world.remove(vec![removed.id()]).await, 0, "removed once");
    let listed = world.listed().await;
    assert!(!listed.contains_key(&removed.id()), "{listed:?}");
    assert_eq!(listed.get(&parent.id()), Some(&false), "{listed:?}");
    assert_eq!(world.status(removed.id()), "exited", "its row stays");

    // Resuming a kept child makes it one running row.
    parent
        .start(json!({ "task": "more", "resume": "again" }))
        .await
        .done();
    let resumed = world.resumed(&parent, "again", &again).await;
    let listed = world.listed().await;
    assert!(!listed.contains_key(&again.id()), "{listed:?}");
    assert_eq!(listed.get(&resumed.id()), Some(&false), "{listed:?}");

    // A removed child is still the parent's to resume.
    parent
        .start(json!({ "task": "more", "resume": "removed" }))
        .await
        .done();
    let reopened = world.resumed(&parent, "removed", &removed).await;
    assert_eq!(world.status(reopened.id()), "running");

    world.close(&parent).await;
    world
        .ended(
            "the resumed children to end with their parent",
            &[resumed.id(), reopened.id()],
        )
        .await;
    second.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Agents, backends and rules
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s23_an_agent_listing_a_missing_backend_and_an_installed_one_runs_on_the_installed_one_and_refuses_others()
 {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("agents"), "parent")
        .await;

    // No backend: the first the agent lists that is installed.
    parent
        .start(json!({ "task": "review", "agent": "reviewer", "name": "reviewer" }))
        .await
        .done();
    let reviewer = world.child_of(&parent, "reviewer").await;
    assert_eq!(reviewer.record.backend, BackendId::new(OTHER));
    assert_eq!(reviewer.record.agent.as_deref(), Some("reviewer"));

    // An installed backend the agent does not list.
    let refused = parent
        .start(json!({ "task": "review", "agent": "reviewer", "backend": CLAUDE }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains("reviewer"), "{sentence}");
    assert!(sentence.contains(CLAUDE), "{sentence}");
    assert!(
        sentence.contains(&format!("allows: {OTHER}.")),
        "{sentence}"
    );
    // A backend the agent lists and the host lacks.
    let refused = parent
        .start(json!({ "task": "review", "agent": "reviewer", "backend": "missing-agent" }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains("missing-agent"), "{sentence}");
    assert!(
        sentence.contains(&format!("allows: {OTHER}.")),
        "{sentence}"
    );
    // A backend nobody has, with no agent.
    let refused = parent
        .start(json!({ "task": "review", "backend": "nonesuch" }))
        .await;
    let sentence = refused.refused();
    assert!(
        sentence.contains(CLAUDE) && sentence.contains(OTHER),
        "{sentence}"
    );
    // An agent nobody wrote.
    let refused = parent
        .start(json!({ "task": "review", "agent": "wizard" }))
        .await;
    assert!(
        refused.refused().contains("no agent named wizard"),
        "{refused:?}"
    );

    assert_eq!(world.children_made(), 1, "only the first started");
    // Without an agent, the default one runs on the first installed backend.
    parent
        .start(json!({ "task": "work", "name": "plain" }))
        .await
        .done();
    let plain = world.child_of(&parent, "plain").await;
    assert_eq!(plain.record.backend, BackendId::new(CLAUDE));
    host.stop(HostStopReason::Stop).await;
}

/// The agent `name` as `agents_available` answers it.
fn available_entry(available: &Value, name: &str) -> Value {
    available["agents"]
        .as_array()
        .expect("agents")
        .iter()
        .find(|agent| agent["name"] == name)
        .unwrap_or_else(|| panic!("{name} is listed: {available}"))
        .clone()
}

/// A host where Claude Code is not installed and Codex is: a child that names
/// no backend starts on Codex, Claude Code is never offered as a backend a
/// start may take, and a start naming it is refused naming it. Codex signed
/// out is never offered and a start naming it is refused; Codex signed in
/// again, and Claude Code installed, are each seen on the next call, with no
/// host restart.
#[tokio::test(flavor = "multi_thread")]
async fn s23_a_child_runs_only_on_a_backend_that_is_installed_and_signed_in_as_it_is_now() {
    let world = World::new();
    // Claude Code under a name no folder on PATH holds, looked for first in
    // a folder that is empty until it is installed there.
    let user_bin = world.dirs.folder("user bin");
    let claude_name = "floti-test-claude-installed-later";
    let claude = ClaudeCodeSettings {
        search_first: vec![user_bin.clone()],
        program: claude_name.into(),
        leading_args: Vec::new(),
        config_dir: world.claude.clone(),
        pass_config_dir: true,
        sign_in_var: Some("ANTHROPIC_API_KEY"),
    };
    let codex = FakeCodex::install(&world.dirs);
    let mut config = world.config_with(Vec::new());
    config.backends = vec![
        Arc::new(ClaudeCodeBackend::new(claude, Arc::new(NativeTree))),
        Arc::new(codex.backend()),
        Arc::new(world.other.backend()),
    ];
    let host = world.host_on(config).await;
    let parent = world
        .session(OTHER, &world.project("codex only"), "parent")
        .await;
    let available = async || parent.call("agents_available", json!({})).await.done();
    let backends = |available: &Value, agent: &str| -> Vec<String> {
        strings(&available_entry(available, agent)["backends"])
    };

    let listed = available().await;
    assert_eq!(backends(&listed, "default"), ["codex", OTHER]);
    let states = available_entry(&listed, "default")["states"].clone();
    assert_eq!(
        states[0],
        json!({
            "backend": CLAUDE,
            "state": "missing",
            "reason": "Claude Code is not installed on this host",
        })
    );
    assert_eq!(states[1]["state"], "ready");
    assert!(backends(&listed, "careful").is_empty(), "{listed}");

    // No backend named: the first the agent lists that is ready.
    let started = parent
        .start(json!({ "task": "work", "name": "coder" }))
        .await
        .done();
    assert_eq!(started["backend"], "codex", "{started}");
    let coder = world.child_id(parent.id(), "coder").expect("coder's row");
    // Named and missing: refused, never moved to another backend.
    assert_eq!(
        parent
            .start(json!({ "task": "work", "backend": CLAUDE }))
            .await
            .refused(),
        "Claude Code is not installed on this host, so no agent was started on claude-code."
    );
    let refused = parent
        .start(json!({ "task": "work", "agent": "careful" }))
        .await;
    assert!(
        refused.refused().starts_with(
            "No backend that can run it can run here now: Claude Code is not installed on this host"
        ),
        "{refused:?}"
    );

    // Signed out: never offered, and refused when named.
    codex.sign_out();
    let listed = available().await;
    assert_eq!(backends(&listed, "default"), [OTHER]);
    let codex_state = available_entry(&listed, "default")["states"][1].clone();
    assert_eq!(codex_state["state"], "signed-out", "{codex_state}");
    assert_eq!(
        parent
            .start(json!({ "task": "work", "backend": "codex" }))
            .await
            .refused(),
        "Codex is not signed in on this host (run codex login there to sign in), so no agent was started on codex."
    );

    // Signed in again and Claude Code installed: both seen with no restart.
    std::fs::remove_file(codex.home().join("fake-signed-out")).expect("sign Codex in");
    assert_eq!(backends(&available().await, "default"), ["codex", OTHER]);
    NativeLauncher.write_wrapper_script(
        &user_bin,
        claude_name,
        floti_host::testkit::node(),
        &[&fake_claude()],
    );
    let listed = available().await;
    assert_eq!(backends(&listed, "default"), [CLAUDE, "codex", OTHER]);
    assert_eq!(backends(&listed, "careful"), [CLAUDE]);

    assert_eq!(world.children_made(), 1, "only coder started");
    world.close(&parent).await;
    world.ended("coder to end with its parent", &[coder]).await;
    host.stop(HostStopReason::Stop).await;
}

/// A child start asks whether a backend is signed in only of the backend it
/// starts on: one named, or the first ready in the agent's order. Here the
/// fake agy counts each `agy login --status` it is asked.
#[tokio::test(flavor = "multi_thread")]
async fn s23_a_child_start_checks_the_sign_in_only_of_the_backend_it_starts() {
    let world = World::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let host = world.host_with(vec![Arc::new(agy.backend())]).await;
    let parent = world
        .session(CLAUDE, &world.project("sign-in"), "parent")
        .await;
    let asked = || {
        agy.asked()
            .iter()
            .filter(|asked| *asked == "login --status")
            .count()
    };
    let before = asked();

    // No backend named: Claude Code, first and ready, is the only one asked.
    let started = parent
        .start(json!({ "task": "work", "name": "first" }))
        .await
        .done();
    assert_eq!(started["backend"], CLAUDE, "{started}");
    // Named: only that one.
    let started = parent
        .start(json!({ "task": "work", "name": "second", "backend": OTHER }))
        .await
        .done();
    assert_eq!(started["backend"], OTHER, "{started}");
    assert_eq!(asked(), before, "agy was asked on a start that was not its");

    // Named and signed out: agy is asked, once, and the start refused.
    agy.sign_out();
    assert_eq!(
        parent
            .start(json!({ "task": "work", "backend": "antigravity" }))
            .await
            .refused(),
        "Antigravity is not signed in on this host (run agy login there to sign in), so no agent was started on antigravity."
    );
    assert_eq!(asked(), before + 1);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s24_a_rule_the_chosen_backend_cannot_enforce_refuses_the_start_naming_the_rule_and_backend()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("rules");
    let mut automatic = request(&folder, "automatic parent", CLAUDE);
    automatic.permission_mode = Some(PermissionMode::Auto);
    let auto_parent = world.session_as(automatic).await;
    let parent = world.session(CLAUDE, &folder, "parent").await;
    let runs = world.run_count();

    let refused = parent
        .start(json!({ "task": "tidy", "agent": "locked" }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains(OTHER), "{sentence}");
    assert!(
        sentence.contains("disallowed_tools rule frobnicate(x)"),
        "{sentence}"
    );
    assert!(sentence.contains("no agent was started"), "{sentence}");

    // The mode the agent asks for, under a parent that holds it to nothing,
    // is the rule: in auto or in no mode alike.
    for asking in [&auto_parent, &parent] {
        let refused = asking
            .start(json!({ "task": "decide", "agent": "automatic" }))
            .await;
        let sentence = refused.refused();
        assert!(sentence.contains(OTHER), "{sentence}");
        assert!(sentence.contains("permission mode auto"), "{sentence}");
    }
    assert_eq!(world.run_count(), runs, "no process started for a refusal");
    // Under a parent in plan the same agent is held to a mode it has.
    let mut planning = request(&folder, "planning parent", CLAUDE);
    planning.permission_mode = Some(PermissionMode::Plan);
    let planner = world.session_as(planning).await;
    let runs = world.run_count();
    planner
        .start(json!({ "task": "decide", "agent": "automatic", "name": "capped" }))
        .await
        .done();
    // Its run is logged once it has booted: the one process that started.
    let capped = world.child_of(&planner, "capped").await;
    assert_eq!(capped.record.backend, BackendId::new(OTHER));
    assert_eq!(world.mode_of(capped.id()).as_deref(), Some("plan"));

    assert_eq!(world.children_made(), 1, "only the capped one started");
    assert_eq!(world.run_count(), runs + 1, "the one child's process");
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Allowed up front
// ---------------------------------------------------------------------------

/// The rules a session is given for the agents family, in Floti's grammar on
/// every backend: the nine tools every session has and the seven commands, and, for a
/// child, `agents_report` beside them.
fn family_rules(child: bool) -> Vec<String> {
    let mut rules: Vec<String> = [
        "tool(floti-agents/agents_start)",
        "tool(floti-agents/agents_send)",
        "tool(floti-agents/agents_list)",
        "tool(floti-agents/agents_stop)",
        "tool(floti-agents/agents_available)",
        "tool(floti-agents/agents_wait)",
        "tool(floti-agents/agents_read)",
        "tool(floti-agents/agents_run)",
        "tool(floti-agents/agents_rename)",
        "command(floti agent start *)",
        "command(floti agent send *)",
        "command(floti agent wait *)",
        "command(floti agent read *)",
        "command(floti agent stop *)",
        "command(floti agent run *)",
        "command(floti agent rename *)",
    ]
    .map(str::to_owned)
    .to_vec();
    if child {
        rules.push("tool(floti-agents/agents_report)".to_owned());
    }
    rules
}

fn assert_family_allowed(who: &str, backend: &str, agent: &Agent) {
    let mut about_the_family: Vec<String> = agent
        .run
        .allowed()
        .into_iter()
        .filter(|rule| rule.contains("floti-agents") || rule.contains("floti agent"))
        .collect();
    about_the_family.sort();
    // No launch allows a wildcard over the subcommands or the tools.
    for rule in &about_the_family {
        assert!(
            !rule.contains("floti agent:*") && !rule.contains("floti:*") && !rule.ends_with("*"),
            "{who} ({backend}) is allowed {rule}: {:?}",
            agent.run.argv
        );
    }
    let mut wanted = family_rules(agent.record.parent_id.is_some());
    wanted.sort();
    assert_eq!(
        about_the_family, wanted,
        "{who} ({backend}): {:?}",
        agent.run.argv
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s26_the_eight_tools_and_the_six_commands_are_allowed_up_front_never_a_wildcard_and_a_deny_stands()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("allowed");
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        assert_family_allowed("a session", backend, &parent);
        // A child is launched the same way, on either backend.
        for child_backend in [CLAUDE, OTHER] {
            let name = format!("{backend}-{child_backend}");
            parent
                .start(json!({ "task": "work", "name": name, "backend": child_backend }))
                .await
                .done();
            let child = world.child_of(&parent, &name).await;
            assert_family_allowed("a child", child_backend, &child);
        }
    }

    // A rule the user denies stays denied beside what is allowed.
    let parent = world.session(CLAUDE, &folder, "careful parent").await;
    parent
        .start(json!({ "task": "work", "name": "careful", "agent": "careful" }))
        .await
        .done();
    let careful = world.child_of(&parent, "careful").await;
    assert_family_allowed("a careful child", CLAUDE, &careful);
    assert_eq!(careful.run.disallowed(), ["command(floti agent stop *)"]);
    // Claude Code is also given it as its own deny rule, for a hook that
    // cannot run.
    assert_eq!(backstop(&careful.run.argv), ["Bash(floti agent stop:*)"]);
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// floti agent, from a session's own shell
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s27_floti_agent_start_and_stop_from_a_sessions_own_shell_act_as_that_session() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("shell");
    for (backend, other) in [(CLAUDE, OTHER), (OTHER, CLAUDE)] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        let task = format!("write the notes on {backend}");
        let started = world
            .shell(&parent, &format!("floti agent start --task \"{task}\""))
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        // The name alone, for a script to keep.
        let name = started.stdout.trim().to_owned();
        assert_eq!(name, "default", "{started:?}");
        let child = world.child_of(&parent, &name).await;
        assert_eq!(
            child.record.parent_id,
            Some(parent.id()),
            "it acted as the session"
        );
        assert_eq!(child.run.opening_prompt.as_deref(), Some(task.as_str()));

        // With --json, the tool's own answer.
        let json_started = world
            .shell(
                &parent,
                &format!(
                    "floti agent start --task \"again\" --json --name second --backend {other}"
                ),
            )
            .await;
        assert_eq!(json_started.code, Some(0), "{json_started:?}");
        let answer: Value =
            serde_json::from_str(json_started.stdout.trim()).expect("the tool's JSON");
        assert_eq!(answer["name"], "second", "{answer}");
        assert_eq!(answer["backend"], other, "{answer}");

        let stopped = world
            .shell(&parent, &format!("floti agent stop {name}"))
            .await;
        assert_eq!(stopped.code, Some(0), "{stopped:?}");
        assert!(stopped.stdout.contains("Stopped default"), "{stopped:?}");
        world.ended("the child to stop", &[child.id()]).await;
        let stopped = world.shell(&parent, "floti agent stop second --json").await;
        assert_eq!(stopped.code, Some(0), "{stopped:?}");
        let answer: Value = serde_json::from_str(stopped.stdout.trim()).expect("JSON");
        assert_eq!(answer["stopped"], "second", "{answer}");
        assert!(parent.children().await.is_empty());
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s28_a_refusal_is_printed_by_floti_agent_start_and_stop_which_exit_non_zero() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("refusals");
    let outside = world.outside("beyond");
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;

        let untracked = world
            .shell(
                &parent,
                &format!(
                    "floti agent start --task go --folder \"{}\"",
                    text(&outside)
                ),
            )
            .await;
        assert_ne!(untracked.code, Some(0), "{untracked:?}");
        assert!(
            untracked.stderr.contains("not a folder Floti tracks"),
            "{untracked:?}"
        );
        assert!(untracked.stdout.trim().is_empty(), "{untracked:?}");

        let not_mine = world.shell(&parent, "floti agent stop nobody").await;
        assert_ne!(not_mine.code, Some(0), "{not_mine:?}");
        assert!(
            not_mine
                .stderr
                .contains("No agent of yours is named nobody"),
            "{not_mine:?}"
        );
        assert!(not_mine.stdout.trim().is_empty(), "{not_mine:?}");

        // A limit.
        world
            .settings(HostSettingsPatch {
                agent_children_per_parent: Some(1),
                ..HostSettingsPatch::default()
            })
            .await;
        let first = world
            .shell(&parent, "floti agent start --task one --name one")
            .await;
        assert_eq!(first.code, Some(0), "{first:?}");
        let second = world.shell(&parent, "floti agent start --task two").await;
        assert_ne!(second.code, Some(0), "{second:?}");
        assert!(
            second
                .stderr
                .contains("limit of 1 running agents per parent"),
            "{second:?}"
        );
        assert!(second.stdout.trim().is_empty(), "{second:?}");
        assert_eq!(parent.children().await, ["one"]);
        world
            .settings(HostSettingsPatch {
                agent_children_per_parent: Some(4),
                ..HostSettingsPatch::default()
            })
            .await;
        parent.stop("one").await.done();
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Only the caller's own children
// ---------------------------------------------------------------------------

/// The ways a test can name `session`: the name, the child name, the row id,
/// the conversation, the process and the folder.
fn names_of(session: &Agent, child_name: Option<&str>) -> Vec<String> {
    let mut names = vec![
        session.record.name.clone(),
        session.id().to_string(),
        session.record.conversation_id.clone().unwrap_or_default(),
        session.run.pid.to_string(),
        session.record.cwd.clone(),
    ];
    names.extend(child_name.map(str::to_owned));
    names
}

#[tokio::test(flavor = "multi_thread")]
async fn s29_no_tool_or_subcommand_reaches_a_session_that_is_not_the_callers_child_and_an_ended_token_is_unauthorised()
 {
    let world = World::new();
    let host = world.host().await;
    let a = world
        .session(CLAUDE, &world.project("alpha"), "alpha")
        .await;
    let b = world.session(OTHER, &world.project("bravo"), "bravo").await;
    let x = world.session(CLAUDE, &world.project("xray"), "xray").await;
    a.start(json!({ "task": "work", "name": "a-kid" }))
        .await
        .done();
    b.start(json!({ "task": "work", "name": "b-kid", "backend": CLAUDE }))
        .await
        .done();
    let a_kid = world.child_of(&a, "a-kid").await;
    let b_kid = world.child_of(&b, "b-kid").await;

    // Everyone, with the child name where one has it and who it belongs to.
    let everyone: [(&Agent, Option<&str>, Option<u64>); 5] = [
        (&a, None, None),
        (&b, None, None),
        (&x, None, None),
        (&a_kid, Some("a-kid"), Some(a.id())),
        (&b_kid, Some("b-kid"), Some(b.id())),
    ];
    let mut calls = 0;
    for (caller, _, _) in everyone {
        for (other, child_name, owner) in everyone {
            // A session may name itself and its own children.
            if other.id() == caller.id() || owner == Some(caller.id()) {
                continue;
            }
            for target in names_of(other, child_name) {
                let before = world.fingerprint();
                let call = format!("{} naming {} as {target:?}", caller.name(), other.name());

                let stop = caller.stop(&target).await;
                assert!(
                    stop.refused().contains("No agent of yours is named"),
                    "agents_stop {call}: {stop:?}"
                );
                // The list ignores what it is not asked for, and holds no
                // session that is not the caller's child.
                let list = caller
                    .call(
                        "agents_list",
                        json!({ "child": target, "session": target, "id": target }),
                    )
                    .await;
                assert!(!list.failed, "agents_list {call}: {list:?}");
                if let Some(child_name) = child_name {
                    assert!(
                        !list.blocks.iter().any(|block| block.contains(child_name)),
                        "agents_list {call} showed {child_name}: {list:?}"
                    );
                }
                // A start naming it where a start can name anything is refused.
                for field in ["agent", "profile", "backend"] {
                    let start = caller
                        .start(json!({ "task": "reach", field: target }))
                        .await;
                    start.refused();
                }
                // The same through the subcommands.
                let (url, token) = caller.route();
                let stop = subcommand(
                    Subcommand::Stop(cli_stop(&target)),
                    url.clone(),
                    token.clone(),
                )
                .await;
                assert_eq!(stop.code, 1, "floti agent stop {call}: {stop:?}");
                assert!(
                    stop.err
                        .as_deref()
                        .is_some_and(|err| err.contains("No agent of yours is named")),
                    "floti agent stop {call}: {stop:?}"
                );
                let mut start = cli_start("reach");
                start.agent = Some(target.clone());
                let start = subcommand(Subcommand::Start(start), url, token).await;
                assert_eq!(start.code, 1, "floti agent start {call}: {start:?}");

                assert_eq!(
                    world.fingerprint(),
                    before,
                    "{call} reached a session: a call that is refused changed the host"
                );
                calls += 1;
            }
        }
    }
    assert!(calls > 50, "the reach test made {calls} rounds of calls");
    for id in [a.id(), b.id(), x.id(), a_kid.id(), b_kid.id()] {
        assert_eq!(world.status(id), "running", "a call reached session {id}");
    }
    assert_eq!(a.children().await, ["a-kid"]);
    assert_eq!(b.children().await, ["b-kid"]);
    assert!(x.children().await.is_empty());

    // An ended session's token is refused as unauthorised, by every tool and
    // every subcommand.
    world.close(&x).await;
    world.ended("x to end", &[x.id()]).await;
    let (url, token) = x.route();
    for (tool, arguments) in [
        ("agents_start", json!({ "task": "late" })),
        ("agents_list", json!({})),
        ("agents_stop", json!({ "child": "a-kid" })),
    ] {
        let reply = rpc(
            &url,
            Some(&token),
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        )
        .await;
        assert_eq!(reply.status, 401, "{tool}: {reply:?}");
    }
    assert_eq!(x.status_of("tools/list").await, 401);
    for command in [
        Subcommand::Start(cli_start("late")),
        Subcommand::Stop(cli_stop("a-kid")),
    ] {
        let outcome = subcommand(command, url.clone(), token.clone()).await;
        assert_eq!(outcome.code, 1, "{outcome:?}");
        let err = outcome.err.expect("a sentence");
        assert!(
            err.contains("does not accept this session's token"),
            "{err}"
        );
        assert!(!err.contains(&token), "the token is never printed");
    }
    assert_eq!(
        world.status(a_kid.id()),
        "running",
        "the ended token reached a child"
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Both backends, whichever is the parent
// ---------------------------------------------------------------------------

/// A parent on `first` starts, lists and stops children on both backends; a
/// child on `second` with `can_start` starts its own on `first`. Each is
/// launched, listed and stopped through its own backend's adapter.
async fn across_both_backends(first: &str, second: &str) {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("both");
    let parent = world.session(first, &folder, "parent").await;
    parent
        .start(json!({ "task": "same", "name": "same", "backend": first }))
        .await
        .done();
    parent
        .start(json!({ "task": "other", "name": "other", "backend": second, "can_start": true }))
        .await
        .done();
    let same = world.child_of(&parent, "same").await;
    let other = world.child_of(&parent, "other").await;
    other
        .start(json!({ "task": "below", "name": "below", "backend": first }))
        .await
        .done();
    let below = world.child_of(&other, "below").await;

    // Each was launched through its own adapter.
    for (agent, backend) in [(&same, first), (&other, second), (&below, first)] {
        assert_eq!(agent.record.backend, BackendId::new(backend));
        let argv = &agent.run.argv;
        if backend == CLAUDE {
            assert!(argv.iter().any(|arg| arg == "--session-id"), "{argv:?}");
            assert!(argv.iter().any(|arg| arg == "--mcp-config"), "{argv:?}");
        } else {
            assert!(argv.iter().any(|arg| arg == "--conversation"), "{argv:?}");
            assert!(argv.iter().any(|arg| arg == "--tools-config"), "{argv:?}");
        }
    }

    // Each is listed with its own backend.
    let listed = parent.list().await.done();
    let backends: BTreeMap<String, String> = listed["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| {
            (
                child["name"].as_str().unwrap().to_owned(),
                child["backend"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        backends,
        BTreeMap::from([
            ("same".to_owned(), first.to_owned()),
            ("other".to_owned(), second.to_owned()),
        ])
    );
    assert_eq!(other.children().await, ["below"]);

    // Each is stopped, the one with a child of its own taking it along.
    parent.stop("same").await.done();
    world
        .ended("the same-backend child to stop", &[same.id()])
        .await;
    world.gone("its process to end", &[&same]).await;
    let stopped = parent.stop("other").await;
    assert_eq!(stopped.done()["also"], json!(["below"]));
    world
        .ended(
            "the other-backend child and its child to stop",
            &[other.id(), below.id()],
        )
        .await;
    world
        .gone("their processes to end", &[&other, &below])
        .await;
    assert!(parent.children().await.is_empty());
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s25_a_claude_code_parent_starts_lists_and_stops_children_on_both_backends() {
    across_both_backends(CLAUDE, OTHER).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s25_an_other_agent_parent_starts_lists_and_stops_children_on_both_backends() {
    across_both_backends(OTHER, CLAUDE).await;
}

// ---------------------------------------------------------------------------
// Resuming an ended child
// ---------------------------------------------------------------------------

/// The flag each fake reopens a conversation with.
fn reopen_flag(backend: &str) -> &'static str {
    if backend == CLAUDE {
        "--resume"
    } else {
        "--continue"
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parent_resumes_its_ended_child_under_its_name_with_the_task_as_its_next_turn_on_either_backend()
 {
    let world = World::new();
    let host = world.host().await;
    let project = world.project("resume");
    let parent = world.session(CLAUDE, &project, "parent").await;
    for backend in [CLAUDE, OTHER] {
        let name = format!("worker-{backend}");
        let ended = world
            .ended_child(
                &parent,
                json!({
                    "task": "first task", "name": name, "agent": "briefed", "backend": backend,
                    "outlive": true, "can_start": true,
                }),
            )
            .await;
        assert!(parent.children().await.is_empty());

        let started = parent
            .start(json!({ "task": "second task", "resume": name }))
            .await
            .done();
        assert_eq!(started["name"], name.as_str());
        assert_eq!(started["backend"], backend);
        assert!(
            same_folder(Path::new(started["folder"].as_str().unwrap()), &project),
            "{started}"
        );

        let resumed = world.resumed(&parent, &name, &ended).await;
        // The backend's own reopen of the conversation it had, with the task
        // as the next turn.
        assert!(resumed.run.resumed, "{:?}", resumed.run.argv);
        assert_eq!(resumed.record.conversation_id, ended.record.conversation_id);
        assert!(ended.record.thread.is_some());
        assert_eq!(resumed.record.thread, ended.record.thread);
        assert_eq!(
            value_of(&resumed.run.argv, reopen_flag(backend)),
            ended.record.conversation_id.as_deref(),
            "{:?}",
            resumed.run.argv
        );
        assert_eq!(resumed.run.opening_prompt.as_deref(), Some("second task"));
        assert_eq!(
            ended.run.opening_prompt.as_deref(),
            Some("first task"),
            "the earlier run began with its own task"
        );
        // Its agent's instructions are composed again for the new run.
        assert!(
            resumed
                .run
                .instructions
                .as_deref()
                .is_some_and(|text| text.contains("Answer in one line.")),
            "{:?}",
            resumed.run.instructions
        );
        // And it is told again which session started it and as what agent.
        assert!(
            resumed
                .run
                .instructions
                .as_deref()
                .is_some_and(|text| text.contains(&format!(
                    "You were started by another session, {}, as briefed.",
                    parent.name()
                ))),
            "{:?}",
            resumed.run.instructions
        );
        // The same child: its name, its parent, its agent, outlive and
        // can_start, and the mode it had.
        assert_eq!(resumed.record.parent_id, Some(parent.id()));
        let row = |id: u64, column: &str| world.row_text(id, column);
        assert_eq!(
            row(resumed.id(), "child_name").as_deref(),
            Some(name.as_str())
        );
        for column in [
            "agent",
            "outlive",
            "can_start",
            "backend",
            "permission_mode",
        ] {
            assert_eq!(
                row(resumed.id(), column),
                row(ended.id(), column),
                "{column}"
            );
        }
        assert_eq!(row(resumed.id(), "outlive").as_deref(), Some("1"));
        assert_eq!(row(resumed.id(), "can_start").as_deref(), Some("1"));

        // Every tool reaches it by that name.
        assert_eq!(parent.children().await, std::slice::from_ref(&name));
        parent.stop(&name).await.done();
        world
            .ended("the resumed child to stop", &[resumed.id()])
            .await;
        world.gone("its process to end", &[&resumed]).await;
        assert!(parent.children().await.is_empty());
    }
    // A name resumed is still a name taken.
    let next = parent
        .start(json!({ "task": "another", "name": format!("worker-{CLAUDE}") }))
        .await
        .done();
    assert_eq!(next["name"], format!("worker-{CLAUDE}-2"));
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_childs_row_written_while_the_column_was_role_keeps_its_agent_and_resumes_as_it() {
    let world = World::new();
    let first = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("renamed column"), "parent")
        .await;
    let ended = world
        .ended_child(
            &parent,
            json!({ "task": "first task", "name": "briefed-kid", "agent": "briefed" }),
        )
        .await;
    first.crash().await;
    assert!(alive(parent.run.pid), "the parent outlives the host");

    // What an earlier release left: the column called role, holding the
    // agent each child was started as, and the migration that renames it
    // not yet applied.
    let renaming = floti_host::store::MIGRATIONS
        .iter()
        .find(|migration| migration.sql.contains("RENAME COLUMN `role` TO `agent`"))
        .expect("a migration renames role to agent");
    {
        let db = world.db();
        db.execute_batch("ALTER TABLE sessions RENAME COLUMN agent TO role")
            .unwrap();
        db.execute(
            "DELETE FROM __floti_migrations WHERE tag = ?1",
            [renaming.tag],
        )
        .unwrap();
        let role: String = db
            .query_row(
                "SELECT role FROM sessions WHERE id = ?1",
                [i64::try_from(ended.id()).unwrap()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(role, "briefed");
    }

    let second = world.host().await;
    assert_eq!(
        world.row_text(ended.id(), "agent").as_deref(),
        Some("briefed")
    );
    let columns: Vec<String> = world
        .db()
        .prepare("SELECT name FROM pragma_table_info('sessions')")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(
        !columns.iter().any(|column| column == "role"),
        "{columns:?}"
    );

    // The child is still the parent's to resume, as the agent it was.
    let started = parent
        .start(json!({ "task": "second task", "resume": "briefed-kid" }))
        .await
        .done();
    assert_eq!(started["name"], "briefed-kid");
    let resumed = world.resumed(&parent, "briefed-kid", &ended).await;
    assert_eq!(resumed.record.agent.as_deref(), Some("briefed"));
    assert_eq!(resumed.run.opening_prompt.as_deref(), Some("second task"));
    let instructions = resumed.run.instructions.as_deref().unwrap_or_default();
    assert!(
        instructions.contains("Answer in one line.") && instructions.contains("as briefed."),
        "{instructions}"
    );
    parent.stop("briefed-kid").await.done();
    world
        .ended("the resumed child to stop", &[resumed.id()])
        .await;
    world.gone("its process to end", &[&resumed]).await;
    second.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resumed_child_returns_to_the_worktree_it_had_and_makes_no_new_one() {
    let world = World::new();
    let host = world.host().await;
    let repo = GitRepo::init(world.project("resume repo"));
    repo.write("README.md", "hello\n");
    repo.commit_all("first");
    let root = resolved(repo.path());
    let parent = world.session(CLAUDE, &root, "parent").await;
    for backend in [CLAUDE, OTHER] {
        let name = format!("tree-{backend}");
        let ended = world
            .ended_child(
                &parent,
                json!({ "task": "first", "name": name, "worktree": name, "backend": backend }),
            )
            .await;
        let tree = root.join(".floti").join("worktrees").join(&name);
        assert!(tree.is_dir(), "{}", tree.display());
        std::fs::write(tree.join("kept.txt"), "work\n").expect("leave some work");

        let started = parent
            .start(json!({ "task": "carry on", "resume": name }))
            .await
            .done();
        assert!(
            same_folder(Path::new(started["folder"].as_str().unwrap()), &tree),
            "{started}"
        );
        assert_eq!(started["branch"], format!("agent/{name}"), "{started}");
        assert_eq!(started["worktree"], name.as_str(), "{started}");
        let resumed = world.resumed(&parent, &name, &ended).await;
        assert!(resumed.run.resumed);
        assert!(same_folder(Path::new(&resumed.record.cwd), &tree));
        assert!(tree.join("kept.txt").is_file(), "its work is still there");
        parent.stop(&name).await.done();
        world
            .ended("the resumed child to stop", &[resumed.id()])
            .await;
        world.gone("its process to end", &[&resumed]).await;
    }
    // One worktree for each child, however many runs it had.
    let made = std::fs::read_dir(root.join(".floti").join("worktrees"))
        .unwrap()
        .count();
    assert_eq!(made, 2);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_of_a_child_that_still_runs_is_refused_and_nothing_starts() {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("running"), "parent")
        .await;
    parent
        .start(json!({ "task": "work", "name": "busy" }))
        .await
        .done();
    let (rows, runs) = (world.children_made(), world.run_count());
    let refused = parent
        .start(json!({ "task": "again", "resume": "busy" }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains("busy is still running"), "{sentence}");
    assert_eq!(world.children_made(), rows);
    assert_eq!(world.run_count(), runs);
    assert_eq!(parent.children().await, ["busy"]);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_of_a_child_whose_conversation_a_person_reopened_is_refused_naming_that_session() {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("reopened"), "parent")
        .await;
    let ended = world
        .ended_child(&parent, json!({ "task": "work", "name": "taken" }))
        .await;
    let conversation = ended.record.conversation_id.clone().unwrap();

    // A person reopens the child's conversation from History: a session of
    // its own, with no parent link.
    let mut client = world.client().await;
    client
        .request::<HistoryRefresh>(&())
        .await
        .expect("the history is read");
    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: conversation.clone(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("the conversation resumes");
    drop(client);
    assert!(!resumed.already_running);
    let person = world.agent_after(resumed.session, &[&ended.run]).await;
    assert_eq!(person.record.parent_id, None);

    let (rows, runs) = (world.children_made(), world.run_count());
    let refused = parent
        .start(json!({ "task": "again", "resume": "taken" }))
        .await;
    let sentence = refused.refused();
    assert!(
        sentence.contains(&format!(
            "taken is already running as \"{}\" (session {})",
            person.record.name,
            person.id()
        )),
        "{sentence}"
    );
    assert_eq!(world.children_made(), rows);
    assert_eq!(world.run_count(), runs);
    assert_eq!(world.runs_of(&conversation).len(), 2, "no second reopen");
    assert!(alive(person.run.pid));
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_that_asks_for_more_than_the_task_is_refused_naming_what_else_it_gave() {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("keeps its own"), "parent")
        .await;
    world
        .ended_child(&parent, json!({ "task": "first", "name": "kept" }))
        .await;
    let (rows, runs) = (world.children_made(), world.run_count());
    for (key, value) in [
        ("agent", "briefed"),
        ("backend", OTHER),
        ("folder", "."),
        ("profile", "workspace"),
        ("worktree", "mine"),
        ("name", "renamed"),
    ] {
        let refused = parent
            .start(json!({ "task": "again", "resume": "kept", key: value }))
            .await;
        let sentence = refused.refused();
        assert!(sentence.contains("keeps its own"), "{key}: {sentence}");
        assert!(sentence.contains(key), "{key}: {sentence}");
    }
    assert_eq!(world.children_made(), rows);
    assert_eq!(world.run_count(), runs);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_names_only_the_callers_own_children_and_any_other_name_is_not_found() {
    let world = World::new();
    let host = world.host().await;
    let mine = world.session(CLAUDE, &world.project("mine"), "mine").await;
    let theirs = world
        .session(OTHER, &world.project("theirs"), "theirs")
        .await;
    world
        .ended_child(&theirs, json!({ "task": "first", "name": "theirs-child" }))
        .await;
    world
        .ended_child(&mine, json!({ "task": "first", "name": "mine-child" }))
        .await;
    let (rows, runs) = (world.children_made(), world.run_count());

    for name in ["theirs-child", "nobody", "theirs", "mine"] {
        let refused = mine.start(json!({ "task": "again", "resume": name })).await;
        let sentence = refused.refused();
        assert!(
            sentence.contains(&format!("No agent of yours is named {name}")),
            "{name}: {sentence}"
        );
    }
    // Another session's child answers as every other tool answers it.
    let stop = mine.stop("theirs-child").await;
    let resume = mine
        .start(json!({ "task": "again", "resume": "theirs-child" }))
        .await;
    assert_eq!(
        stop.refused().split(". ").next(),
        resume.refused().split(". ").next()
    );
    assert_eq!(world.children_made(), rows);
    assert_eq!(world.run_count(), runs);
    host.stop(HostStopReason::Stop).await;
}

/// An ended child's row, as a host left it, for the cases a run cannot make.
fn insert_ended_child(
    world: &World,
    parent: &Agent,
    name: &str,
    backend: &str,
    folder: &Path,
    conversation: Option<&str>,
) {
    world
        .db()
        .execute(
            "INSERT INTO sessions (name, cwd, argv, claude_session_id, backend, parent_session_id, \
             child_name, agent, status) VALUES (?1, ?2, '[]', ?3, ?4, ?5, ?1, 'agent', 'exited')",
            rusqlite::params![
                name,
                text(folder),
                conversation,
                backend,
                i64::try_from(parent.id()).unwrap(),
            ],
        )
        .expect("insert an exited child");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_is_refused_saying_which_when_the_folder_is_gone_is_not_tracked_or_the_conversation_is_unknown()
 {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("home"), "parent")
        .await;

    // Its folder is gone.
    let scratch = world.project("scratch");
    world
        .ended_child(
            &parent,
            json!({ "task": "first", "name": "lost", "folder": text(&scratch) }),
        )
        .await;
    std::fs::remove_dir_all(&scratch).expect("remove the folder");
    let (rows, runs) = (world.children_made(), world.run_count());
    let refused = parent
        .start(json!({ "task": "again", "resume": "lost" }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains("no longer on disk"), "{sentence}");
    assert!(sentence.contains(&text(&scratch)), "{sentence}");

    // It has no conversation to reopen.
    insert_ended_child(&world, &parent, "blank", CLAUDE, &world.work, None);
    let (rows, runs) = (rows + 1, runs);
    let refused = parent
        .start(json!({ "task": "again", "resume": "blank" }))
        .await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("which conversation blank had"),
        "{sentence}"
    );
    assert_eq!(world.children_made(), rows);
    assert_eq!(world.run_count(), runs);

    // Its folder is there, but Floti no longer tracks it.
    let elsewhere = world.project("elsewhere");
    world
        .ended_child(
            &parent,
            json!({ "task": "first", "name": "moved", "folder": text(&elsewhere) }),
        )
        .await;
    let (rows, runs) = (world.children_made(), world.run_count());
    world
        .db()
        .execute("DELETE FROM profiles", [])
        .expect("untrack the workspace");
    world
        .db()
        .execute("DELETE FROM projects", [])
        .expect("forget the projects");
    let refused = parent
        .start(json!({ "task": "again", "resume": "moved" }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains("not a folder Floti tracks"), "{sentence}");
    assert_eq!(world.children_made(), rows);
    assert_eq!(world.run_count(), runs);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_is_refused_when_the_childs_backend_cannot_reopen_a_conversation() {
    let world = World::new();
    let plain: Arc<dyn AgentBackend> = Arc::new(PlainCommandBackend::new(
        BackendId::new("plain-cli"),
        "Plain CLI",
        "plain-cli",
        Vec::<OsString>::new(),
    ));
    let host = world.host_with(vec![plain]).await;
    let parent = world
        .session(CLAUDE, &world.project("plain"), "parent")
        .await;
    insert_ended_child(
        &world,
        &parent,
        "plain-child",
        "plain-cli",
        &world.work,
        Some("some-conversation"),
    );
    // A backend the host lacks is told apart from one that cannot reopen.
    insert_ended_child(
        &world,
        &parent,
        "gone-child",
        "missing-agent",
        &world.work,
        Some("some-conversation"),
    );
    let (rows, runs) = (world.children_made(), world.run_count());
    let refused = parent
        .start(json!({ "task": "again", "resume": "plain-child" }))
        .await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("Plain CLI cannot reopen a conversation"),
        "{sentence}"
    );
    let refused = parent
        .start(json!({ "task": "again", "resume": "gone-child" }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains("does not have"), "{sentence}");
    assert_eq!(world.children_made(), rows);
    assert_eq!(world.run_count(), runs);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_is_judged_against_every_limit_and_counts_as_a_start_and_a_running_child() {
    let world = World::new();
    let host = world.host().await;
    let parent = world
        .session(CLAUDE, &world.project("limits"), "parent")
        .await;
    let neighbour = world
        .session(OTHER, &world.project("neighbour"), "neighbour")
        .await;
    world
        .ended_child(&parent, json!({ "task": "first", "name": "ended" }))
        .await;

    // Running children at once: one runs and the limit is one.
    parent
        .start(json!({ "task": "busy", "name": "busy" }))
        .await
        .done();
    world
        .settings(HostSettingsPatch {
            agent_children_per_parent: Some(1),
            ..HostSettingsPatch::default()
        })
        .await;
    let refused = parent
        .start(json!({ "task": "again", "resume": "ended" }))
        .await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("limit of 1 running agents per parent"),
        "{sentence}"
    );
    assert!(sentence.contains("busy"), "{sentence}");
    parent.stop("busy").await.done();
    let busy = world.newest_child_id(parent.id(), "busy").unwrap();
    world.ended("the busy child to stop", &[busy]).await;

    // The starts in the parent's life: two so far, and the limit is two.
    world
        .settings(HostSettingsPatch {
            agent_starts_per_parent: Some(2),
            ..HostSettingsPatch::default()
        })
        .await;
    let refused = parent
        .start(json!({ "task": "again", "resume": "ended" }))
        .await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("limit of 2 starts per parent"),
        "{sentence}"
    );
    assert_eq!(world.children_made(), 2);

    // The host's agent sessions: another session's child holds the only slot.
    neighbour
        .start(json!({ "task": "holding", "name": "holder" }))
        .await
        .done();
    world
        .settings(HostSettingsPatch {
            agent_starts_per_parent: Some(16),
            agent_sessions_per_host: Some(1),
            ..HostSettingsPatch::default()
        })
        .await;
    let refused = parent
        .start(json!({ "task": "again", "resume": "ended" }))
        .await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("limit of 1 agent sessions running on this host"),
        "{sentence}"
    );
    assert_eq!(world.children_made(), 3, "nothing started");

    // Within every limit it goes ahead, and is one more start and one more
    // running child.
    neighbour.stop("holder").await.done();
    let holder = world.newest_child_id(neighbour.id(), "holder").unwrap();
    world.ended("the holder to stop", &[holder]).await;
    let started = parent
        .start(json!({ "task": "again", "resume": "ended" }))
        .await
        .done();
    assert_eq!(started["name"], "ended");
    assert_eq!(world.children_made(), 4);
    let limits = parent.list().await.done()["limits"].clone();
    assert_eq!(limits["startsLeft"], 16 - 3, "{limits}");
    assert_eq!(limits["childrenLeft"], 0, "{limits}");
    assert_eq!(parent.children().await, ["ended"]);
    // It holds the parent's only running slot, as any child would.
    let refused = parent.start(json!({ "task": "one too many" })).await;
    let sentence = refused.refused();
    assert!(
        sentence.contains("limit of 1 running agents per parent"),
        "{sentence}"
    );
    assert!(sentence.contains("ended"), "{sentence}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_by_an_agent_at_the_depth_limit_is_refused_naming_the_depth() {
    let world = World::new();
    let host = world.host().await;
    let top = world.session(CLAUDE, &world.project("depth"), "top").await;
    top.start(json!({ "task": "lead", "name": "lead", "can_start": true }))
        .await
        .done();
    let lead = world.child_of(&top, "lead").await;
    world
        .ended_child(&lead, json!({ "task": "first", "name": "leaf" }))
        .await;
    world
        .settings(HostSettingsPatch {
            agent_depth: Some(1),
            ..HostSettingsPatch::default()
        })
        .await;
    let rows = world.children_made();
    let refused = lead
        .start(json!({ "task": "again", "resume": "leaf" }))
        .await;
    let sentence = refused.refused();
    assert!(sentence.contains("depth limit of 1"), "{sentence}");
    assert_eq!(world.children_made(), rows);

    world
        .settings(HostSettingsPatch {
            agent_depth: Some(2),
            ..HostSettingsPatch::default()
        })
        .await;
    lead.start(json!({ "task": "again", "resume": "leaf" }))
        .await
        .done();
    assert_eq!(lead.children().await, ["leaf"]);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn floti_agent_start_resume_reopens_an_ended_child_from_the_parents_shell() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("shell resume");
    for (backend, child_backend) in [(CLAUDE, OTHER), (OTHER, CLAUDE)] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        let name = format!("cli-{child_backend}");
        let ended = world
            .ended_child(
                &parent,
                json!({ "task": "first", "name": name, "backend": child_backend }),
            )
            .await;

        let resumed = world
            .shell(
                &parent,
                &format!("floti agent start --resume {name} --task \"carry on\""),
            )
            .await;
        assert_eq!(resumed.code, Some(0), "{resumed:?}");
        assert_eq!(resumed.stdout.trim(), name, "{resumed:?}");
        let run = world.resumed(&parent, &name, &ended).await;
        assert!(run.run.resumed);
        assert_eq!(run.run.opening_prompt.as_deref(), Some("carry on"));
        assert_eq!(
            run.record.parent_id,
            Some(parent.id()),
            "it acted as the session"
        );

        // Still running: refused, and the command exits non-zero.
        let again = world
            .shell(
                &parent,
                &format!("floti agent start --resume {name} --task again"),
            )
            .await;
        assert_ne!(again.code, Some(0), "{again:?}");
        assert!(again.stderr.contains("is still running"), "{again:?}");
        assert!(again.stdout.trim().is_empty(), "{again:?}");

        // Anything but the task is refused.
        let renamed = world
            .shell(
                &parent,
                &format!("floti agent start --resume {name} --task again --name other"),
            )
            .await;
        assert_ne!(renamed.code, Some(0), "{renamed:?}");
        assert!(renamed.stderr.contains("keeps its own"), "{renamed:?}");
        parent.stop(&name).await.done();
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Remote Control, inherited
// ---------------------------------------------------------------------------

/// The line a child runs Remote Control under: its parents' names and its own.
fn line(names: &[&str]) -> String {
    names.join(" \u{203a} ")
}

/// A session of `name` on `backend` launched from `profile`.
async fn from_profile(world: &World, backend: &str, name: &str, profile: u64) -> Agent {
    let folder = world.project(name);
    world
        .session_as(StartSessionRequest {
            profile_id: Some(profile),
            ..request(&folder, name, backend)
        })
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn s21_a_session_from_a_profile_with_remote_control_runs_it_and_its_children_run_it_under_the_whole_line()
 {
    let world = World::new();
    let host = world.host().await;
    let profile = world.remote_control_profile("remote", &world.outside("remote profile root"));

    let parent = from_profile(&world, CLAUDE, "api-refactor", profile).await;
    assert_eq!(parent.run.remote_control.as_deref(), Some("api-refactor"));
    assert_eq!(
        value_of(&parent.run.argv, "--remote-control"),
        Some("api-refactor")
    );
    assert_eq!(
        world
            .row_text(parent.id(), "remote_control_name")
            .as_deref(),
        Some("api-refactor"),
        "the row keeps the name"
    );

    let started = parent
        .start(json!({ "task": "lead", "backend": CLAUDE, "can_start": true, "name": "worker" }))
        .await;
    let worker_line = line(&["api-refactor", "worker"]);
    assert!(
        started
            .text()
            .contains(&format!("remote control: {worker_line}")),
        "{started:?}"
    );
    assert_eq!(started.done()["remoteControl"], worker_line);
    let child = world.child_of(&parent, "worker").await;
    assert_eq!(
        child.run.remote_control.as_deref(),
        Some(worker_line.as_str())
    );
    assert_eq!(
        value_of(&child.run.argv, "--remote-control"),
        Some(worker_line.as_str())
    );
    assert_eq!(
        world.row_text(child.id(), "remote_control_name").as_deref(),
        Some(worker_line.as_str())
    );

    child
        .start(json!({ "task": "do the work", "backend": CLAUDE, "name": "helper" }))
        .await
        .done();
    let grandchild = world.child_of(&child, "helper").await;
    let helper_line = line(&["api-refactor", "worker", "helper"]);
    assert_eq!(
        grandchild.run.remote_control.as_deref(),
        Some(helper_line.as_str()),
        "the grandchild is named with its whole line"
    );
    assert_eq!(
        world
            .row_text(grandchild.id(), "remote_control_name")
            .as_deref(),
        Some(helper_line.as_str())
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Send: a parent gives its child a turn
// ---------------------------------------------------------------------------

/// The key each backend's adapter submits a paste with, as the fake logs it.
fn submit_key(backend: &str) -> &'static str {
    if backend == CLAUDE { "\r" } else { "\n" }
}

impl Agent {
    async fn send(&self, child: &str, text: &str) -> Called {
        self.call("agents_send", json!({ "child": child, "text": text }))
            .await
    }
}

impl World {
    /// A parent and its running child on `backend`, in a folder with a space
    /// in its name.
    async fn family(&self, backend: &str, name: &str) -> (Agent, Agent) {
        let folder = self.project(&format!("send to {name}"));
        let parent = self
            .session(CLAUDE, &folder, &format!("parent of {name}"))
            .await;
        parent
            .start(json!({ "task": "wait for me", "name": name, "backend": backend }))
            .await
            .done();
        let child = self.child_of(&parent, name).await;
        // A paste and the key after it that reach a child before it reads its
        // terminal arrive in one read and are taken as one paste, so a send
        // waits for the child to read.
        eventually("the child to read its terminal", async || {
            self.reread(&child).listening.then_some(())
        })
        .await;
        (parent, child)
    }

    /// Has `parent` give its child `name` a turn that runs until `/idle`. A
    /// person typing it would be a person typing, which a send refuses after.
    /// Waits until the host's own activity reader has seen `child` busy.
    async fn until_busy(&self, child: &Agent) {
        const ACTIVITY: u64 = 8;
        let mut client = self.client().await;
        let mut latest: Vec<SessionActivityState> =
            match client.subscribe_on(ACTIVITY, "session:activity").await {
                Message::Snapshot(snapshot) => from_payload(&snapshot.state).expect("the activity"),
                other => panic!("no snapshot of the activity: {other:?}"),
            };
        while !latest
            .iter()
            .any(|state| state.id == child.id() && state.activity == Some(SessionActivity::Busy))
        {
            latest = client
                .event_on::<Vec<SessionActivityState>>(ACTIVITY, "the child busy", |_| true)
                .await;
        }
    }

    async fn give_a_held_turn(&self, parent: &Agent, child: &Agent, name: &str) {
        parent.send(name, "/busy hold").await.done();
        eventually("the child to begin the held turn", async || {
            self.reread(child)
                .received
                .iter()
                .any(|line| is_line(line, "/busy hold"))
                .then_some(())
        })
        .await;
    }

    /// Waits until the host has typed `text` into `child`, its row marked
    /// before it began.
    async fn typed(&self, child: &Agent, text: &str) {
        let id = i64::try_from(child.id()).expect("a session id");
        eventually(&format!("the host to type {text:?}"), async || {
            self.db()
                .query_row(
                    "SELECT 1 FROM agent_messages WHERE child_session_id = ?1 AND text = ?2 \
                     AND delivered_at IS NOT NULL AND typing_began_at IS NOT NULL",
                    rusqlite::params![id, text],
                    |_| Ok(()),
                )
                .ok()
        })
        .await;
    }

    /// Waits until `child` has taken `text` as a turn. Waited on here rather
    /// than through `eventually`, so that a child that never takes it says
    /// what reached it.
    async fn took(&self, child: &Agent, text: &str) -> Run {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let run = self.reread(child);
            if run.prompts.iter().any(|line| is_line(line, text)) {
                return run;
            }
            assert!(
                Instant::now() < deadline,
                "the child to take {text:?} as a turn within {PATIENCE:?}; pastes {:?}, submit keys {:?}, received {:?}, prompts {:?}",
                run.pastes,
                run.submit_keys,
                run.received,
                run.prompts
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// What the tool does for every backend is the contract's (`contract`);
/// `floti agent send` from a parent's shell is the same send.
#[tokio::test(flavor = "multi_thread")]
async fn floti_agent_send_to_an_idle_child_arrives_as_one_paste_then_the_submit_key_and_is_taken_as_one_turn()
 {
    let world = World::new();
    let host = world.host().await;
    let text = "first line
second line

fourth line";
    let (parent, child) = world.family(CLAUDE, "by-command").await;
    let (url, token) = parent.route();
    let outcome = subcommand(
        Subcommand::Send(cli_send("by-command", text, false)),
        url,
        token,
    )
    .await;
    assert_eq!(outcome.code, 0, "{outcome:?}");
    // Waited on here rather than through `eventually`, so that a child that
    // never takes the turn says what reached it: a paste with its submit key
    // in the same read, a submit key that came alone, or nothing at all.
    let deadline = Instant::now() + PATIENCE;
    let run = loop {
        let run = world.reread(&child);
        if run.prompts.iter().any(|prompt| prompt.trim_end() == text) {
            break run;
        }
        assert!(
            Instant::now() < deadline,
            "the child to take the turn within {PATIENCE:?}; pastes {:?}, submit keys {:?}, received {:?}",
            run.pastes,
            run.submit_keys,
            run.received
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    // One paste, whole, with its newlines. Its submit key came apart from it
    // or, read with it on a loaded machine, was pressed once more: the
    // adapter's own either way.
    assert_eq!(run.pastes.len(), 1, "{:?}", run.pastes);
    assert_eq!(run.pastes[0].0, text);
    if run.pastes[0].1 {
        assert_eq!(run.submit_keys.len(), 1, "{:?}", run.submit_keys);
    }
    assert_eq!(
        run.submit_keys.last().map(String::as_str),
        Some(submit_key(CLAUDE))
    );
    assert_eq!(run.interrupts, 0);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s21_a_child_and_its_parent_reopened_through_the_restore_offer_run_remote_control_under_their_lines()
 {
    let world = World::new();
    let host = world.host().await;
    let profile = world.remote_control_profile("remote", &world.outside("remote profile root"));
    let parent = from_profile(&world, CLAUDE, "api-refactor", profile).await;
    parent
        .start(json!({ "task": "lead", "backend": CLAUDE, "can_start": true, "name": "worker" }))
        .await
        .done();
    let child = world.child_of(&parent, "worker").await;
    // Each has been worked with, so there is a conversation to reopen.
    world.say_on_record(&parent, "carry on").await;
    world.say_on_record(&child, "carry on").await;
    let worker_line = line(&["api-refactor", "worker"]);

    // The host stops for an update: every row is left for the next start.
    let mut client = world.client().await;
    client
        .request::<HostStop>(&HostStopRequest {
            reason: HostStopReason::Update,
        })
        .await
        .expect("the stop is taken");
    drop(client);
    assert_eq!(host.stopped().await, HostStopReason::Update);

    let host = world.host().await;
    let mut client = world.client().await;
    let result = client
        .request::<SessionRestore>(&RestoreSessionsRequest {
            sessions: [parent.id(), child.id()]
                .into_iter()
                .map(|id| SessionToRestore {
                    id,
                    cols: 80,
                    rows: 24,
                    without_agent: false,
                    without_profile: false,
                })
                .collect(),
        })
        .await
        .expect("the restore is taken");
    drop(client);
    assert!(result.failed.is_empty(), "{result:?}");

    let reopened = |from: u64| {
        result
            .restored
            .iter()
            .find(|restored| restored.from == from)
            .unwrap_or_else(|| panic!("session {from} came back"))
            .launched
            .session
            .clone()
    };
    let parent_again = world
        .agent_after(reopened(parent.id()), &[&parent.run])
        .await;
    assert_eq!(
        value_of(&parent_again.run.argv, "--remote-control"),
        Some("api-refactor"),
        "{:?}",
        parent_again.run.argv
    );
    let child_again = world.agent_after(reopened(child.id()), &[&child.run]).await;
    assert_eq!(
        value_of(&child_again.run.argv, "--remote-control"),
        Some(worker_line.as_str()),
        "{:?}",
        child_again.run.argv
    );
    assert_eq!(
        world
            .row_text(child_again.id(), "remote_control_name")
            .as_deref(),
        Some(worker_line.as_str()),
        "the reopened row keeps the line"
    );
    host.stop(HostStopReason::Stop).await;
}

impl World {
    /// `host` stops for an update, which leaves every row running as a crash
    /// does, and the next one starts.
    async fn next_host(&self, host: RunningHost) -> RunningHost {
        let mut client = self.client().await;
        client
            .request::<HostStop>(&HostStopRequest {
                reason: HostStopReason::Update,
            })
            .await
            .expect("the stop is taken");
        drop(client);
        assert_eq!(host.stopped().await, HostStopReason::Update);
        self.host().await
    }

    /// Restores `agents`, asked for in that order, and answers each as it
    /// runs again.
    async fn restored<const N: usize>(&self, agents: [&Agent; N]) -> [Agent; N] {
        let mut client = self.client().await;
        let result: RestoreSessionsResult = client
            .request::<SessionRestore>(&RestoreSessionsRequest {
                sessions: agents
                    .iter()
                    .map(|agent| SessionToRestore {
                        id: agent.id(),
                        cols: 80,
                        rows: 24,
                        without_agent: false,
                        without_profile: false,
                    })
                    .collect(),
            })
            .await
            .expect("the restore is taken");
        drop(client);
        assert!(result.failed.is_empty(), "{result:?}");
        let mut again = Vec::new();
        for agent in agents {
            let back = result
                .restored
                .iter()
                .find(|restored| restored.from == agent.id())
                .unwrap_or_else(|| panic!("{} came back", agent.name()));
            let record = back.launched.session.clone();
            again.push(self.agent_after(record, &[&agent.run]).await);
        }
        again.try_into().expect("one for each")
    }

    /// Waits until `parent` hears that `child` reported `text`.
    async fn hears_report(&self, parent: &Agent, child: &str, text: &str) {
        eventually("the report to reach its parent", async || {
            let heard = parent
                .call("agents_wait", json!({ "children": [child] }))
                .await
                .done();
            heard["news"]
                .as_array()?
                .iter()
                .any(|news| news["event"] == "report" && news.to_string().contains(text))
                .then_some(())
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn restored_children_come_back_under_their_restored_parents_which_reach_them_as_before() {
    let world = World::new();
    let host = world.host().await;
    let lead = world.session(CLAUDE, &world.project("crash"), "lead").await;
    lead.start(json!({ "task": "build", "name": "builder", "can_start": true, "backend": CLAUDE }))
        .await
        .done();
    let builder = world.child_of(&lead, "builder").await;
    builder
        .start(json!({ "task": "help", "name": "helper", "backend": CLAUDE }))
        .await
        .done();
    let helper = world.child_of(&builder, "helper").await;
    for agent in [&lead, &builder, &helper] {
        world.say_on_record(agent, "carry on").await;
    }
    let helpers_tools = helper.tool_names().await;
    // A message is still waiting for the builder when it is lost.
    world.give_a_held_turn(&lead, &builder, "builder").await;
    lead.send("builder", "sent before the crash").await.done();

    let host = world.next_host(host).await;
    // Every child is asked for before the session that started it.
    let [helper_again, builder_again, lead_again] =
        world.restored([&helper, &builder, &lead]).await;

    assert_eq!(lead_again.record.parent_id, None);
    assert_eq!(builder_again.record.parent_id, Some(lead_again.id()));
    assert_eq!(helper_again.record.parent_id, Some(builder_again.id()));
    for column in [
        "child_name",
        "agent",
        "permission_mode",
        "can_start",
        "outlive",
        "child_worktree",
        "cwd",
    ] {
        for (before, after) in [(&builder, &builder_again), (&helper, &helper_again)] {
            assert_eq!(
                world.row_text(after.id(), column),
                world.row_text(before.id(), column),
                "{column}"
            );
        }
    }
    assert_eq!(helper_again.tool_names().await, helpers_tools);
    assert_eq!(lead_again.children().await, ["builder"]);
    assert_eq!(builder_again.children().await, ["helper"]);

    world.took(&builder_again, "sent before the crash").await;
    lead_again.send("builder", "sent after it").await.done();
    world.took(&builder_again, "sent after it").await;
    world
        .type_line(&builder_again, "/report done all of it is built")
        .await;
    world
        .hears_report(&lead_again, "builder", "all of it is built")
        .await;
    let read = lead_again
        .call("agents_read", json!({ "child": "builder" }))
        .await;
    assert!(!read.failed, "{read:?}");

    lead_again.stop("builder").await.done();
    world
        .ended(
            "the builder and its helper to end",
            &[builder_again.id(), helper_again.id()],
        )
        .await;
    assert_eq!(world.status(lead_again.id()), "running");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_child_restored_without_its_parent_runs_alone_until_the_parent_is_back_and_ends_with_it_again()
 {
    let world = World::new();
    let host = world.host().await;
    let lead = world.session(CLAUDE, &world.project("alone"), "lead").await;
    lead.start(json!({ "task": "build", "name": "builder", "backend": CLAUDE }))
        .await
        .done();
    let builder = world.child_of(&lead, "builder").await;
    for agent in [&lead, &builder] {
        world.say_on_record(agent, "carry on").await;
    }

    let host = world.next_host(host).await;
    let [alone] = world.restored([&builder]).await;
    // It keeps its link to the parent it lost, and is not ended as that
    // one's.
    assert_eq!(alone.record.parent_id, Some(lead.id()));
    assert_eq!(world.status(alone.id()), "running");
    world
        .type_line(&alone, "/report done while you were away")
        .await;

    // The lead is resumed later, from History.
    let mut client = world.client().await;
    client
        .request::<HistoryRefresh>(&())
        .await
        .expect("the history is read");
    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: lead.record.conversation_id.clone().unwrap(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("the conversation resumes");
    drop(client);
    let lead_again = world.agent_after(resumed.session, &[&lead.run]).await;
    assert_eq!(
        world.record(alone.id()).await.parent_id,
        Some(lead_again.id())
    );
    assert_eq!(lead_again.children().await, ["builder"]);
    world
        .hears_report(&lead_again, "builder", "while you were away")
        .await;

    // It was not started to outlive its parent, and does not.
    world.close(&lead_again).await;
    world
        .ended("the builder to end with its parent", &[alone.id()])
        .await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s22_a_parent_floti_launched_without_remote_control_starts_children_without_it_and_says_nothing_of_it()
 {
    let world = World::new();
    let host = world.host().await;
    // A profile that has it on, for a session that is not launched from it.
    world.remote_control_profile("remote", &world.outside("remote profile root"));
    let parent = world
        .session(CLAUDE, &world.project("plain"), "plain")
        .await;
    assert_eq!(parent.run.remote_control, None);
    assert!(!parent.run.argv.contains(&"--remote-control".to_owned()));

    let started = parent
        .start(json!({ "task": "lead", "backend": CLAUDE, "can_start": true, "name": "worker" }))
        .await;
    assert!(
        !started.text().to_lowercase().contains("remote control"),
        "{started:?}"
    );
    let answer = started.done();
    assert_eq!(answer["remoteControl"], Value::Null);
    assert_eq!(answer["remoteControlUnavailable"], false);
    let child = world.child_of(&parent, "worker").await;
    assert_eq!(child.run.remote_control, None);
    assert!(!child.run.argv.contains(&"--remote-control".to_owned()));
    assert_eq!(world.row_text(child.id(), "remote_control_name"), None);

    child
        .start(json!({ "task": "do the work", "backend": CLAUDE, "name": "helper" }))
        .await
        .done();
    let grandchild = world.child_of(&child, "helper").await;
    assert_eq!(grandchild.run.remote_control, None);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn s22_a_child_whose_backend_has_no_remote_control_starts_without_it_and_the_answer_says_so()
{
    let world = World::new();
    let host = world.host().await;
    let profile = world.remote_control_profile("remote", &world.outside("remote profile root"));
    let parent = from_profile(&world, CLAUDE, "api-refactor", profile).await;

    let started = parent
        .start(
            json!({ "task": "lead", "backend": OTHER, "can_start": true, "name": "other-child" }),
        )
        .await;
    let sentence = started.text().to_owned();
    assert!(
        sentence.contains("remote control: none") && sentence.contains("has none"),
        "{sentence}"
    );
    let answer = started.done();
    assert_eq!(answer["remoteControl"], Value::Null);
    assert_eq!(answer["remoteControlUnavailable"], true);
    let child = world.child_of(&parent, "other-child").await;
    assert!(!child.run.argv.iter().any(|arg| arg.contains("remote")));
    assert_eq!(world.row_text(child.id(), "remote_control_name"), None);

    // It has no name to give what it starts: a child on Claude Code under it
    // starts without.
    child
        .start(json!({ "task": "do the work", "backend": CLAUDE, "name": "below" }))
        .await
        .done();
    let below = world.child_of(&child, "below").await;
    assert_eq!(below.run.remote_control, None);

    // A session launched from the profile on an agent without Remote Control
    // runs without it too.
    let other = from_profile(&world, OTHER, "other-top", profile).await;
    assert_eq!(world.row_text(other.id(), "remote_control_name"), None);
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// The host's own question about closing a parent
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn s19_the_hosts_close_question_names_who_ends_and_who_outlives_and_agreeing_ends_exactly_those()
 {
    let world = World::new();
    let host = world.host().await;
    world
        .settings(HostSettingsPatch {
            agent_sessions_per_host: Some(12),
            ..HostSettingsPatch::default()
        })
        .await;
    let folder = world.project("closing");
    let parent = world.session(CLAUDE, &folder, "parent").await;
    parent
        .start(json!({ "task": "lead", "backend": CLAUDE, "can_start": true, "name": "middle" }))
        .await
        .done();
    parent
        .start(json!({ "task": "long job", "backend": OTHER, "outlive": true, "name": "keeper" }))
        .await
        .done();
    let middle = world.child_of(&parent, "middle").await;
    middle
        .start(json!({ "task": "work", "backend": OTHER, "name": "leaf" }))
        .await
        .done();
    middle
        .start(json!({ "task": "watch", "backend": OTHER, "outlive": true, "name": "stayer" }))
        .await
        .done();
    let keeper = world.child_of(&parent, "keeper").await;
    let leaf = world.child_of(&middle, "leaf").await;
    let kept_leaf = world.child_of(&middle, "stayer").await;

    // Another client closes the parent without asking first, as the window's
    // own question would not: the host asks.
    let mut client = world.client().await;
    client.subscribe_quietly(3, "session:confirm").await;
    let asked = client
        .request::<SessionClose>(&CloseSessionRequest {
            id: parent.id(),
            force: false,
        })
        .await
        .expect("the close is asked");
    assert!(!asked.closed);
    let question: SessionConfirmRequest = client
        .event_on(3, "the question", |_: &SessionConfirmRequest| true)
        .await;
    let mut ending = question.ending_ids.clone();
    ending.sort_unstable();
    assert_eq!(ending, [middle.id(), leaf.id()]);
    let mut outliving = question.outliving_ids.clone();
    outliving.sort_unstable();
    assert_eq!(outliving, [keeper.id(), kept_leaf.id()]);
    assert_eq!(question.confirm_label, "End 3 sessions");
    assert_eq!(question.session_names, ["parent", "middle", "leaf"]);
    // The question counts who ends with the parent; the window names them from
    // the ids above, and the sessions that outlive it from `outliving_ids`.
    assert!(
        question
            .detail
            .contains("It also ends the 2 sessions it started:"),
        "{}",
        question.detail
    );

    // No ends nothing. The answer is settled in its request, so the sessions
    // are all still running once it returns.
    client
        .request::<SessionConfirmed>(&SessionConfirmAnswer {
            id: question.id,
            agreed: false,
        })
        .await
        .expect("a no is taken");
    for agent in [&parent, &middle, &leaf, &keeper, &kept_leaf] {
        assert_eq!(world.status(agent.id()), "running", "{}", agent.name());
    }

    // Yes ends the parent and every session named as ending with it.
    client
        .request::<SessionClose>(&CloseSessionRequest {
            id: parent.id(),
            force: false,
        })
        .await
        .expect("the close is asked again");
    let again: SessionConfirmRequest = client
        .event_on(3, "the question again", |next: &SessionConfirmRequest| {
            next.id != question.id
        })
        .await;
    assert_eq!(again.ending_ids.len(), 2);
    client
        .request::<SessionConfirmed>(&SessionConfirmAnswer {
            id: again.id,
            agreed: true,
        })
        .await
        .expect("a yes is taken");
    world
        .ended(
            "the parent and what ends with it to end",
            &[parent.id(), middle.id(), leaf.id()],
        )
        .await;
    world
        .gone("their processes to end", &[&parent, &middle, &leaf])
        .await;
    for kept in [&keeper, &kept_leaf] {
        assert_eq!(world.status(kept.id()), "running", "{}", kept.name());
        assert!(alive(kept.run.pid), "{} keeps running", kept.name());
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_sent_to_a_working_child_is_queued_untyped_and_is_its_next_turn_once_the_current_one_ends()
 {
    let world = World::new();
    let host = world.host().await;
    for backend in [CLAUDE, OTHER] {
        let name = format!("busy-{backend}");
        let (parent, child) = world.family(backend, &name).await;
        world.give_a_held_turn(&parent, &child, &name).await;
        if backend == OTHER {
            // Only its hook tells this agent's turns: the host has heard the
            // turn begin before the send comes.
            world.until_busy(&child).await;
        }

        let sent = parent.send(&name, "next task\nin two lines").await.done();
        assert_eq!(sent["queued"], name.as_str(), "{backend}: {sent}");
        assert_eq!(sent["why"], "working", "{backend}: {sent}");
        let run = world.reread(&child);
        assert!(
            !run.pastes
                .iter()
                .any(|(text, _)| text.starts_with("next task")),
            "{backend} was typed into while its turn ran: {:?}",
            run.pastes
        );

        world.type_line(&child, "/idle").await;
        let run = eventually("the queued text to be the next turn", async || {
            let run = world.reread(&child);
            run.prompts
                .last()
                .is_some_and(|line| is_line(line, "next task\nin two lines"))
                .then_some(run)
        })
        .await;
        // Floti held it until the turn was over: the child never had to.
        assert!(
            !run.queued.iter().any(|line| line.starts_with("next task")),
            "{backend}: {:?}",
            run.queued
        );
    }
    host.stop(HostStopReason::Stop).await;
}

/// Which keys each agent takes then is the contract's (`contract`).
#[tokio::test(flavor = "multi_thread")]
async fn a_text_sent_with_now_by_a_parent_or_a_peer_is_read_during_the_turn_ahead_of_what_waits() {
    let world = World::new();
    let host = world.host().await;
    let (parent, child) = world.family(CLAUDE, "at-work").await;
    let peer = world
        .session(CLAUDE, &world.project("a peer's"), "peer")
        .await;
    world.give_a_held_turn(&parent, &child, "at-work").await;
    world.until_busy(&child).await;
    let waits = parent.send("at-work", "after it").await.done();
    assert_eq!(waits["why"], "working", "{waits}");

    let sent = parent
        .call(
            "agents_send",
            json!({ "child": "at-work", "text": "look at this", "now": true }),
        )
        .await
        .done();
    assert_eq!(sent["during_turn"], true, "{sent}");
    let told = peer
        .peer(json!({ "session": child.id(), "text": "and this", "now": true }))
        .await;
    assert!(told.text().contains("during its turn"), "{told:?}");
    let both = ["look at this".to_owned(), from_peer(&peer, "and this")];
    let read = |run: &Run| {
        both.iter()
            .all(|text| run.prompts.iter().any(|prompt| is_line(prompt, text)))
    };
    let run = eventually("both to be read", async || {
        let run = world.reread(&child);
        read(&run).then_some(run)
    })
    .await;
    assert_eq!(run.interrupts, 0);
    assert!(!run.received.iter().any(|line| is_line(line, "after it")));

    world.type_line(&child, "/idle").await;
    eventually("what waited to be the next turn", async || {
        let run = world.reread(&child);
        run.prompts
            .last()
            .is_some_and(|line| is_line(line, "after it"))
            .then_some(())
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

/// What the tool does for every backend is the contract's (`contract`);
/// `floti agent send --interrupt` from a parent's shell is the same send.
#[tokio::test(flavor = "multi_thread")]
async fn floti_agent_send_that_interrupts_presses_the_stop_key_first_and_the_child_takes_the_text_as_its_next_turn()
 {
    let world = World::new();
    let host = world.host().await;
    let (parent, child) = world.family(CLAUDE, "stop-by-command").await;
    world
        .give_a_held_turn(&parent, &child, "stop-by-command")
        .await;
    let (url, token) = parent.route();
    let outcome = subcommand(
        Subcommand::Send(cli_send("stop-by-command", "do this instead", true)),
        url,
        token,
    )
    .await;
    assert_eq!(outcome.code, 0, "{outcome:?}");
    let run = eventually("the child to take the text after the stop", async || {
        let run = world.reread(&child);
        run.prompts
            .last()
            .is_some_and(|line| is_line(line, "do this instead"))
            .then_some(run)
    })
    .await;
    assert_eq!(run.interrupts, 1);
    // The turn was ended before the text came, so nothing was queued.
    assert!(
        !run.queued
            .iter()
            .any(|line| is_line(line, "do this instead")),
        "{:?}",
        run.queued
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_hosts_close_question_for_a_session_with_no_children_is_the_plain_one() {
    let world = World::new();
    let host = world.host().await;
    let alone = world
        .session(CLAUDE, &world.project("alone"), "alone")
        .await;
    let mut client = world.client().await;
    client.subscribe_quietly(3, "session:confirm").await;
    client
        .request::<SessionClose>(&CloseSessionRequest {
            id: alone.id(),
            force: false,
        })
        .await
        .expect("the close is asked");
    let question: SessionConfirmRequest = client
        .event_on(3, "the question", |_: &SessionConfirmRequest| true)
        .await;
    assert_eq!(question.confirm_label, "End session");
    assert_eq!(question.session_names, ["alone"]);
    assert!(question.ending_ids.is_empty() && question.outliving_ids.is_empty());
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn floti_agent_send_from_a_sessions_own_shell_types_the_text_into_that_sessions_child() {
    let world = World::new();
    let host = world.host().await;
    let (parent, child) = world.family(OTHER, "shelled").await;
    let ran = world
        .shell(&parent, "floti agent send shelled \"look at the tests\"")
        .await;
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("Sent to shelled"), "{ran:?}");
    world.took(&child, "look at the tests").await;
    host.stop(HostStopReason::Stop).await;
}

/// A child a loaded machine does not schedule reads the paste and its submit
/// key in one read, and takes the key as a line break at the paste's end; the
/// host presses the key once more, and the text is the child's turn. The
/// child's reading is held, so that it happens on every OS.
#[tokio::test(flavor = "multi_thread")]
async fn floti_agent_send_from_a_shell_is_one_turn_though_the_child_reads_it_with_its_submit_key() {
    let world = World::new();
    let host = world.host().await;
    let (parent, child) = world.family(OTHER, "late").await;
    world.give_a_held_turn(&parent, &child, "late").await;
    let hold = world.other.home().join("hold-reading");
    std::fs::write(&hold, "").expect("hold the child's reading");
    let ran = world
        .shell(&parent, "floti agent send late \"look at the tests\"")
        .await;
    assert_eq!(ran.code, Some(0), "{ran:?}");
    world.type_line(&child, "/idle").await;
    world.typed(&child, "look at the tests").await;
    let held = world.other.home().join("hold-reading.held");
    eventually("the child to hold its reading", async || {
        held.exists().then_some(())
    })
    .await;
    std::fs::remove_file(&hold).expect("let the child read");

    let run = world.took(&child, "look at the tests").await;
    assert!(
        run.pastes.contains(&("look at the tests".to_owned(), true)),
        "the paste and its submit key were not read together: {:?}",
        run.pastes
    );
    assert_eq!(
        run.prompts
            .iter()
            .filter(|line| is_line(line, "look at the tests"))
            .count(),
        1,
        "{:?}",
        run.prompts
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_reaches_only_the_callers_own_running_children() {
    let world = World::new();
    let host = world.host().await;
    let (parent, child) = world.family(OTHER, "mine").await;
    let (_other_parent, other_child) = world.family(OTHER, "theirs").await;

    // A name that is no child of the caller's is not found, whoever has it.
    let refused = parent.send("theirs", "hello").await;
    assert!(
        refused
            .refused()
            .contains("No agent of yours is named theirs"),
        "{refused:?}"
    );
    let refused = parent.send("ghost", "hello").await;
    assert!(refused.refused().contains("ghost"), "{refused:?}");
    // Blank text and a missing name are refused before anything is typed.
    assert!(parent.send("mine", "   ").await.failed);
    assert!(
        parent
            .call("agents_send", json!({ "text": "x" }))
            .await
            .failed
    );

    // A child that has ended takes nothing.
    parent.stop("mine").await.done();
    world.ended("the child to stop", &[child.id()]).await;
    let refused = parent.send("mine", "hello").await;
    assert!(refused.refused().contains("mine has ended"), "{refused:?}");
    assert!(
        refused
            .refused()
            .contains("Resume it with agents_start resume"),
        "{refused:?}"
    );

    // None of that typed anything into any child.
    for run in [world.reread(&other_child), world.reread(&child)] {
        assert!(!run.received.iter().any(|line| line.contains("hello")));
        assert!(run.pastes.is_empty(), "{:?}", run.pastes);
    }
    host.stop(HostStopReason::Stop).await;
}

/// What a run has been typed, as the fake logged it: every line it took, every
/// paste and every turn.
fn typed_into(run: &Run) -> (Vec<String>, Vec<(String, bool)>, Vec<String>) {
    (
        run.received.clone(),
        run.pastes.clone(),
        run.prompts.clone(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_names_only_the_callers_own_children_and_nothing_else_is_typed_into_any_session() {
    let world = World::new();
    let host = world.host().await;
    // A parent with two children (so each is the other's sibling), another
    // family on the other backends, and a session nobody started with a tool.
    let a = world
        .session(CLAUDE, &world.project("alpha"), "alpha")
        .await;
    let b = world.session(OTHER, &world.project("bravo"), "bravo").await;
    let x = world.session(OTHER, &world.project("xray"), "xray").await;
    for (parent, kid, backend) in [
        (&a, "a-one", OTHER),
        (&a, "a-two", CLAUDE),
        (&b, "b-one", CLAUDE),
    ] {
        parent
            .start(json!({ "task": "work", "name": kid, "backend": backend }))
            .await
            .done();
    }
    let a_one = world.child_of(&a, "a-one").await;
    let a_two = world.child_of(&a, "a-two").await;
    let b_one = world.child_of(&b, "b-one").await;

    let everyone: [(&Agent, Option<&str>, Option<u64>); 6] = [
        (&a, None, None),
        (&b, None, None),
        (&x, None, None),
        (&a_one, Some("a-one"), Some(a.id())),
        (&a_two, Some("a-two"), Some(a.id())),
        (&b_one, Some("b-one"), Some(b.id())),
    ];
    let before: Vec<_> = everyone
        .iter()
        .map(|(agent, _, _)| typed_into(&world.reread(agent)))
        .collect();

    const MARKER: &str = "TYPED-WHERE-IT-MUST-NOT-BE";
    let mut calls = 0;
    for (caller, _, _) in everyone {
        for (other, child_name, owner) in everyone {
            // The caller's own children are what a send is for.
            if owner == Some(caller.id()) {
                continue;
            }
            // Its parent, itself, a sibling or a session it did not start: by
            // name, id, conversation, process and folder.
            for target in names_of(other, child_name)
                .into_iter()
                .filter(|target| !target.trim().is_empty())
            {
                let call = format!("{} naming {} as {target:?}", caller.name(), other.name());
                let sent = caller.send(&target, MARKER).await;
                assert!(
                    sent.refused().contains("No agent of yours is named"),
                    "agents_send {call}: {sent:?}"
                );
                let (url, token) = caller.route();
                let by_command = subcommand(
                    Subcommand::Send(cli_send(&target, MARKER, true)),
                    url,
                    token,
                )
                .await;
                assert_eq!(
                    by_command.code, 1,
                    "floti agent send {call}: {by_command:?}"
                );
                assert!(
                    by_command
                        .err
                        .as_deref()
                        .is_some_and(|err| err.contains("No agent of yours is named")),
                    "floti agent send {call}: {by_command:?}"
                );
                calls += 1;
            }
        }
    }
    assert!(calls > 60, "the reach test made {calls} rounds of calls");

    for ((agent, _, _), before) in everyone.iter().zip(&before) {
        let run = world.reread(agent);
        assert_eq!(
            &typed_into(&run),
            before,
            "something was typed into {}",
            agent.name()
        );
        assert!(
            !run.received.iter().any(|line| line.contains(MARKER)),
            "{} took the text",
            agent.name()
        );
        assert_eq!(run.interrupts, 0, "{} was interrupted", agent.name());
        assert_eq!(world.status(agent.id()), "running");
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Command children: floti agent run
// ---------------------------------------------------------------------------

/// The program a command child runs: it records where it runs, prints
/// `--count` lines, then exits with `--code` or, with `--hold`, stays until it
/// is ended.
const COMMAND_SCRIPT: &str = r#"import { writeFileSync } from 'node:fs';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const at = args.indexOf(`--${name}`);
  return at < 0 ? fallback : args[at + 1];
};
const record = option('record', '');
if (record) {
  const session = process.env.FLOTI_SESSION;
  writeFileSync(record, JSON.stringify({ cwd: process.cwd(), pid: process.pid, session }));
}
for (let line = 1; line <= Number(option('count', '0')); line += 1) {
  console.log(`line ${line}`);
}
if (args.includes('--hold')) {
  setInterval(() => {}, 100000);
} else {
  process.exitCode = Number(option('code', '0'));
}
"#;

/// The script, in a folder whose name has a space.
fn command_script(world: &World) -> PathBuf {
    let path = world.outside("command scripts").join("emit lines.mjs");
    std::fs::write(&path, COMMAND_SCRIPT).expect("write the script");
    path
}

/// A file the script records itself in, in a folder with a space.
fn record_file(world: &World, name: &str) -> PathBuf {
    world
        .outside("command records")
        .join(format!("{name}.json"))
}

/// What a parent types in its shell: `floti agent run` with `before` ahead of
/// the `--`, then the script with `options`.
fn run_script(before: &str, script: &Path, options: &str) -> String {
    format!(
        "floti agent run {before} -- \"{}\" \"{}\" {options}",
        text(floti_host::testkit::node()),
        text(script)
    )
}

/// Where and as what the script ran, once it has said.
async fn recorded(path: &Path) -> Value {
    eventually("the command to record where it runs", async || {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    })
    .await
}

/// The pid a recorded script ran as.
fn pid_of(ran: &Value) -> u32 {
    u32::try_from(ran["pid"].as_u64().expect("a pid")).unwrap()
}

/// The id of the command child `parent` started under `name`, which may have
/// exited already: the host lists the sessions running now only.
async fn command_child_id(world: &World, parent: &Agent, name: &str) -> u64 {
    eventually("the command child's row", async || {
        world.newest_child_id(parent.id(), name)
    })
    .await
}

/// The row of the command child `parent` started under `name`, which is
/// still running (a command that exits is not in the host's list).
async fn command_child(world: &World, parent: &Agent, name: &str) -> SessionRecord {
    let id = command_child_id(world, parent, name).await;
    world.record(id).await
}

/// How a session ended, as its row says.
#[derive(Debug)]
struct Ending {
    exit_code: Option<i32>,
    stopped: bool,
}

/// The row of `id` once it has ended.
async fn ended_row(world: &World, id: u64) -> Ending {
    world.ended("the command to end", &[id]).await;
    Ending {
        exit_code: world
            .row_text(id, "exit_code")
            .and_then(|code| code.parse().ok()),
        stopped: world.row_text(id, "stopped").as_deref() == Some("1"),
    }
}

/// Waits until none of `pids` is a process any more.
async fn gone_pids(what: &str, pids: &[u32]) {
    eventually(what, async || {
        pids.iter().all(|pid| !alive(*pid)).then_some(())
    })
    .await;
}

/// The news of `name`'s exit, as `floti agent wait <name> --json` gives it
/// from the parent's shell.
async fn exit_news(world: &World, parent: &Agent, name: &str) -> Value {
    eventually("the command's exit to reach its parent", async || {
        let waited = world
            .shell(parent, &format!("floti agent wait {name} --json"))
            .await;
        let answer: Value = serde_json::from_str(waited.stdout.trim()).ok()?;
        answer["news"].as_array()?.first().cloned()
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_child_runs_in_the_callers_folder_through_the_users_shell_with_no_agent_in_it() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("run folder");
    let script = command_script(&world);
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        let runs = world.run_count();
        let record = record_file(&world, backend);
        let started = world
            .shell(
                &parent,
                &run_script(
                    "--name tests",
                    &script,
                    &format!("--count 3 --hold --record \"{}\"", text(&record)),
                ),
            )
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        // The name alone, for a script to keep.
        assert_eq!(started.stdout.trim(), "tests", "{started:?}");

        let child = command_child(&world, &parent, "tests").await;
        assert_eq!(child.backend, BackendId::new("shell"), "{child:?}");
        assert_eq!(child.parent_id, Some(parent.id()), "{child:?}");
        assert_eq!(child.agent, None, "no agent: {child:?}");
        assert!(same_folder(Path::new(&child.cwd), &folder), "{child:?}");
        let line = child.command.clone().expect("the command line");
        assert!(
            line.contains("emit lines.mjs") && line.contains("--count 3"),
            "{line}"
        );
        // The user's shell was given the line, with its own flags first, and
        // the row names that shell's program ahead of them.
        assert!(child.argv.len() >= 3, "{child:?}");
        assert!(!child.argv[0].starts_with('-'), "{child:?}");
        assert!(child.argv[1].starts_with('-'), "{child:?}");
        assert!(
            child
                .argv
                .last()
                .is_some_and(|last| last.contains("emit lines.mjs")),
            "{child:?}"
        );

        // It ran in the caller's folder, as a process of its own.
        let ran = recorded(&record).await;
        assert!(
            same_folder(Path::new(ran["cwd"].as_str().expect("a folder")), &folder),
            "{ran}"
        );
        assert!(alive(pid_of(&ran)));

        // Marked as a session's, so it adds no phone and removes none.
        assert_eq!(ran["session"], "1", "{ran}");
        let floti = env!("CARGO_BIN_EXE_floti");
        let run = format!("floti agent run --name phone -- \"{floti}\" phone remove nobody");
        assert_eq!(world.shell(&parent, &run).await.code, Some(0));
        let news = exit_news(&world, &parent, "phone").await;
        assert_eq!(news["exitCode"], 1, "{news}");
        let said = strings(&news["lastLines"]).join(" ");
        assert!(
            said.contains("does not run in an agent's session"),
            "{said}"
        );

        // No agent: no run of a fake, no token and no tools in its row.
        assert_eq!(world.run_count(), runs, "a command is not an agent");
        assert_eq!(world.row_text(child.id, "agent_tools"), None);
        assert_eq!(world.status(child.id), "running");
        parent.stop("tests").await.done();
        ended_row(&world, child.id).await;
        gone_pids("the command's process to end", &[pid_of(&ran)]).await;
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_without_a_name_is_named_after_its_program_and_made_unique_among_all_children() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("names");
    let script = command_script(&world);
    let parent = world.session(CLAUDE, &folder, "parent").await;

    let mut ids = Vec::new();
    for expected in ["node", "node-2", "node-3"] {
        let started = world
            .shell(&parent, &run_script("", &script, "--hold"))
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        assert_eq!(started.stdout.trim(), expected, "{started:?}");
        ids.push(command_child(&world, &parent, expected).await.id);
    }

    // An agent child's name is taken as well.
    parent
        .start(json!({ "task": "work", "name": "tests" }))
        .await
        .done();
    let started = world
        .shell(&parent, &run_script("--name tests", &script, "--hold"))
        .await;
    assert_eq!(started.stdout.trim(), "tests-2", "{started:?}");
    ids.push(command_child(&world, &parent, "tests-2").await.id);

    // The caller's own children are the only ones its names are among.
    let other = world.session(OTHER, &folder, "other").await;
    let started = world
        .shell(&other, &run_script("", &script, "--hold"))
        .await;
    assert_eq!(started.stdout.trim(), "node", "{started:?}");
    ids.push(command_child(&world, &other, "node").await.id);

    world.close(&parent).await;
    world.close(&other).await;
    world
        .ended("the command children to end with their parents", &ids)
        .await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_child_ends_with_its_exit_code_and_its_parent_is_told_the_last_40_lines_and_no_notice_stands_for_it()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("exits");
    let script = command_script(&world);
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        let started = world
            .shell(
                &parent,
                &run_script("--name tests", &script, "--count 60 --code 3"),
            )
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        let child = command_child_id(&world, &parent, "tests").await;
        let ended = ended_row(&world, child).await;
        assert_eq!(ended.exit_code, Some(3), "{ended:?}");
        assert!(!ended.stopped, "it exited on its own: {ended:?}");

        // Its parent's wait gives the code and the last 40 lines, no more.
        let news = exit_news(&world, &parent, "tests").await;
        assert_eq!(news["event"], "ended", "{news}");
        assert_eq!(news["child"], "tests", "{news}");
        assert_eq!(news["exitCode"], 3, "{news}");
        let lines = strings(&news["lastLines"]);
        assert_eq!(lines.len(), 40, "{lines:?}");
        assert_eq!(lines.first().map(String::as_str), Some("line 21"));
        assert_eq!(lines.last().map(String::as_str), Some("line 60"));

        // As text, what a model reads.
        let quiet = world
            .shell(
                &parent,
                &run_script("--name quiet", &script, "--count 3 --code 0"),
            )
            .await;
        assert_eq!(quiet.code, Some(0), "{quiet:?}");
        let told = eventually("the command's exit to reach its parent", async || {
            let waited = world.shell(&parent, "floti agent wait quiet").await;
            waited
                .stdout
                .contains("quiet ended with exit code 0.")
                .then_some(waited.stdout)
        })
        .await;
        assert!(told.contains("Its last lines:"), "{told}");
        assert!(told.contains("line 3"), "{told}");

        // A command that failed is its parent's business: no notice stands
        // for a person. The exit of `quiet`, heard after the failed one's,
        // is the barrier: the host has long finished with `tests`'s end.
        let standing: i64 = world
            .db()
            .query_row("SELECT count(*) FROM notices", [], |row| row.get(0))
            .unwrap();
        assert_eq!(standing, 0, "no notice for a command that exited 3");
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_child_that_cannot_start_is_its_parents_news_and_raises_no_notice() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("gone folder");
    let script = command_script(&world);
    let parent = world.session(CLAUDE, &folder, "parent").await;
    // The folder the parent's record says it works in, where a command runs,
    // is not there any more.
    let gone = world.outside("moved away").join("not here");
    world
        .db()
        .execute(
            "UPDATE sessions SET cwd = ?1 WHERE id = ?2",
            rusqlite::params![text(&gone), i64::try_from(parent.id()).unwrap()],
        )
        .unwrap();
    let started = world
        .shell(
            &parent,
            &run_script("--name tests", &script, "--count 1 --code 0"),
        )
        .await;
    assert_ne!(started.code, Some(0), "{started:?}");

    // Its parent hears it never ran.
    let news = eventually("the failed launch to reach its parent", async || {
        let waited = world.shell(&parent, "floti agent wait --json").await;
        let answer: Value = serde_json::from_str(waited.stdout.trim()).ok()?;
        answer["news"]
            .as_array()?
            .iter()
            .find(|news| news["child"] == "tests")
            .cloned()
    })
    .await;
    assert_eq!(news["event"], "error", "{news}");
    assert_eq!(news["state"], "launch", "{news}");

    // The news is written last, so a notice would stand by now: none does.
    let standing: i64 = world
        .db()
        .query_row("SELECT count(*) FROM notices", [], |row| row.get(0))
        .unwrap();
    assert_eq!(standing, 0, "no notice for a command that never ran");
    host.stop(HostStopReason::Stop).await;
}

/// The `--code` this file's crash tests give: 0xC0000005 as PowerShell's
/// `$LASTEXITCODE` says it.
const CRASH_CODE: &str = "-1073741819";

/// What a process that exits with [`CRASH_CODE`] ends with, as the OS gives it
/// (the ledger keeps that) and as the host tells it (wrapped to a signed
/// 32-bit value). The OS answers: Windows keeps the whole 32 bits, 0xC0000005
/// (3221225477), and macOS and Linux keep the low 8 bits (5). The unit tests
/// prove the wrapping of a code above i32 on every OS.
fn crash_codes() -> (String, i32) {
    let status = std::process::Command::new(floti_host::testkit::node())
        .args(["-e", &format!("process.exit({CRASH_CODE})")])
        .status()
        .expect("run node");
    let wrapped = status.code().expect("the process ended with a code");
    (
        u32::from_ne_bytes(wrapped.to_ne_bytes()).to_string(),
        wrapped,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_crashes_with_a_code_above_i32_is_recorded_and_told_with_it_wrapped() {
    let world = World::new();
    let host = world.host().await;
    let mut ends = Ends::listen(&world).await;
    let folder = world.project("agent crashes");
    let (as_given, wrapped) = crash_codes();
    for backend in [CLAUDE, OTHER] {
        let session = world.session(backend, &folder, "crasher").await;
        world
            .type_line(&session, &format!("/crash {CRASH_CODE}"))
            .await;
        let record = ends.of("the crashed session's exit", session.id()).await;
        assert_eq!(record.exit_code, Some(wrapped), "{backend}: {record:?}");
        assert_eq!(
            world.row_text(session.id(), "exit_code").as_deref(),
            Some(as_given.as_str()),
            "{backend}"
        );
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_crashes_with_a_code_above_i32_ends_with_it_wrapped_in_its_row_its_news_and_its_inbox()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("crashes");
    let script = command_script(&world);
    let (as_given, wrapped) = crash_codes();
    let mut ends = Ends::listen(&world).await;
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        let options = format!("--count 50 --code {CRASH_CODE}");
        let started = world
            .shell(&parent, &run_script("--name crashed", &script, &options))
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        let child = command_child_id(&world, &parent, "crashed").await;
        world.ended("the command to end", &[child]).await;

        // The ledger keeps the code as the OS gave it; the record a client
        // reads carries it wrapped.
        assert_eq!(
            world.row_text(child, "exit_code").as_deref(),
            Some(as_given.as_str())
        );
        assert_eq!(world.row_text(child, "stopped").as_deref(), Some("0"));
        let record = ends.of("the command's exit", child).await;
        assert_eq!(record.exit_code, Some(wrapped), "{record:?}");

        // The ended event in the parent's inbox: the wrapped code and the
        // command's last 40 lines.
        let inbox = eventually("the exit to reach its parent's inbox", async || {
            world
                .db()
                .query_row(
                    "SELECT CAST(exit_code AS TEXT), detail FROM agent_inbox                      WHERE child_session_id = ?1 AND event = 'ended'",
                    [i64::try_from(child).unwrap()],
                    |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?)),
                )
                .ok()
        })
        .await;
        assert_eq!(inbox.0, Some(wrapped.to_string()), "{inbox:?}");
        assert_eq!(inbox.1.lines().count(), 40, "{inbox:?}");
        assert_eq!(inbox.1.lines().last(), Some("line 50"), "{inbox:?}");

        // floti agent wait --json: the same code and lines, never i32::MAX.
        let news = exit_news(&world, &parent, "crashed").await;
        assert_eq!(news["event"], "ended", "{news}");
        assert_eq!(news["exitCode"], wrapped, "{news}");
        assert_ne!(news["exitCode"], i32::MAX, "{news}");
        let lines = strings(&news["lastLines"]);
        assert_eq!(lines.len(), 40, "{lines:?}");
        assert_eq!(lines.last().map(String::as_str), Some("line 50"));

        // run --wait: its text and --json carry it, and its own exit status is
        // the code where it fits one (1 to 255) and 1 where it does not.
        let status = if wrapped > 0 { wrapped } else { 1 };
        let waited = world
            .shell(
                &parent,
                &run_script("--wait --name waited", &script, &options),
            )
            .await;
        assert_eq!(waited.code, Some(status), "{waited:?}");
        assert!(
            waited
                .stdout
                .contains(&format!("waited ended with exit code {wrapped}.")),
            "{waited:?}"
        );
        assert!(waited.stdout.contains("line 50"), "{waited:?}");
        let as_json = world
            .shell(
                &parent,
                &run_script("--wait --json --name shaped", &script, &options),
            )
            .await;
        assert_eq!(as_json.code, Some(status), "{as_json:?}");
        let answer: Value = serde_json::from_str(as_json.stdout.trim()).expect("the tool's JSON");
        assert_eq!(answer["news"][0]["exitCode"], wrapped, "{answer}");
        assert_eq!(strings(&answer["news"][0]["lastLines"]).len(), 40);
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn run_wait_returns_the_name_exit_code_and_lines_and_exits_with_the_commands_code() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("waits");
    let script = command_script(&world);
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;

        let passed = world
            .shell(
                &parent,
                &run_script("--wait --name quick", &script, "--count 3 --code 0"),
            )
            .await;
        assert_eq!(passed.code, Some(0), "{passed:?}");
        assert_eq!(passed.stdout.lines().next(), Some("quick"), "{passed:?}");
        assert!(
            passed.stdout.contains("quick ended with exit code 0."),
            "{passed:?}"
        );
        assert!(passed.stdout.contains("line 3"), "{passed:?}");

        let failed = world
            .shell(
                &parent,
                &run_script("--wait --name failing", &script, "--count 2 --code 7"),
            )
            .await;
        assert_eq!(failed.code, Some(7), "{failed:?}");
        assert_eq!(failed.stdout.lines().next(), Some("failing"), "{failed:?}");
        assert!(
            failed.stdout.contains("failing ended with exit code 7."),
            "{failed:?}"
        );
        assert!(failed.stdout.contains("line 2"), "{failed:?}");

        // --json is the tool's own answer, and the status is still the code.
        let as_json = world
            .shell(
                &parent,
                &run_script("--wait --json --name shaped", &script, "--count 2 --code 2"),
            )
            .await;
        assert_eq!(as_json.code, Some(2), "{as_json:?}");
        let answer: Value = serde_json::from_str(as_json.stdout.trim()).expect("the tool's JSON");
        assert_eq!(answer["name"], "shaped", "{answer}");
        assert_eq!(answer["news"][0]["exitCode"], 2, "{answer}");
        let lines = strings(&answer["news"][0]["lastLines"]);
        assert!(
            lines.ends_with(&["line 1".to_owned(), "line 2".to_owned()]),
            "{lines:?}"
        );

        // The same through the subcommand's own code, with no shell between.
        let (url, token) = parent.route();
        let outcome = subcommand(
            Subcommand::Run(RunCommand {
                command: vec![
                    text(floti_host::testkit::node()),
                    text(&script),
                    "--code".to_owned(),
                    "4".to_owned(),
                ],
                name: Some("direct".to_owned()),
                wait: true,
                json: false,
            }),
            url,
            token,
        )
        .await;
        assert_eq!(outcome.code, 4, "{outcome:?}");
        assert!(
            outcome
                .out
                .as_deref()
                .is_some_and(|out| out.starts_with("direct\n")),
            "{outcome:?}"
        );
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_child_takes_no_turns_so_a_send_to_it_is_refused() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("turns");
    let script = command_script(&world);
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        let record = record_file(&world, &format!("turns {backend}"));
        let started = world
            .shell(
                &parent,
                &run_script(
                    "--name server",
                    &script,
                    &format!("--hold --record \"{}\"", text(&record)),
                ),
            )
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        recorded(&record).await;
        let child = command_child(&world, &parent, "server").await;

        let sent = parent.send("server", "hello").await;
        assert!(sent.refused().contains("takes no turns"), "{sent:?}");
        let interrupting = parent
            .call(
                "agents_send",
                json!({ "child": "server", "text": "hello", "interrupt": true }),
            )
            .await;
        assert!(
            interrupting.refused().contains("takes no turns"),
            "{interrupting:?}"
        );
        let by_command = world.shell(&parent, "floti agent send server hello").await;
        assert_ne!(by_command.code, Some(0), "{by_command:?}");
        assert!(
            by_command.stderr.contains("takes no turns"),
            "{by_command:?}"
        );
        assert!(by_command.stdout.trim().is_empty(), "{by_command:?}");
        assert_eq!(world.status(child.id), "running");

        parent.stop("server").await.done();
        ended_row(&world, child.id).await;
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_child_ends_with_its_parent_or_when_its_parent_stops_it_and_no_one_elses_does() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("endings");
    let script = command_script(&world);
    let parent = world.session(CLAUDE, &folder, "parent").await;
    let stranger = world.session(OTHER, &folder, "stranger").await;

    let mut pids = Vec::new();
    for name in ["first", "second"] {
        let record = record_file(&world, name);
        let started = world
            .shell(
                &parent,
                &run_script(
                    &format!("--name {name}"),
                    &script,
                    &format!("--hold --record \"{}\"", text(&record)),
                ),
            )
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        pids.push(pid_of(&recorded(&record).await));
    }
    let first = command_child(&world, &parent, "first").await;
    let second = command_child(&world, &parent, "second").await;

    // Another session reaches neither by its name.
    let refused = stranger.stop("first").await;
    assert!(
        refused.refused().contains("No agent of yours is named"),
        "{refused:?}"
    );
    let waited = stranger
        .call("agents_wait", json!({ "children": ["first"] }))
        .await;
    assert!(waited.failed, "{waited:?}");
    assert_eq!(world.status(first.id), "running");
    assert!(alive(pids[0]));

    // Its parent ends one sooner, from its shell.
    let stopped = world.shell(&parent, "floti agent stop first").await;
    assert_eq!(stopped.code, Some(0), "{stopped:?}");
    let ended = ended_row(&world, first.id).await;
    assert!(ended.stopped, "{ended:?}");
    gone_pids("the stopped command's process to end", &pids[..1]).await;
    assert_eq!(world.status(second.id), "running");
    assert!(alive(pids[1]));

    // The other ends with its parent.
    world.close(&parent).await;
    ended_row(&world, second.id).await;
    gone_pids("the command's process to end with its parent", &pids[1..]).await;
    assert_eq!(world.status(stranger.id()), "running");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_run_from_the_agents_own_tool_call_runs_a_command_child_that_wait_read_and_stop_reach()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("run tool");
    let script = command_script(&world);
    let node = text(floti_host::testkit::node());
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;
        let runs = world.run_count();
        let record = record_file(&world, &format!("tool {backend}"));
        let started = parent
            .call(
                "agents_run",
                json!({
                    "command": [
                        node,
                        text(&script),
                        "--count", "3", "--hold", "--record", text(&record),
                    ],
                    "name": "tests",
                }),
            )
            .await
            .done();
        assert_eq!(started["name"], "tests", "{started}");
        assert!(
            same_folder(
                Path::new(started["folder"].as_str().expect("a folder")),
                &folder
            ),
            "{started}"
        );

        // A command child like one `floti agent run` starts, in the caller's
        // folder, with no agent in it.
        let child = command_child(&world, &parent, "tests").await;
        assert_eq!(child.backend, BackendId::new("shell"), "{child:?}");
        assert_eq!(child.parent_id, Some(parent.id()), "{child:?}");
        assert_eq!(child.agent, None, "{child:?}");
        let ran = recorded(&record).await;
        assert!(
            same_folder(Path::new(ran["cwd"].as_str().expect("a folder")), &folder),
            "{ran}"
        );
        assert_eq!(world.run_count(), runs, "a command is not an agent");
        let refused = world
            .client()
            .await
            .request::<SessionInterrupt>(&SessionInterruptRequest {
                host_session_id: child.id,
            })
            .await
            .expect_err("a command has no turn to stop");
        assert!(refused.message.contains("runs a command"), "{refused:?}");

        // agents_read sees its lines, and agents_stop ends it.
        eventually("the command's lines on its screen", async || {
            parent
                .read("tests", None)
                .await
                .text()
                .contains("line 3")
                .then_some(())
        })
        .await;
        parent.stop("tests").await.done();
        assert!(ended_row(&world, child.id).await.stopped);
        gone_pids("the command's process to end", &[pid_of(&ran)]).await;

        // agents_wait hears a run's exit, with its code and last lines.
        parent
            .call(
                "agents_run",
                json!({
                    "command": [node, text(&script), "--count", "2", "--code", "3"],
                    "name": "quick",
                }),
            )
            .await
            .done();
        let news = eventually("the run's exit to reach its parent", async || {
            let waited = parent
                .call("agents_wait", json!({ "children": ["quick"] }))
                .await
                .done();
            waited["news"].as_array()?.first().cloned()
        })
        .await;
        assert_eq!(news["event"], "ended", "{news}");
        assert_eq!(news["child"], "quick", "{news}");
        assert_eq!(news["exitCode"], 3, "{news}");
        assert_eq!(strings(&news["lastLines"]), ["line 1", "line 2"], "{news}");

        // A call with no command is refused, and starts nothing.
        let made = world.children_made();
        let empty = parent
            .call(
                "agents_run",
                json!({ "command": ["  "], "name": "nothing" }),
            )
            .await;
        assert!(
            empty.refused().contains("Give the command to run"),
            "{empty:?}"
        );
        assert_eq!(world.children_made(), made, "nothing started");
    }

    // A shell is told what to give.
    let parent = world.session(CLAUDE, &folder, "shell parent").await;
    let made = world.children_made();
    let empty = world.shell(&parent, "floti agent run --name nothing").await;
    assert_ne!(empty.code, Some(0), "{empty:?}");
    assert!(
        empty.stderr.contains("Give the command after --"),
        "{empty:?}"
    );
    assert_eq!(world.children_made(), made, "nothing started");
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Read: a parent sees its child's screen
// ---------------------------------------------------------------------------

impl Agent {
    /// `agents_read` of `child`, with `lines` above the screen when given.
    async fn read(&self, child: &str, lines: Option<u64>) -> Called {
        let mut arguments = json!({ "child": child });
        if let Some(lines) = lines {
            arguments["lines"] = json!(lines);
        }
        self.call("agents_read", arguments).await
    }
}

/// The lines an `agents_read` answer holds, from its JSON block.
fn read_lines(read: &Called) -> Vec<String> {
    strings(&read.done()["lines"])
}

/// What a shell printed, with the line breaks of every OS as `\n` and the
/// last one dropped.
fn printed(run: &ShellRun) -> String {
    run.stdout
        .replace("\r\n", "\n")
        .trim_end_matches('\n')
        .to_owned()
}

/// The numbered lines of `lines`, in the order they were printed.
fn numbered(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.starts_with("line "))
        .cloned()
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parent_reads_the_screen_and_up_to_200_lines_above_it_of_a_child_as_plain_text_on_either_backend()
 {
    let world = World::new();
    let host = world.host().await;
    for backend in [CLAUDE, OTHER] {
        let (parent, child) = world.family(backend, "worker").await;
        // More than a screen (32 rows) and more than 200 lines of output.
        // Typed as a person types it: a command begins no turn, so the host
        // may press the submit key again for one an agent sent, at any moment
        // while this reads.
        world.type_line(&child, "/flood 400").await;
        // The answer and the prompt drawn after it are separate writes, so the
        // screen is taken once the prompt is on it too: every read after that
        // sees the same lines.
        let full = eventually(
            "the flood and the prompt after it to reach the child's screen",
            async || {
                let read = parent.read("worker", None).await;
                let settled = !read.failed
                    && read.text().contains("flood done")
                    && read_lines(&read)
                        .last()
                        .is_some_and(|line| line.trim_end().ends_with('>'));
                settled.then_some(read)
            },
        )
        .await;
        let typed_before = typed_into(&world.reread(&child));

        // The screen and 200 lines above it, as text.
        let default = read_lines(&full);
        let screen = read_lines(&parent.read("worker", Some(0)).await);
        assert!(
            (1..=32).contains(&screen.len()),
            "{backend}: the screen is {} lines",
            screen.len()
        );
        assert_eq!(default.len(), screen.len() + 200, "{backend}");
        assert!(
            default[0].starts_with("flood "),
            "{backend}: the first line above the screen: {:?}",
            default[0]
        );
        assert!(
            default.iter().any(|line| line.contains("flood done")),
            "{backend}"
        );
        assert!(
            !full.text().contains('\u{1b}') && !default.iter().any(|line| line.contains('\u{1b}')),
            "{backend}: an escape sequence in the text"
        );
        assert_eq!(full.text(), default.join("\n"), "{backend}");
        assert_eq!(
            default[200..],
            screen[..],
            "{backend}: the screen is the end of the text"
        );

        // With lines, at most that many above the screen; never more than 200.
        let five = read_lines(&parent.read("worker", Some(5)).await);
        assert_eq!(five.len(), screen.len() + 5, "{backend}");
        assert_eq!(five[5..], screen[..], "{backend}");
        let many = read_lines(&parent.read("worker", Some(5000)).await);
        assert_eq!(many, default, "{backend}: never more than 200 above");

        // The same from the parent's shell.
        let by_command = world
            .shell(&parent, "floti agent read worker --lines 5")
            .await;
        assert_eq!(by_command.code, Some(0), "{by_command:?}");
        assert_eq!(printed(&by_command), five.join("\n"), "{backend}");
        let json = world
            .shell(&parent, "floti agent read worker --lines 0 --json")
            .await;
        assert_eq!(json.code, Some(0), "{json:?}");
        let answer: Value = serde_json::from_str(json.stdout.trim()).expect("JSON");
        assert_eq!(strings(&answer["lines"]), screen, "{backend}");
        assert_eq!(answer["name"], "worker");
        assert_eq!(answer["command"], false);

        // A number that is no number of lines is refused, naming lines.
        for lines in [json!(-1), json!("many"), json!(1.5)] {
            let refused = parent
                .call("agents_read", json!({ "child": "worker", "lines": lines }))
                .await;
            assert!(refused.refused().contains("lines is a whole number"));
        }

        // Reading typed nothing into the child, and it still runs.
        assert_eq!(typed_into(&world.reread(&child)), typed_before, "{backend}");
        assert_eq!(world.status(child.id()), "running");
        parent.stop("worker").await.done();
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_child_that_has_ended_has_no_screen_to_read_and_the_answer_says_so() {
    let world = World::new();
    let host = world.host().await;
    let (parent, child) = world.family(OTHER, "done").await;
    parent.send("done", "/exit").await.done();
    world.ended("the child to exit", &[child.id()]).await;
    let read = parent.read("done", None).await;
    assert!(read.refused().contains("has ended"), "{read:?}");
    assert!(read.text().contains("no screen"), "{read:?}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parent_reads_a_command_childs_recent_output_while_it_runs_and_its_last_lines_once_it_has_exited()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("read commands");
    let script = command_script(&world);
    for backend in [CLAUDE, OTHER] {
        let parent = world
            .session(backend, &folder, &format!("parent {backend}"))
            .await;

        // Running: 60 lines printed, the command still alive.
        let started = world
            .shell(
                &parent,
                &run_script("--name serving", &script, "--count 60 --hold"),
            )
            .await;
        assert_eq!(started.code, Some(0), "{started:?}");
        let serving = command_child(&world, &parent, "serving").await;
        let running = eventually("the command's output on its screen", async || {
            let read = parent.read("serving", None).await;
            (!read.failed && read.text().contains("line 60")).then_some(read)
        })
        .await;
        let body = running.done();
        assert_eq!(body["command"], true, "{body}");
        assert_eq!(body["ended"], false, "{body}");
        let lines = strings(&body["lines"]);
        assert!(!running.text().contains('\u{1b}'), "{backend}");
        assert_eq!(
            numbered(&lines),
            (1..=60).map(|n| format!("line {n}")).collect::<Vec<_>>(),
            "{backend}: {lines:?}"
        );
        // Only the screen: the 32 rows of a child's terminal, the last 60
        // lines' end among them.
        let screen = read_lines(&parent.read("serving", Some(0)).await);
        assert!(screen.len() <= 32, "{backend}: {screen:?}");
        assert_eq!(screen.last().map(String::as_str), Some("line 60"));
        let by_command = world.shell(&parent, "floti agent read serving").await;
        assert_eq!(by_command.code, Some(0), "{by_command:?}");
        assert_eq!(printed(&by_command), running.text(), "{backend}");

        // Exited: 60 lines and exit code 3; the last 40 are what is kept.
        let ran = world
            .shell(
                &parent,
                &run_script("--name finished", &script, "--count 60 --code 3"),
            )
            .await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        let finished = command_child_id(&world, &parent, "finished").await;
        assert_eq!(ended_row(&world, finished).await.exit_code, Some(3));
        let after = parent.read("finished", None).await;
        let body = after.done();
        assert_eq!(body["command"], true, "{body}");
        assert_eq!(body["ended"], true, "{body}");
        let kept = strings(&body["lines"]);
        assert_eq!(kept.len(), 40, "{backend}: {kept:?}");
        assert_eq!(kept.first().map(String::as_str), Some("line 21"));
        assert_eq!(kept.last().map(String::as_str), Some("line 60"));
        assert!(!after.text().contains('\u{1b}'), "{backend}");
        // The same lines the parent is told with the exit, and from its shell.
        let news = exit_news(&world, &parent, "finished").await;
        assert_eq!(strings(&news["lastLines"]), kept, "{backend}");
        let by_command = world.shell(&parent, "floti agent read finished").await;
        assert_eq!(printed(&by_command), kept.join("\n"), "{backend}");
        // A client is given them too, and nothing of a command still running.
        let mut client = world.client().await;
        for (id, lines) in [(finished, kept), (serving.id, Vec::new())] {
            let given = client
                .request::<SessionLastLines>(&SessionLastLinesRequest {
                    host_session_id: id,
                })
                .await
                .unwrap();
            assert_eq!(given.lines, lines, "{backend}");
        }

        parent.stop("serving").await.done();
        ended_row(&world, serving.id).await;
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_names_only_the_callers_own_children_and_nothing_is_typed_into_any_session() {
    let world = World::new();
    let host = world.host().await;
    let a = world
        .session(CLAUDE, &world.project("alpha read"), "alpha")
        .await;
    let b = world
        .session(OTHER, &world.project("bravo read"), "bravo")
        .await;
    let x = world
        .session(OTHER, &world.project("xray read"), "xray")
        .await;
    for (parent, kid, backend) in [
        (&a, "a-one", OTHER),
        (&a, "a-two", CLAUDE),
        (&b, "b-one", CLAUDE),
    ] {
        parent
            .start(json!({ "task": "work", "name": kid, "backend": backend }))
            .await
            .done();
    }
    let a_one = world.child_of(&a, "a-one").await;
    let a_two = world.child_of(&a, "a-two").await;
    let b_one = world.child_of(&b, "b-one").await;

    let everyone: [(&Agent, Option<&str>, Option<u64>); 6] = [
        (&a, None, None),
        (&b, None, None),
        (&x, None, None),
        (&a_one, Some("a-one"), Some(a.id())),
        (&a_two, Some("a-two"), Some(a.id())),
        (&b_one, Some("b-one"), Some(b.id())),
    ];
    let before: Vec<_> = everyone
        .iter()
        .map(|(agent, _, _)| typed_into(&world.reread(agent)))
        .collect();

    let mut calls = 0;
    for (caller, _, _) in everyone {
        for (other, child_name, owner) in everyone {
            // The caller's own children are what a read is for.
            if owner == Some(caller.id()) {
                continue;
            }
            // Its parent, itself, a sibling or a session it did not start: by
            // name, id, conversation, process and folder.
            for target in names_of(other, child_name)
                .into_iter()
                .filter(|target| !target.trim().is_empty())
            {
                let call = format!("{} naming {} as {target:?}", caller.name(), other.name());
                let read = caller.read(&target, Some(200)).await;
                assert!(
                    read.refused().contains("No agent of yours is named"),
                    "agents_read {call}: {read:?}"
                );
                let (url, token) = caller.route();
                let by_command =
                    subcommand(Subcommand::Read(cli_read(&target, Some(200))), url, token).await;
                assert_eq!(
                    by_command.code, 1,
                    "floti agent read {call}: {by_command:?}"
                );
                assert!(
                    by_command
                        .err
                        .as_deref()
                        .is_some_and(|err| err.contains("No agent of yours is named")),
                    "floti agent read {call}: {by_command:?}"
                );
                assert!(by_command.out.is_none(), "{call}: {by_command:?}");
                calls += 1;
            }
        }
    }
    assert!(calls > 60, "the reach test made {calls} rounds of calls");

    for ((agent, _, _), before) in everyone.iter().zip(&before) {
        assert_eq!(
            &typed_into(&world.reread(agent)),
            before,
            "something was typed into {}",
            agent.name()
        );
        assert_eq!(world.status(agent.id()), "running");
    }
    host.stop(HostStopReason::Stop).await;
}

fn cli_read(child: &str, lines: Option<u32>) -> ReadCommand {
    ReadCommand {
        child: child.to_owned(),
        lines,
        json: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_command_childs_own_parent_waits_on_reads_or_stops_it() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("reach");
    let script = command_script(&world);
    // A grandparent, its child (the command child's parent) and that child's
    // sibling; another family; and a session nobody started.
    let grandparent = world.session(CLAUDE, &folder, "grandparent").await;
    for name in ["mid", "sibling"] {
        grandparent
            .start(json!({ "task": "work", "name": name, "can_start": true }))
            .await
            .done();
    }
    let parent = world.child_of(&grandparent, "mid").await;
    let sibling = world.child_of(&grandparent, "sibling").await;
    let other_parent = world.session(OTHER, &folder, "other parent").await;
    let loner = world.session(CLAUDE, &folder, "loner").await;

    let record = record_file(&world, "reach");
    let started = world
        .shell(
            &parent,
            &run_script(
                "--name tests",
                &script,
                &format!("--count 3 --hold --record \"{}\"", text(&record)),
            ),
        )
        .await;
    assert_eq!(started.code, Some(0), "{started:?}");
    let pid = pid_of(&recorded(&record).await);
    let tests = command_child(&world, &parent, "tests").await;
    eventually("the command's lines on its screen", async || {
        parent
            .read("tests", None)
            .await
            .text()
            .contains("line 3")
            .then_some(())
    })
    .await;

    // A sibling, another parent, the grandparent and a session nobody started
    // are all told there is no such child, by every route.
    for stranger in [&sibling, &other_parent, &grandparent, &loner] {
        let who = stranger.name();
        let waited = stranger
            .call("agents_wait", json!({ "children": ["tests"] }))
            .await;
        assert!(
            waited.refused().contains("tests is not one of your agents"),
            "{who} waiting: {waited:?}"
        );
        let read = stranger.read("tests", None).await;
        assert!(
            read.refused().contains("No agent of yours is named tests"),
            "{who} reading: {read:?}"
        );
        let stopped = stranger.stop("tests").await;
        assert!(
            stopped
                .refused()
                .contains("No agent of yours is named tests"),
            "{who} stopping: {stopped:?}"
        );
        let sent = stranger.send("tests", "hello").await;
        assert!(
            sent.refused().contains("No agent of yours is named tests"),
            "{who} sending: {sent:?}"
        );
        for command in [
            "floti agent wait tests",
            "floti agent read tests",
            "floti agent stop tests",
        ] {
            let ran = world.shell(stranger, command).await;
            assert_ne!(ran.code, Some(0), "{who}: {command}: {ran:?}");
            assert!(ran.stdout.trim().is_empty(), "{who}: {command}: {ran:?}");
        }
    }
    // Nothing of that reached it.
    assert_eq!(world.status(tests.id), "running");
    assert!(alive(pid));

    // Its parent reaches it: reads it, then stops it.
    let own = world.shell(&parent, "floti agent read tests").await;
    assert_eq!(own.code, Some(0), "{own:?}");
    assert!(printed(&own).contains("line 3"), "{own:?}");
    parent.stop("tests").await.done();
    assert!(ended_row(&world, tests.id).await.stopped);
    gone_pids("the stopped command's process to end", &[pid]).await;
    host.stop(HostStopReason::Stop).await;
}

/// Runs a command child called `name` that stays until it is ended.
async fn run_held(world: &World, parent: &Agent, script: &Path, name: &str) -> ShellRun {
    world
        .shell(
            parent,
            &run_script(&format!("--name {name}"), script, "--hold"),
        )
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fifth_command_child_is_refused_naming_the_limit_and_what_holds_it() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("fifth");
    let script = command_script(&world);
    let parent = world.session(CLAUDE, &folder, "parent").await;

    let mut ids = Vec::new();
    for name in ["one", "two", "three", "four"] {
        let started = run_held(&world, &parent, &script, name).await;
        assert_eq!(started.code, Some(0), "{started:?}");
        ids.push(command_child(&world, &parent, name).await.id);
    }
    let fifth = run_held(&world, &parent, &script, "five").await;
    assert_ne!(fifth.code, Some(0), "{fifth:?}");
    assert!(
        fifth
            .stderr
            .contains("The command-children limit of 4 per parent holds"),
        "{fifth:?}"
    );
    for holder in ["one", "two", "three", "four"] {
        assert!(fifth.stderr.contains(holder), "{fifth:?}");
    }
    assert!(fifth.stderr.contains("emit lines.mjs"), "{fifth:?}");
    assert!(fifth.stderr.contains("Wait for news and run again"));
    assert!(fifth.stdout.trim().is_empty(), "{fifth:?}");
    assert_eq!(world.newest_child_id(parent.id(), "five"), None);

    // A command that ends makes room for the next.
    parent.stop("one").await.done();
    ended_row(&world, ids[0]).await;
    let again = run_held(&world, &parent, &script, "five").await;
    assert_eq!(again.code, Some(0), "{again:?}");
    command_child(&world, &parent, "five").await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn command_children_are_counted_apart_from_every_agent_limit() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("apart");
    let script = command_script(&world);

    // Every agent slot taken: the parent still runs a command.
    let full = world.session(CLAUDE, &folder, "full of agents").await;
    for name in ["a1", "a2", "a3", "a4"] {
        full.start(json!({ "task": "work", "name": name, "backend": OTHER }))
            .await
            .done();
    }
    let refused = full.start(json!({ "task": "one more" })).await;
    assert!(refused.refused().contains("limit of 4 running agents"));
    let started = run_held(&world, &full, &script, "tests").await;
    assert_eq!(started.code, Some(0), "{started:?}");
    command_child(&world, &full, "tests").await;
    let limits = full.list().await.done()["limits"].clone();
    assert_eq!(limits["childrenLeft"], 0, "{limits}");
    assert_eq!(limits["commandsLeft"], 3, "{limits}");
    assert_eq!(limits["commandsPerParent"], 4, "{limits}");

    // Every command slot taken: the parent still starts an agent, and the
    // agent limits, the host's eight among them, are as they were.
    let busy = world.session(OTHER, &folder, "full of commands").await;
    for name in ["c1", "c2", "c3", "c4"] {
        let started = run_held(&world, &busy, &script, name).await;
        assert_eq!(started.code, Some(0), "{started:?}");
        command_child(&world, &busy, name).await;
    }
    let before = busy.list().await.done()["limits"].clone();
    assert_eq!(before["commandsLeft"], 0, "{before}");
    assert_eq!(before["childrenLeft"], 4, "{before}");
    assert_eq!(before["startsLeft"], 16, "{before}");
    assert_eq!(before["hostLeft"], 4, "{before}");
    busy.start(json!({ "task": "work", "name": "agent-after" }))
        .await
        .done();
    let after = busy.list().await.done()["limits"].clone();
    assert_eq!(after["childrenLeft"], 3, "{after}");
    assert_eq!(after["startsLeft"], 15, "{after}");
    assert_eq!(after["hostLeft"], 3, "{after}");
    assert_eq!(after["commandsLeft"], 0, "{after}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_command_children_limit_is_read_afresh_from_the_settings_on_every_run() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("settings run");
    let script = command_script(&world);
    let parent = world.session(CLAUDE, &folder, "parent").await;
    let limit = |commands: u32| HostSettingsPatch {
        agent_commands_per_parent: Some(commands),
        ..HostSettingsPatch::default()
    };

    world.settings(limit(1)).await;
    let first = run_held(&world, &parent, &script, "first").await;
    assert_eq!(first.code, Some(0), "{first:?}");
    command_child(&world, &parent, "first").await;
    let refused = run_held(&world, &parent, &script, "second").await;
    assert!(
        refused
            .stderr
            .contains("The command-children limit of 1 per parent holds"),
        "{refused:?}"
    );

    // Raised: the next run goes through.
    world.settings(limit(2)).await;
    let second = run_held(&world, &parent, &script, "second").await;
    assert_eq!(second.code, Some(0), "{second:?}");
    command_child(&world, &parent, "second").await;
    let refused = run_held(&world, &parent, &script, "third").await;
    assert!(
        refused
            .stderr
            .contains("The command-children limit of 2 per parent holds"),
        "{refused:?}"
    );

    // Lowered under what runs: nothing ends and the next run is refused.
    world.settings(limit(1)).await;
    let refused = run_held(&world, &parent, &script, "third").await;
    assert!(
        refused.stderr.contains("limit of 1 per parent"),
        "{refused:?}"
    );
    let listed = parent.list().await.done();
    assert_eq!(listed["children"].as_array().map(Vec::len), Some(2));
    assert_eq!(listed["limits"]["commandsPerParent"], 1, "{listed}");
    assert_eq!(listed["limits"]["commandsLeft"], 0, "{listed}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_list_shows_a_command_child_with_its_command_and_how_many_command_children_are_left()
{
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("listing");
    let script = command_script(&world);
    let parent = world.session(CLAUDE, &folder, "parent").await;
    parent
        .start(json!({ "task": "work", "name": "reviewer-1", "backend": OTHER }))
        .await
        .done();
    let started = run_held(&world, &parent, &script, "tests").await;
    assert_eq!(started.code, Some(0), "{started:?}");
    command_child(&world, &parent, "tests").await;

    let listed = parent.list().await;
    let body = listed.done();
    let children = body["children"].as_array().expect("children");
    assert_eq!(children.len(), 2, "{body}");
    let agent = children
        .iter()
        .find(|child| child["name"] == "reviewer-1")
        .expect("the agent");
    let command = children
        .iter()
        .find(|child| child["name"] == "tests")
        .expect("the command child");
    // An agent child names its agent and no command; the command child its
    // command where the agent would be.
    assert_eq!(agent["command"], Value::Null, "{agent}");
    assert!(agent["agent"].is_string(), "{agent}");
    assert_eq!(command["agent"], Value::Null, "{command}");
    assert!(command.get("class").is_none(), "{command}");
    assert_eq!(command["backend"], "shell", "{command}");
    let line = command["command"].as_str().expect("a command");
    assert!(line.contains("emit lines.mjs") && line.contains("--hold"));
    assert_eq!(body["limits"]["commandsLeft"], 3, "{body}");
    assert_eq!(body["limits"]["commandsPerParent"], 4, "{body}");
    // An agent's slots do not count the command child.
    assert_eq!(body["limits"]["childrenLeft"], 3, "{body}");
    assert_eq!(body["limits"]["startsLeft"], 15, "{body}");

    // The text a model reads says it as well.
    let text = listed.text();
    assert!(
        text.contains(&format!("tests  command {line}")),
        "the command child's line: {text}"
    );
    assert!(text.contains("reviewer-1  agent "), "{text}");
    assert!(
        text.contains("3 of 4 command children running at once"),
        "{text}"
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// A session's own title
// ---------------------------------------------------------------------------

/// The family a session titles itself through.
const SESSIONS: &str = "floti-sessions";

#[tokio::test(flavor = "multi_thread")]
async fn a_session_titles_itself_by_its_tool_and_from_its_shell_and_reaches_no_other_session() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("titles");
    for backend in [CLAUDE, OTHER] {
        let alpha = world
            .session(backend, &folder, &format!("alpha {backend}"))
            .await;
        let beta = world
            .session(backend, &folder, &format!("beta {backend}"))
            .await;

        // Asked to keep a title, and allowed to set one without asking.
        let instructions = alpha.run.instructions.clone().unwrap_or_default();
        assert!(
            instructions.contains("session_title"),
            "{backend}: {instructions}"
        );
        let rules = [
            "tool(floti-sessions/session_title)",
            "command(floti session title *)",
        ];
        let allowed = alpha.run.allowed();
        for rule in rules {
            assert!(
                allowed.iter().any(|got| got == rule),
                "{backend}: {rule} in {allowed:?}"
            );
        }

        // The tool, on alpha's own token. An id among the arguments is not
        // read: which session is titled is the token's.
        let (url, token) = alpha.run.servers[SESSIONS].clone();
        let titled = called(
            &url,
            &token,
            "session_title",
            json!({ "title": "Agents page: edit and delete agents", "id": beta.id() }),
        )
        .await;
        assert!(!titled.failed, "{titled:?}");
        assert_eq!(
            titled.blocks,
            ["Titled this session: Agents page: edit and delete agents"]
        );
        assert_eq!(
            world.record(alpha.id()).await.title.as_deref(),
            Some("Agents page: edit and delete agents")
        );
        assert_eq!(world.record(beta.id()).await.title, None);

        // From beta's own shell, beta, its words unquoted.
        let ran = world
            .shell(&beta, "floti session title Fix the login form")
            .await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert!(
            ran.stdout
                .contains("Titled this session: Fix the login form"),
            "{ran:?}"
        );
        assert_eq!(
            world.record(beta.id()).await.title.as_deref(),
            Some("Fix the login form")
        );
        assert_eq!(
            world.record(alpha.id()).await.title.as_deref(),
            Some("Agents page: edit and delete agents")
        );

        // A title it cannot keep is refused, said, and changes nothing.
        let refused = world
            .shell(&beta, &format!("floti session title {}", "x".repeat(61)))
            .await;
        assert_eq!(refused.code, Some(1), "{refused:?}");
        assert!(refused.stderr.contains("at most 60"), "{refused:?}");
        assert!(!refused.stderr.contains(&token), "{refused:?}");
        assert_eq!(
            world.record(beta.id()).await.title.as_deref(),
            Some("Fix the login form")
        );
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// floti-sessions: sessions message each other
// ---------------------------------------------------------------------------

impl Agent {
    /// `sessions_send` on this session's own token.
    async fn peer(&self, arguments: Value) -> Called {
        let (url, token) = self.run.servers[SESSIONS].clone();
        called(&url, &token, "sessions_send", arguments).await
    }
}

/// The line a peer's message is typed under, then its text.
fn from_peer(sender: &Agent, text: &str) -> String {
    format!(
        "Message from {} (session {}), another agent session, not your user:\n\n{text}",
        sender.name(),
        sender.id()
    )
}

/// Prints, when its test fails, where each message sent to `to` stands and
/// what `to` has read, so that one never typed says what held it: a line a
/// person began and `to` never got the end of, or a turn that did not end.
struct SaysWhatWaits<'a> {
    world: &'a World,
    to: &'a Agent,
}

impl Drop for SaysWhatWaits<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        let messages = || -> rusqlite::Result<Vec<String>> {
            let db = rusqlite::Connection::open(self.world.dirs.data.join("floti.db"))?;
            let mut select = db.prepare(
                "SELECT id, text, at, delivered_at, dropped_at FROM agent_messages \
                 WHERE child_session_id = ?1 ORDER BY id",
            )?;
            select
                .query_map([self.to.record.id.cast_signed()], |row| {
                    Ok(format!(
                        "message {}: {:?}, sent {}, delivered {:?}, dropped {:?}",
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                })?
                .collect()
        };
        eprintln!("{} was sent: {:#?}", self.to.name(), messages());
        let conversation = self.to.record.conversation_id.as_deref();
        for run in self.world.runs_of(conversation.unwrap_or_default()) {
            eprintln!(
                "{} has read {:?}, pasted {:?}, and took as turns {:?}",
                self.to.name(),
                run.received,
                run.pastes,
                run.prompts
            );
        }
    }
}

impl World {
    /// Waits until `agent` has taken `text` as one turn.
    async fn took_whole(&self, agent: &Agent, text: &str) -> Run {
        eventually(&format!("{} to take {text:?}", agent.name()), async || {
            let run = self.reread(agent);
            run.prompts
                .iter()
                .any(|prompt| prompt.trim_end() == text)
                .then_some(run)
        })
        .await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_messages_one_it_did_not_start_never_over_a_persons_typing_and_never_its_child_or_parent()
 {
    let world = World::new();
    let host = world.host().await;
    let sender = world
        .session(CLAUDE, &world.project("peer sender"), "sender")
        .await;
    let recipient = world
        .session(OTHER, &world.project("peer recipient"), "recipient")
        .await;
    let _says = SaysWhatWaits {
        world: &world,
        to: &recipient,
    };
    eventually("the recipient to read its terminal", async || {
        world.reread(&recipient).listening.then_some(())
    })
    .await;

    // Allowed without asking, as a tool and as a command, each a rule of its
    // own.
    let allowed = sender.run.allowed();
    for rule in [
        "tool(floti-sessions/sessions_send)",
        "command(floti session send *)",
    ] {
        assert!(
            allowed.iter().any(|got| got == rule),
            "{rule} in {allowed:?}"
        );
    }

    // agents_send reaches only children, and says how to reach a peer.
    let refused = sender.send("recipient", "hello").await;
    assert!(
        refused.refused().contains("call sessions_send"),
        "{refused:?}"
    );

    // A person has half a line in the recipient's prompt: the message waits
    // behind their keys, and the sender is told so.
    let mut person = world.client().await;
    person.attach(1, recipient.id()).await;
    person.type_into(1, b"half a line").await;
    person
        .request::<SessionList>(&())
        .await
        .expect("the keys are in");
    let queued = sender
        .peer(json!({ "session": recipient.id(), "text": "first" }))
        .await;
    assert!(!queued.failed, "{queued:?}");
    assert!(
        queued.text().starts_with(&format!(
            "Queued for recipient (session {}), as message 1: a person has typed in recipient's terminal",
            recipient.id()
        )),
        "{queued:?}"
    );
    assert!(
        !world
            .reread(&recipient)
            .received
            .iter()
            .any(|line| line.contains("first")),
        "nothing is typed over a person"
    );

    // The person's line is a turn; once it ends the message is typed, and a
    // send that waits holds until its own is.
    person.type_into(1, b"\r").await;
    drop(person);
    let waited = sender
        .peer(json!({ "session": recipient.id(), "text": "second", "wait": true }))
        .await;
    assert!(!waited.failed, "{waited:?}");
    assert!(
        waited.text().starts_with(&format!(
            "Delivered to recipient (session {})",
            recipient.id()
        )),
        "{waited:?}"
    );
    world
        .took_whole(&recipient, &from_peer(&sender, "first"))
        .await;
    let run = world
        .took_whole(&recipient, &from_peer(&sender, "second"))
        .await;
    let order: Vec<&String> = run
        .prompts
        .iter()
        .filter(|prompt| {
            prompt.starts_with("Message from sender") || prompt.trim_end() == "half a line"
        })
        .collect();
    assert_eq!(order.len(), 3, "{:?}", run.prompts);
    assert_eq!(order[0].trim_end(), "half a line", "{:?}", run.prompts);
    assert_eq!(run.interrupts, 0, "a peer never interrupts");

    // From the recipient's shell, back to the sender.
    let ran = world
        .shell(
            &recipient,
            &format!("floti session send --wait {} back to you", sender.id()),
        )
        .await;
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("Delivered to sender"), "{ran:?}");
    world
        .took_whole(&sender, &from_peer(&recipient, "back to you"))
        .await;

    // Its own child and its parent are reached another way; neither is
    // typed into by sessions_send.
    sender
        .start(json!({ "task": "wait for me", "name": "kid", "backend": OTHER }))
        .await
        .done();
    let kid = world.child_of(&sender, "kid").await;
    let to_child = sender
        .peer(json!({ "session": kid.id(), "text": "hello kid" }))
        .await;
    assert!(
        to_child.refused().contains("agents_send, child \"kid\""),
        "{to_child:?}"
    );
    let to_parent = kid
        .peer(json!({ "session": sender.id(), "text": "hello parent" }))
        .await;
    assert!(
        to_parent.refused().contains("agents_report"),
        "{to_parent:?}"
    );

    // Anyone else may message the child; its parent hears no news of it.
    eventually("the child to read its terminal", async || {
        world.reread(&kid).listening.then_some(())
    })
    .await;
    let to_kid = recipient
        .peer(json!({ "session": kid.id(), "text": "from outside", "wait": true }))
        .await;
    assert!(!to_kid.failed, "{to_kid:?}");
    assert!(to_kid.text().starts_with("Delivered"), "{to_kid:?}");
    world
        .took_whole(&kid, &from_peer(&recipient, "from outside"))
        .await;
    let news: i64 = world
        .db()
        .query_row(
            "SELECT count(*) FROM agent_inbox WHERE child_session_id = ?1 AND event = 'delivered'",
            [i64::try_from(kid.id()).unwrap()],
            |row| row.get(0),
        )
        .expect("count the news");
    assert_eq!(news, 0, "a peer's message is no news for the parent");

    // An unknown number and the sender itself are refused.
    let unknown = sender
        .peer(json!({ "session": 999_999, "text": "anyone?" }))
        .await;
    assert!(
        unknown.refused().starts_with("No session 999999 is known"),
        "{unknown:?}"
    );
    let itself = sender
        .peer(json!({ "session": sender.id(), "text": "me" }))
        .await;
    assert!(itself.refused().contains("is this session"), "{itself:?}");

    // A session started while the session tools were off takes no messages.
    world
        .settings(HostSettingsPatch {
            session_mcp: Some(false),
            ..HostSettingsPatch::default()
        })
        .await;
    let untooled = world
        .session(CLAUDE, &world.project("peer untooled"), "untooled")
        .await;
    world
        .settings(HostSettingsPatch {
            session_mcp: Some(true),
            ..HostSettingsPatch::default()
        })
        .await;
    let off = sender
        .peer(json!({ "session": untooled.id(), "text": "hello" }))
        .await;
    assert!(off.refused().contains("off for it"), "{off:?}");

    // An ended session is refused, and nothing goes to another in its place.
    world.close(&recipient).await;
    eventually("the recipient's row to end", async || {
        (world.status(recipient.id()) != "running").then_some(())
    })
    .await;
    let ended = sender
        .peer(json!({ "session": recipient.id(), "text": "still there?" }))
        .await;
    assert!(ended.refused().contains("has ended"), "{ended:?}");
    for agent in [&sender, &kid, &untooled] {
        assert!(
            !world
                .reread(agent)
                .received
                .iter()
                .any(|line| line.contains("still there?")),
            "{} was sent what was refused",
            agent.name()
        );
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// floti-desktop: Floti's views, opened in the window attached
// ---------------------------------------------------------------------------

/// The family that opens Floti's views.
const DESKTOP: &str = "floti-desktop";

/// What the desktop's window declares on its own connection to a host.
const WINDOW: &[&str] = &["terminal", "files", "pluginPages", "desktop"];

/// The subscription a window hears desktop tool calls on.
const DESKTOP_CALLS: u64 = 41;

impl World {
    /// A window listening for desktop tool calls, as the desktop's is.
    async fn window(&self) -> TestClient {
        let mut window = TestClient::connect(&self.endpoint, WINDOW).await;
        window
            .subscribe_quietly(DESKTOP_CALLS, AgentDesktopCalls::NAME)
            .await;
        // Messages are handled in order: once this is answered, the
        // subscription is in.
        window
            .request::<SessionList>(&())
            .await
            .expect("the sessions are listed");
        window
    }

    /// Switches floti-desktop, as Settings > Agents > Session permissions does.
    async fn desktop_tools(&self, on: bool) {
        self.client()
            .await
            .request::<WriteSettings>(&HostSettingsPatch {
                desktop_mcp: Some(on),
                ..HostSettingsPatch::default()
            })
            .await
            .expect("the settings are written");
    }
}

/// `window` says it has `ids` on screen, its OS window in front or not.
async fn shows(window: &mut TestClient, ids: &[u64], active: bool) {
    window
        .request::<SessionFocus>(&SessionFocusRequest {
            ids: ids.to_vec(),
            active: Some(active),
        })
        .await
        .expect("the focus is taken");
}

/// The next desktop tool call `window` is sent.
async fn desktop_call(window: &mut TestClient) -> AgentDesktopToolCall {
    loop {
        match window.next(PATIENCE).await {
            Some(Message::Event(event)) if event.subscription == DESKTOP_CALLS => {
                return from_payload(&event.payload).expect("a desktop tool call");
            }
            Some(_) => {}
            None => panic!("no desktop tool call within {PATIENCE:?}"),
        }
    }
}

/// `window` answers `call` with the sentence `said`, as a window that opened
/// what it was asked to.
async fn opened(window: &mut TestClient, call: &AgentDesktopToolCall, said: &str) {
    let result = json!({
        "content": [
            { "type": "text", "text": said },
            { "type": "text", "text": json!({ "opened": true }).to_string() },
        ],
    });
    window
        .request::<AgentDesktopAnswer>(&AgentDesktopToolAnswer {
            call_id: call.call_id,
            outcome: AgentDesktopOutcome::Done {
                value: to_payload(&result).expect("encode a tool result"),
            },
        })
        .await
        .expect("the window's answer is taken");
}

/// What a desktop tool call asked the window to open.
fn asked(call: &AgentDesktopToolCall) -> DesktopOpen {
    from_payload(&call.arguments).expect("a desktop_open target")
}

fn same_path(a: &str, b: &Path) -> bool {
    resolved(Path::new(a)) == resolved(b)
}

#[tokio::test(flavor = "multi_thread")]
async fn desktop_open_goes_to_the_window_showing_the_callers_tab_with_its_path_resolved_from_its_folder()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("shown project");
    std::fs::create_dir_all(folder.join("src dir")).unwrap();
    std::fs::write(folder.join("src dir").join("notes.md"), "one\ntwo\nthree\n").unwrap();
    let mut showing = world.window().await;
    let mut in_front = world.window().await;
    let alpha = world.session(CLAUDE, &folder, "alpha").await;

    // Given the family, its tool allowed and its command too, each by name.
    assert!(
        alpha.run.servers.contains_key(DESKTOP),
        "{:?}",
        alpha.run.servers.keys()
    );
    let allowed = alpha.run.allowed();
    for rule in [
        "tool(floti-desktop/desktop_open)",
        "command(floti desktop open *)",
    ] {
        assert!(
            allowed.iter().any(|got| got == rule),
            "{rule} in {allowed:?}"
        );
    }
    assert!(
        !allowed
            .iter()
            .any(|got| got.contains("floti desktop:") || got == "command(floti desktop *)"),
        "{allowed:?}"
    );

    // One window shows alpha but is behind; the other is in front.
    shows(&mut showing, &[alpha.id()], false).await;
    shows(&mut in_front, &[], true).await;

    let (url, token) = alpha.run.servers[DESKTOP].clone();
    let calling = tokio::spawn({
        let (url, token) = (url.clone(), token.clone());
        async move {
            called(
                &url,
                &token,
                "desktop_open",
                json!({ "view": "file", "path": "src dir/notes.md", "line": 3 }),
            )
            .await
        }
    });
    let call = desktop_call(&mut showing).await;
    assert_eq!(call.session, alpha.id());
    assert_eq!(call.tool, "desktop_open");
    let DesktopOpen::File {
        root, path, line, ..
    } = asked(&call)
    else {
        panic!("a file: {call:?}")
    };
    assert!(same_path(&root, &folder), "{root}");
    assert!(
        same_path(&path, &folder.join("src dir").join("notes.md")),
        "{path}"
    );
    assert_eq!(line, Some(3));
    opened(
        &mut showing,
        &call,
        "Opened notes.md beside your session, at line 3.",
    )
    .await;
    let answer = calling.await.unwrap();
    assert_eq!(
        answer.text(),
        "Opened notes.md beside your session, at line 3."
    );

    // A folder that is not there: refused, and no window is asked. The next
    // call is the next either window hears.
    let gone = folder.join("gone");
    let refused = called(
        &url,
        &token,
        "desktop_open",
        json!({ "view": "folder", "path": text(&gone) }),
    )
    .await;
    assert!(
        refused.refused().contains("There is no folder at"),
        "{refused:?}"
    );
    let calling = tokio::spawn({
        let (url, token) = (url.clone(), token.clone());
        async move {
            called(
                &url,
                &token,
                "desktop_open",
                json!({ "view": "history", "search": "login" }),
            )
            .await
        }
    });
    let call = desktop_call(&mut showing).await;
    assert_eq!(
        asked(&call),
        DesktopOpen::History {
            search: "login".to_owned(),
            conversation: None,
        }
    );
    opened(&mut showing, &call, "Opened History searching for login.").await;
    assert!(!calling.await.unwrap().failed);

    // From alpha's own shell, a relative path from its folder, by the same
    // window; a refusal exits 1 naming the rule.
    let (ran, ()) = tokio::join!(
        world.shell(&alpha, "floti desktop open folder \"src dir\""),
        async {
            let call = desktop_call(&mut showing).await;
            let DesktopOpen::Folder { path, .. } = asked(&call) else {
                panic!("a folder: {call:?}")
            };
            assert!(same_path(&path, &folder.join("src dir")), "{path}");
            opened(&mut showing, &call, "Showed src dir in the Files view.").await;
        }
    );
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(
        ran.stdout.contains("Showed src dir in the Files view."),
        "{ran:?}"
    );
    let ran = world
        .shell(
            &alpha,
            &format!("floti desktop open folder \"{}\"", text(&gone)),
        )
        .await;
    assert_eq!(ran.code, Some(1), "{ran:?}");
    assert!(ran.stderr.contains("There is no folder at"), "{ran:?}");
    assert!(!ran.stderr.contains(&token), "{ran:?}");

    // Shown nowhere now: the window in front last takes the call.
    shows(&mut showing, &[], false).await;
    let calling = tokio::spawn(async move {
        called(
            &url,
            &token,
            "desktop_open",
            json!({ "view": "settings", "section": "agents" }),
        )
        .await
    });
    let call = desktop_call(&mut in_front).await;
    assert_eq!(
        asked(&call),
        DesktopOpen::Settings {
            section: Some("agents".to_owned())
        }
    );
    opened(
        &mut in_front,
        &call,
        "Opened Settings on Agents beside your session.",
    )
    .await;
    assert!(!calling.await.unwrap().failed);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn desktop_settings_and_desktop_set_reach_the_window_as_asked_from_the_agent_and_its_shell() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("settings project");
    let mut window = world.window().await;
    let alpha = world.session(CLAUDE, &folder, "alpha").await;

    // Both tools and both commands are allowed at launch, each by name.
    let allowed = alpha.run.allowed();
    for rule in [
        "tool(floti-desktop/desktop_settings)",
        "tool(floti-desktop/desktop_set)",
        "command(floti desktop settings *)",
        "command(floti desktop set *)",
    ] {
        assert!(
            allowed.iter().any(|got| got == rule),
            "{rule} in {allowed:?}"
        );
    }
    shows(&mut window, &[alpha.id()], true).await;

    // The window is asked with the caller and the arguments as they came,
    // and its answer is the tool's.
    let (url, token) = alpha.run.servers[DESKTOP].clone();
    let changes = json!({ "changes": { "sessionAgents": false } });
    let calling = tokio::spawn({
        let (url, token, changes) = (url.clone(), token.clone(), changes.clone());
        async move { called(&url, &token, "desktop_set", changes).await }
    });
    let call = desktop_call(&mut window).await;
    assert_eq!(call.session, alpha.id());
    assert_eq!(call.tool, "desktop_set");
    assert_eq!(
        from_payload::<serde_json::Value>(&call.arguments).unwrap(),
        changes
    );
    opened(&mut window, &call, "Sessions can start agents is now off.").await;
    assert_eq!(
        calling.await.unwrap().text(),
        "Sessions can start agents is now off."
    );

    // A call of the wrong shape never reaches the window.
    let refused = called(&url, &token, "desktop_set", json!({ "changes": {} })).await;
    assert!(
        refused.refused().contains("Say what to change"),
        "{refused:?}"
    );

    // From the shell: a value is read as JSON where it is JSON, and every
    // pair is one change of the same call.
    let (ran, ()) = tokio::join!(
        world.shell(
            &alpha,
            "floti desktop set sessionAgents false browserReach local"
        ),
        async {
            let call = desktop_call(&mut window).await;
            assert_eq!(call.tool, "desktop_set");
            assert_eq!(
                from_payload::<serde_json::Value>(&call.arguments).unwrap(),
                json!({ "changes": { "sessionAgents": false, "browserReach": "local" } })
            );
            opened(&mut window, &call, "Changed 2 settings.").await;
        }
    );
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("Changed 2 settings."), "{ran:?}");
    let (ran, ()) = tokio::join!(world.shell(&alpha, "floti desktop settings"), async {
        let call = desktop_call(&mut window).await;
        assert_eq!(call.tool, "desktop_settings");
        assert_eq!(
            from_payload::<serde_json::Value>(&call.arguments).unwrap(),
            json!({})
        );
        opened(&mut window, &call, "Floti's settings.").await;
    });
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("Floti's settings."), "{ran:?}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_changes_with_no_window_open_is_done_and_shown_by_the_next_that_opens() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("profiled project");
    let alpha = world.session(CLAUDE, &folder, "alpha").await;
    let save = |save: Value| alpha.sessions_tool("profiles", json!({ "save": save }));
    for saved in [
        save(json!({
            "name": "Night", "folder": ".", "mode": "plan",
            "pi": { "extensions": ["npm:pi-notes"], "tools": ["-bash"] }
        }))
        .await,
        save(json!({ "name": "Night", "prompt": "/recap", "pi": { "tools": ["+grep"] } })).await,
        alpha
            .sessions_tool("profiles", json!({ "delete": "Night" }))
            .await,
    ] {
        assert!(!saved.failed, "{:?}", saved.blocks);
    }
    let listed = alpha.sessions_tool("profiles", json!({})).await;
    assert!(!listed.blocks[0].contains("Night"), "{:?}", listed.blocks);

    let mut window = world.window().await;
    let told = told_to(&mut window, 3).await;
    assert_eq!(told["profileDeleted"]["profile"]["openingPrompt"], "/recap");
    assert_eq!(
        told["profileDeleted"]["profile"]["pi"],
        json!({ "extensions": ["npm:pi-notes"], "tools": ["+grep"], "models": [] })
    );
    assert!(told.contains_key("profileSaved"), "{told:?}");
    host.stop(HostStopReason::Stop).await;
}

/// The next `most` things `window` is told an agent did, by what each was.
async fn told_to(window: &mut TestClient, most: usize) -> BTreeMap<String, Value> {
    let mut told = BTreeMap::new();
    for _ in 0..most {
        let call = desktop_call(window).await;
        assert_eq!(call.tool, "agent_did");
        opened(window, &call, "Shown.").await;
        let did: Value = from_payload(&call.arguments).expect("what was done");
        let which = did["did"].as_str().expect("what it was").to_owned();
        told.insert(which, did);
    }
    told
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_renames_quiets_and_stops_a_session_it_did_not_start_and_the_user_is_told() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("shared project");
    let parent = world.session(CLAUDE, &folder, "parent").await;
    parent
        .start(json!({ "task": "/busy hold", "name": "worker", "backend": OTHER }))
        .await
        .done();
    let worker = world.child_of(&parent, "worker").await;
    world.until_busy(&worker).await;
    let other = world.session(CLAUDE, &folder, "other").await;
    let id = worker.id();
    for (tool, arguments, says) in [
        (
            "sessions_rename",
            json!({ "session": id, "name": "tests" }),
            "Renamed",
        ),
        (
            "session_level",
            json!({ "session": id, "level": "off" }),
            "): off.",
        ),
        (
            "session_stop",
            json!({ "session": id, "what": "turn" }),
            "Stopped the turn of tests",
        ),
        ("session_stop", json!({ "session": id }), "Ended tests"),
    ] {
        let done = other.sessions_tool(tool, arguments).await;
        assert!(!done.failed && done.text().contains(says), "{done:?}");
    }
    world.ended("the worker to end", &[id]).await;
    assert_eq!(world.reread(&worker).interrupts, 1);
    // Its parent hears who stopped it.
    let stopper = format!("other (session {})", other.id());
    eventually("the parent to hear who stopped its child", async || {
        let heard = parent.call("agents_wait", json!({})).await.done();
        heard["news"]
            .as_array()?
            .iter()
            .any(|news| news["event"] == "ended" && news.to_string().contains(&stopper))
            .then_some(())
    })
    .await;

    let mut window = world.window().await;
    let told = told_to(&mut window, 4).await;
    assert_eq!(told["renamedRunning"]["name"], "tests");
    assert_eq!(told["notifySet"]["level"], "off");
    assert_eq!(told["notifySet"]["before"], Value::Null);
    assert_eq!(told["turnStopped"]["session"], id);
    assert_eq!(told["ended"]["name"], "tests");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_adds_a_plugin_from_its_folder_and_removes_it_and_the_user_is_told() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("extended project");
    let plugin = folder.join("my plugin");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(
        plugin.join("floti-plugin.json"),
        json!({ "apiVersion": 2, "id": "mine", "name": "Mine" }).to_string(),
    )
    .unwrap();
    let mut window = world.window().await;
    let alpha = world.session(CLAUDE, &folder, "alpha").await;
    let (url, token) = alpha.run.servers[DESKTOP].clone();
    let plugins = async |arguments: Value| called(&url, &token, "desktop_plugin", arguments).await;

    let none = plugins(json!({ "add": "nothing here" })).await;
    assert!(
        none.failed && none.text().contains("not a folder"),
        "{none:?}"
    );
    let added = plugins(json!({ "add": "my plugin" })).await;
    assert!(
        !added.failed && added.text().contains("Added Mine."),
        "{added:?}"
    );
    let again = plugins(json!({ "add": "my plugin" })).await;
    assert!(again.text().contains("there already"), "{again:?}");
    let removed = plugins(json!({ "remove": "mine" })).await;
    assert!(
        !removed.failed && removed.text().contains("Removed Mine."),
        "{removed:?}"
    );
    let gone = plugins(json!({ "remove": "mine" })).await;
    assert!(gone.failed, "{gone:?}");
    assert!(plugin.join("floti-plugin.json").is_file());

    let told = told_to(&mut window, 2).await;
    assert_eq!(told["pluginAdded"]["name"], "Mine");
    assert_eq!(told["pluginRemoved"]["plugin"]["id"], "mine");
    assert_eq!(told["pluginRemoved"]["tools"], true);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_sees_and_changes_pis_configuration_and_the_user_is_told_and_can_undo_it() {
    let world = World::new();
    let pi = FakePi::install(&world.dirs);
    let host = world.host_with(vec![Arc::new(pi.backend())]).await;
    let folder = world.project("a project");
    let mut window = world.window().await;
    let alpha = world.session(CLAUDE, &folder, "alpha").await;
    let (url, token) = alpha.run.servers[DESKTOP].clone();
    let pi = async |arguments: Value| called(&url, &token, "desktop_pi", arguments).await;

    let saved = pi(json!({ "saveServer": {
        "name": "Lab", "baseUrl": "localhost:8000", "models": [{ "id": "demo" }]
    } }))
    .await;
    assert!(
        !saved.failed && saved.text().contains("Added the server Lab"),
        "{saved:?}"
    );
    let stands = pi(json!({})).await;
    assert!(
        stands.text().contains("Local servers: lab at"),
        "{stands:?}"
    );
    let written = pi(json!({ "saveServer": { "id": "lab", "key": "sk-secret-text" } })).await;
    assert!(
        written.failed && !written.text().contains("sk-secret-text"),
        "{written:?}"
    );
    for (source, listed) in [("npm:demo@1", "npm:demo@1"), ("npm:demo@2", "npm:demo@2")] {
        let installed = pi(json!({ "install": source })).await;
        assert!(!installed.failed, "{installed:?}");
        assert!(pi(json!({})).await.text().contains(listed));
    }
    let same = pi(json!({ "saveServer": { "id": "lab", "name": "Lab" } })).await;
    assert!(same.text().contains("so already"), "{same:?}");

    // The upgrade goes back to the version before it, and the install to none.
    let mut shown = Vec::new();
    for what in [
        "Added the server Lab",
        "Installed npm:demo@1",
        "Installed npm:demo@2",
    ] {
        let told = told_to(&mut window, 1).await;
        assert_eq!(told["piChanged"]["what"], what);
        shown.push(told);
    }
    let mut undone = Vec::new();
    for told in shown.iter().rev() {
        let undo = told["piChanged"]["undo"].as_u64().expect("its undo");
        let setup = window.request::<PiSetupUndo>(&PiUndo { undo }).await;
        let setup = setup.expect("it is undone");
        undone.push((setup.packages, setup.servers.len()));
    }
    let demo = vec!["npm:demo@1".to_owned()];
    assert_eq!(undone, [(demo, 1), (vec![], 1), (vec![], 0)]);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_an_agent_deleted_and_the_user_brought_back_is_the_one_its_sessions_are_restored_with()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("released project");
    let access = world.project("shared project");
    let overlay = world.project("tools project");
    let skill = overlay.join(".claude").join("skills").join("ship");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: ship\ndescription: Ships.\n---\n",
    )
    .unwrap();
    let alpha = world.session(CLAUDE, &folder, "alpha").await;
    let made = alpha
        .sessions_tool(
            "profiles",
            json!({ "save": {
                "name": "Release",
                "folder": ".",
                "model": "sonnet",
                "overlays": [text(&overlay)],
                "access": [text(&access)],
            } }),
        )
        .await;
    assert!(!made.failed, "{:?}", made.blocks);
    let id: i64 = world
        .db()
        .query_row("SELECT id FROM profiles", [], |row| row.get(0))
        .unwrap();
    let worker = from_profile(&world, CLAUDE, "worker", u64::try_from(id).unwrap()).await;
    world.say_on_record(&worker, "carry on").await;

    let mut window = world.window().await;
    shows(&mut window, &[alpha.id()], true).await;
    let (deleted, profile) = tokio::join!(
        alpha.sessions_tool("profiles", json!({ "delete": "Release" })),
        async {
            // What it saved with no window open is told first.
            let told = told_to(&mut window, 2).await;
            serde_json::from_value::<Profile>(told["profileDeleted"]["profile"].clone())
                .expect("the profile")
        }
    );
    assert!(!deleted.failed, "{:?}", deleted.blocks);
    // The toast's Undo.
    let back = window
        .request::<ProfileRestore>(&profile)
        .await
        .expect("the profile is restored");
    assert_eq!(back.profile, Some(profile), "{:?}", back.problems);
    drop(window);

    let host = world.next_host(host).await;
    let [again] = world.restored([&worker]).await;
    let argv = &again.run.argv;
    assert_eq!(value_of(argv, "--model"), Some("sonnet"), "{argv:?}");
    assert!(argv.contains(&text(&access)), "{argv:?}");
    assert!(value_of(argv, "--plugin-dir").is_some(), "{argv:?}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn desktop_tools_need_a_window_a_call_with_none_fails_at_once_and_one_that_leaves_fails_its_calls()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("windowless");

    // No window attached: no entry, no route, no command.
    let alone = world.session(CLAUDE, &folder, "alone").await;
    assert!(
        !alone.run.servers.contains_key(DESKTOP),
        "{:?}",
        alone.run.servers.keys()
    );
    assert!(
        !alone
            .run
            .allowed()
            .iter()
            .any(|rule| rule.contains("desktop"))
    );
    let (agents_url, token) = alone.run.servers[FAMILY].clone();
    let route = agents_url.replace("/mcp/agents", "/mcp/desktop");
    assert_eq!(
        rpc(&route, Some(&token), "tools/list", json!({}))
            .await
            .status,
        404
    );
    let ran = world.shell(&alone, "floti desktop open history").await;
    assert_eq!(ran.code, Some(1), "{ran:?}");
    assert!(ran.stderr.contains("FLOTI_AGENT_DESKTOP_URL"), "{ran:?}");

    // A window attaches: a later launch is given it.
    let mut window = world.window().await;
    let given = world.session(CLAUDE, &folder, "given").await;
    let (url, token) = given.run.servers[DESKTOP].clone();

    // The window leaves with a call waiting: it fails at once, saying why.
    let calling = tokio::spawn({
        let (url, token) = (url.clone(), token.clone());
        async move { called(&url, &token, "desktop_open", json!({ "view": "history" })).await }
    });
    let _call = desktop_call(&mut window).await;
    drop(window);
    let failed = calling.await.unwrap();
    assert!(
        failed.refused().contains("No window is attached"),
        "{failed:?}"
    );

    // Made with none attached: the same, at once.
    let failed = called(&url, &token, "desktop_open", json!({ "view": "history" })).await;
    assert!(
        failed.refused().contains("No window is attached"),
        "{failed:?}"
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn desktop_tools_switched_off_leave_later_launches_without_them_and_answer_running_ones_404()
{
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("switched");
    let _window = world.window().await;
    let before = world.session(CLAUDE, &folder, "before").await;
    let (url, token) = before.run.servers[DESKTOP].clone();
    assert_eq!(
        rpc(&url, Some(&token), "tools/list", json!({}))
            .await
            .status,
        200
    );

    world.desktop_tools(false).await;
    assert_eq!(
        rpc(&url, Some(&token), "tools/list", json!({}))
            .await
            .status,
        404
    );
    let after = world.session(CLAUDE, &folder, "after").await;
    assert!(
        !after.run.servers.contains_key(DESKTOP),
        "{:?}",
        after.run.servers.keys()
    );
    assert!(
        !after
            .run
            .allowed()
            .iter()
            .any(|rule| rule.contains("desktop"))
    );

    // On again: the route is back for the session that was given it.
    world.desktop_tools(true).await;
    assert_eq!(
        rpc(&url, Some(&token), "tools/list", json!({}))
            .await
            .status,
        200
    );
    host.stop(HostStopReason::Stop).await;
}

/// `window` answers `call` with the sentence `said` and `part` as its JSON.
async fn answer_with(
    window: &mut TestClient,
    call: &AgentDesktopToolCall,
    said: &str,
    part: Value,
) {
    let result = json!({
        "content": [
            { "type": "text", "text": said },
            { "type": "text", "text": part.to_string() },
        ],
    });
    window
        .request::<AgentDesktopAnswer>(&AgentDesktopToolAnswer {
            call_id: call.call_id,
            outcome: AgentDesktopOutcome::Done {
                value: to_payload(&result).expect("encode a tool result"),
            },
        })
        .await
        .expect("the window's answer is taken");
}

#[tokio::test(flavor = "multi_thread")]
async fn desktop_panels_and_desktop_arrange_reach_the_window_with_each_file_found() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("arranged project");
    std::fs::write(folder.join("plan.md"), "# Plan\n").unwrap();
    let mut window = world.window().await;
    let alpha = world.session(CLAUDE, &folder, "alpha").await;
    let allowed = alpha.run.allowed();
    for rule in [
        "tool(floti-desktop/desktop_panels)",
        "tool(floti-desktop/desktop_arrange)",
        "command(floti desktop panels *)",
        "command(floti desktop arrange *)",
    ] {
        assert!(
            allowed.iter().any(|got| got == rule),
            "{rule} in {allowed:?}"
        );
    }
    shows(&mut window, &[alpha.id()], true).await;

    // The file is named whole, with the folder it is read as part of; the
    // rest is the window's to judge, and its answer is the tool's.
    let (url, token) = alpha.run.servers[DESKTOP].clone();
    let calling = tokio::spawn({
        let (url, token) = (url.clone(), token.clone());
        let steps = json!([{ "do": "open", "file": "plan.md" }, { "do": "keep", "panel": "x" }]);
        async move { called(&url, &token, "desktop_arrange", json!({ "steps": steps })).await }
    });
    let call = desktop_call(&mut window).await;
    assert_eq!(
        (call.session, call.tool.as_str()),
        (alpha.id(), "desktop_arrange")
    );
    let asked = from_payload::<serde_json::Value>(&call.arguments).unwrap();
    let text = |name: &str| asked["steps"][0][name].as_str().expect("a path").to_owned();
    assert!(same_path(&text("file"), &folder.join("plan.md")), "{asked}");
    assert!(same_path(&text("root"), &folder), "{asked}");
    assert_eq!(asked["steps"][1], json!({ "do": "keep", "panel": "x" }));
    opened(&mut window, &call, "Done.").await;
    assert_eq!(calling.await.unwrap().text(), "Done.");

    // A file that is not there never reaches the window.
    let steps = json!([{ "do": "open", "file": "gone.md" }]);
    let refused = called(&url, &token, "desktop_arrange", json!({ "steps": steps })).await;
    assert!(
        refused.refused().contains("There is no file at"),
        "{refused:?}"
    );

    // The same from its shell.
    let (ran, ()) = tokio::join!(
        world.shell(&alpha, "floti desktop panels --session 4"),
        async {
            let call = desktop_call(&mut window).await;
            assert_eq!(call.tool, "desktop_panels");
            assert_eq!(
                from_payload::<serde_json::Value>(&call.arguments).unwrap(),
                json!({ "session": 4 })
            );
            opened(&mut window, &call, "On show: session 4.").await;
        }
    );
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("On show: session 4."), "{ran:?}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn desktop_status_and_desktop_log_answer_the_hosts_part_and_the_windows_and_never_the_sessions_token()
 {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("diagnosed project");
    let mut window = world.window().await;
    let alpha = world.session(CLAUDE, &folder, "alpha").await;
    let (url, token) = alpha.run.servers[DESKTOP].clone();

    // Both tools and both commands are allowed at launch, each by name.
    let allowed = alpha.run.allowed();
    for rule in [
        "tool(floti-desktop/desktop_status)",
        "tool(floti-desktop/desktop_log)",
        "command(floti desktop status *)",
        "command(floti desktop log *)",
    ] {
        assert!(
            allowed.iter().any(|got| got == rule),
            "{rule} in {allowed:?}"
        );
    }

    // The host's log, as a host that wrote a line it never should have would
    // leave it: the session's token, bare and as a bearer.
    std::fs::write(
        world.dirs.logs.join("host.log"),
        format!(
            "floti host started\nplugin trackr loaded\ngranted {token} to a launch\nsent Authorization: Bearer {token}\nlast plugin line\n"
        ),
    )
    .unwrap();
    let holds_no_token = |what: &str, said: &str| {
        assert!(!said.contains(&token), "{what} holds the token: {said}");
    };

    // desktop_status: the host's part, merged with the window's.
    let calling = tokio::spawn({
        let (url, token) = (url.clone(), token.clone());
        async move { called(&url, &token, "desktop_status", json!({})).await }
    });
    let call = desktop_call(&mut window).await;
    assert_eq!(call.tool, "desktop_status");
    assert_eq!(call.session, alpha.id());
    answer_with(
        &mut window,
        &call,
        "Floti desktop 9.9.9; main's log is x.",
        json!({ "desktop": { "version": "9.9.9" }, "hosts": [{ "id": "box", "state": "failed", "lastError": format!("Bearer {token}") }] }),
    )
    .await;
    let status = calling.await.unwrap();
    let text = status.text().to_owned();
    for said in [
        "Floti host ",
        "Agent tool families on: ",
        "floti-desktop",
        "Agents: sessions can start agents ",
        "Floti desktop 9.9.9",
    ] {
        assert!(text.contains(said), "{said} in {text}");
    }
    let part = status.done();
    assert_eq!(part["window"]["desktop"]["version"], "9.9.9");
    assert!(
        part["host"]["toolFamilies"]["address"].is_string(),
        "{part}"
    );
    holds_no_token("desktop_status", &text);
    holds_no_token("desktop_status's JSON", &part.to_string());

    // desktop_log: the host's lines holding the word, then main's.
    let calling = tokio::spawn({
        let (url, token) = (url.clone(), token.clone());
        async move {
            called(
                &url,
                &token,
                "desktop_log",
                json!({ "word": "PLUGIN", "lines": 5 }),
            )
            .await
        }
    });
    let call = desktop_call(&mut window).await;
    assert_eq!(call.tool, "desktop_log");
    assert_eq!(
        from_payload::<Value>(&call.arguments).unwrap(),
        json!({ "lines": 5, "word": "PLUGIN" })
    );
    answer_with(
        &mut window,
        &call,
        "main.log (m), its last 1 lines holding \"PLUGIN\":\nplugin page shown",
        json!({ "path": "m", "lines": ["plugin page shown"] }),
    )
    .await;
    let log = calling.await.unwrap();
    let part = log.done();
    assert_eq!(
        part["host"]["lines"],
        json!(["plugin trackr loaded", "last plugin line"])
    );
    assert_eq!(part["main"]["lines"], json!(["plugin page shown"]));
    holds_no_token("desktop_log", log.text());
    holds_no_token("desktop_log's JSON", &part.to_string());
    let everything = called(&url, &token, "desktop_log", json!({}));
    let (everything, ()) = tokio::join!(everything, async {
        let call = desktop_call(&mut window).await;
        answer_with(
            &mut window,
            &call,
            "main.log (m) has no lines.",
            json!({ "path": "m", "lines": [] }),
        )
        .await;
    });
    assert!(
        everything.text().contains("granted [hidden] to a launch"),
        "{everything:?}"
    );
    assert!(
        everything.text().contains("Bearer [hidden]"),
        "{everything:?}"
    );
    holds_no_token("desktop_log of every line", &format!("{everything:?}"));

    // From the shell: the same answers, and the token in neither.
    let (ran, ()) = tokio::join!(world.shell(&alpha, "floti desktop status"), async {
        let call = desktop_call(&mut window).await;
        assert_eq!(call.tool, "desktop_status");
        answer_with(
            &mut window,
            &call,
            "Floti desktop 9.9.9.",
            json!({ "desktop": { "version": "9.9.9" }, "hosts": [] }),
        )
        .await;
    });
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("Floti host "), "{ran:?}");
    assert!(ran.stdout.contains("Floti desktop 9.9.9."), "{ran:?}");
    holds_no_token("floti desktop status", &format!("{ran:?}"));
    let (ran, ()) = tokio::join!(
        world.shell(&alpha, "floti desktop log --lines 500"),
        async {
            let call = desktop_call(&mut window).await;
            assert_eq!(call.tool, "desktop_log");
            answer_with(
                &mut window,
                &call,
                "main.log (m) has no lines.",
                json!({ "path": "m", "lines": [] }),
            )
            .await;
        }
    );
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("floti host started"), "{ran:?}");
    holds_no_token("floti desktop log", &format!("{ran:?}"));

    // The window leaves: the host's part still answers, naming what only a
    // window can tell.
    drop(window);
    let alone = called(&url, &token, "desktop_status", json!({})).await;
    assert!(alone.text().contains("Floti host "), "{alone:?}");
    assert!(
        alone
            .text()
            .contains("Only a Floti window can tell the desktop's version"),
        "{alone:?}"
    );
    let part = alone.done();
    assert_eq!(part["window"], Value::Null);
    assert_eq!(part["needsWindow"].as_array().map(Vec::len), Some(3));
    holds_no_token("desktop_status with no window", &format!("{alone:?}"));
    let alone = called(&url, &token, "desktop_log", json!({ "word": "started" })).await;
    assert_eq!(alone.done()["host"]["lines"], json!(["floti host started"]));
    assert!(
        alone
            .text()
            .contains("Main's log is read through a Floti window: "),
        "{alone:?}"
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// The user's own sessions, started and brought back by an agent
// ---------------------------------------------------------------------------

impl Agent {
    /// A floti-sessions tool on this session's own token.
    async fn sessions_tool(&self, tool: &str, arguments: Value) -> Called {
        let (url, token) = self.run.servers[SESSIONS].clone();
        called(&url, &token, tool, arguments).await
    }
}

/// The number after "session number" in `text`.
fn session_number(text: &str) -> u64 {
    text.split("session number ")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .and_then(|digits| digits.parse().ok())
        .unwrap_or_else(|| panic!("no session number in {text}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_starts_and_resumes_sessions_of_the_users_own_in_no_wider_a_mode_than_its_own() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("own sessions");

    // A session of the user's that ran in bypass, titled itself and ended.
    let mut asked = request(&folder, "earlier", CLAUDE);
    asked.permission_mode = Some(PermissionMode::BypassPermissions);
    let earlier = world.session_as(asked).await;
    earlier
        .sessions_tool("session_title", json!({ "title": "Billing export" }))
        .await;
    world.say_on_record(&earlier, "what was said in it").await;
    world.close(&earlier).await;
    world.ended("the session to end", &[earlier.id()]).await;
    world.gone("its process to end", &[&earlier]).await;
    let mut client = world.client().await;
    client
        .request::<HistoryRefresh>(&())
        .await
        .expect("the history is read");
    drop(client);

    let mut asked = request(&folder, "asker", CLAUDE);
    asked.permission_mode = Some(PermissionMode::Plan);
    let asker = world.session_as(asked).await;

    // Found by its title.
    let found = asker
        .sessions_tool("sessions_history", json!({ "title": "billing" }))
        .await;
    assert!(found.text().contains("\"Billing export\""), "{found:?}");
    let conversation = earlier.record.conversation_id.clone().unwrap();
    assert!(!found.text().contains(&conversation), "{found:?}");
    let past = found
        .text()
        .split("past ")
        .find_map(|after| {
            let word = after.split_whitespace().next()?;
            (word.len() == 10 && word.chars().all(|c| c.is_ascii_hexdigit())).then_some(word)
        })
        .unwrap_or_else(|| panic!("no handle in {found:?}"));

    let resumed = asker
        .sessions_tool("sessions_resume", json!({ "past": past }))
        .await;
    assert!(!resumed.failed, "{resumed:?}");
    let resumed = session_number(resumed.text());
    let started = asker
        .start(json!({
            "task": "look into it", "standalone": true, "name": "own",
            "model": "opus", "effort": "high",
        }))
        .await
        .done();
    let started = started["session"].as_u64().expect("its session number");

    // Both are the user's: no parent, not the asker's children, and held to
    // the asker's mode.
    for id in [resumed, started] {
        let record = world.record(id).await;
        assert_eq!(record.parent_id, None, "{record:?}");
        assert_eq!(world.mode_of(id).as_deref(), Some("plan"));
    }
    assert!(asker.children().await.is_empty());
    let refused = asker.stop("own").await;
    assert!(refused.refused().contains("own"), "{refused:?}");
    let own = world.agent_of(world.record(started).await).await;
    assert_eq!(value_of(&own.run.argv, "--model"), Some("opus"));
    assert_eq!(value_of(&own.run.argv, "--effort"), Some("high"));
    assert_eq!(
        own.run.opening_prompt.as_deref(),
        Some(from_peer(&asker, "look into it").as_str())
    );
    assert_eq!(
        world.record(resumed).await.conversation_id.as_deref(),
        Some(conversation.as_str())
    );

    // Resumed already, it is named and not started again.
    let again = asker
        .sessions_tool("sessions_resume", json!({ "past": past }))
        .await;
    assert!(again.text().contains("runs already"), "{again:?}");
    assert_eq!(session_number(again.text()), resumed);

    // What does not go with a session of the user's own starts nothing, and
    // an effort there is not is refused.
    for (key, value) in [
        ("wait", json!(true)),
        ("outlive", json!(true)),
        ("effort", json!("enormous")),
    ] {
        let mut arguments = json!({ "task": "x", "standalone": true });
        arguments[key] = value;
        let refused = asker.start(arguments).await;
        assert!(refused.refused().contains(key), "{refused:?}");
    }

    // Both run on when the asker ends.
    world.close(&asker).await;
    world.ended("the asker to end", &[asker.id()]).await;
    for id in [resumed, started] {
        assert_eq!(world.status(id), "running");
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resumed_session_nobody_titled_is_called_to_agents_what_the_user_sees() {
    const SAID: &str = "delete the staging database";
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("resumed work");
    let earlier = world.session(CLAUDE, &folder, "earlier").await;
    world.say_on_record(&earlier, SAID).await;
    let conversation = earlier.record.conversation_id.clone().unwrap();
    let asker = world
        .session(CLAUDE, &world.project("asking"), "asker")
        .await;
    let mut ending = earlier;
    // Resumed by an agent, then by the user.
    for by_agent in [true, false] {
        world.close(&ending).await;
        world.ended("the session to end", &[ending.id()]).await;
        world.gone("its process to end", &[&ending]).await;
        let mut client = world.client().await;
        client
            .request::<HistoryRefresh>(&())
            .await
            .expect("the history is read");
        let resumed = if by_agent {
            let found = asker
                .sessions_tool("sessions_history", json!({ "folder": "resumed work" }))
                .await;
            assert!(found.text().contains(SAID), "{found:?}");
            let past = past_handle(found.text());
            let resumed = asker
                .sessions_tool("sessions_resume", json!({ "past": past }))
                .await;
            assert!(!resumed.failed, "{resumed:?}");
            session_number(resumed.text())
        } else {
            client
                .request::<HistoryResume>(&ResumeSessionRequest {
                    session_id: conversation.clone(),
                    agent: None,
                    session: None,
                    cols: 80,
                    rows: 24,
                })
                .await
                .expect("the conversation resumes")
                .session
                .id
        };
        drop(client);
        let record = world.record(resumed).await;
        assert_eq!(record.name, SAID, "the user's own window");

        let listed = eventually("the resumed session to be listed", async || {
            let listed = asker.sessions_tool("sessions_list", json!({})).await;
            listed
                .text()
                .contains(&format!("session number {resumed}"))
                .then_some(listed)
        })
        .await;
        let sent = asker
            .peer(json!({ "session": resumed, "text": "hello" }))
            .await;
        for answer in [&listed, &sent] {
            assert!(answer.text().contains(SAID), "{answer:?}");
        }
        ending = world.agent_of(record).await;
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn anothers_child_is_read_by_any_session_and_from_the_archive_once_its_record_is_gone() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("read work");
    let parent = world.session(CLAUDE, &folder, "parent").await;
    let child = world
        .ended_child(
            &parent,
            json!({ "task": "look", "name": "kid", "backend": CLAUDE }),
        )
        .await;
    let reader = world.session(CLAUDE, &folder, "reader").await;
    let read = reader
        .sessions_tool("session_read", json!({ "session": child.id() }))
        .await;
    assert!(read.text().contains("remember this"), "{read:?}");
    let ran = world
        .shell(&reader, &format!("floti session read {}", child.id()))
        .await;
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert!(ran.stdout.contains("remember this"), "{ran:?}");

    let mut client = world.client().await;
    client
        .request::<HistoryRefresh>(&())
        .await
        .expect("the history is read");
    drop(client);
    let found = reader
        .sessions_tool("sessions_history", json!({ "search": "remember this" }))
        .await;
    assert!(
        found.text().contains("another session's agent"),
        "{found:?}"
    );
    let past = past_handle(found.text());

    let conversation = child.record.conversation_id.clone().unwrap();
    for project in std::fs::read_dir(world.claude.join("projects")).unwrap() {
        let record = project
            .unwrap()
            .path()
            .join(format!("{conversation}.jsonl"));
        if record.exists() {
            std::fs::remove_file(record).unwrap();
        }
    }
    for of in [json!({ "past": past }), json!({ "session": child.id() })] {
        let read = reader.sessions_tool("session_read", of).await;
        assert!(!read.failed, "{read:?}");
        assert!(read.text().contains("archive kept"), "{read:?}");
        assert!(read.text().contains("remember this"), "{read:?}");
    }
    host.stop(HostStopReason::Stop).await;
}

/// The handle of the first past session in `text`.
fn past_handle(text: &str) -> &str {
    text.split("past ")
        .find_map(|after| {
            let word = after.split_whitespace().next()?;
            (word.len() == 10 && word.chars().all(|c| c.is_ascii_hexdigit())).then_some(word)
        })
        .unwrap_or_else(|| panic!("no handle in {text}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_limits_of_an_agents_starts_hold_the_sessions_it_starts_and_resumes_for_the_user() {
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("limited");
    let earlier = world.session(CLAUDE, &folder, "earlier").await;
    world.say_on_record(&earlier, "hello").await;
    world.close(&earlier).await;
    world.ended("the session to end", &[earlier.id()]).await;
    world.gone("its process to end", &[&earlier]).await;
    let mut client = world.client().await;
    client
        .request::<HistoryRefresh>(&())
        .await
        .expect("the history is read");
    drop(client);
    let asker = world.session(CLAUDE, &folder, "asker").await;
    let found = asker.sessions_tool("sessions_history", json!({})).await;
    let past = past_handle(found.text()).to_owned();
    let own = asker
        .start(json!({ "task": "x", "standalone": true, "name": "own" }))
        .await
        .done();
    let own = own["session"].as_u64().expect("its session number");

    // An agent that may start none of its own starts and resumes none for the
    // user.
    asker
        .start(json!({ "task": "work", "name": "worker" }))
        .await
        .done();
    let worker = world.child_of(&asker, "worker").await;
    for held in [
        worker
            .start(json!({ "task": "y", "standalone": true }))
            .await,
        worker
            .sessions_tool("sessions_resume", json!({ "past": past }))
            .await,
    ] {
        assert!(held.refused().contains("without can_start"), "{held:?}");
    }
    asker.stop("worker").await.done();
    world.ended("the worker to stop", &[worker.id()]).await;

    // Neither way is another start let through, and each says what holds it.
    let refused = async |says: &[&str]| {
        let started = asker
            .start(json!({ "task": "y", "standalone": true }))
            .await;
        let resumed = asker
            .sessions_tool("sessions_resume", json!({ "past": past }))
            .await;
        for refused in [started, resumed] {
            for says in says {
                assert!(refused.refused().contains(says), "{refused:?}");
            }
        }
    };
    world
        .settings(HostSettingsPatch {
            agent_starts_per_parent: Some(1),
            ..HostSettingsPatch::default()
        })
        .await;
    refused(&["limit of 1 starts per parent", &format!("session {own}")]).await;
    world
        .settings(HostSettingsPatch {
            agent_starts_per_parent: Some(20),
            agent_sessions_per_host: Some(1),
            ..HostSettingsPatch::default()
        })
        .await;
    refused(&["limit of 1 agent sessions running on this host"]).await;

    // With the tools that start agents off, a past session is still resumed.
    world
        .settings(HostSettingsPatch {
            session_agents: Some(false),
            agent_sessions_per_host: Some(8),
            ..HostSettingsPatch::default()
        })
        .await;
    let resumed = asker
        .sessions_tool("sessions_resume", json!({ "past": past }))
        .await;
    assert!(!resumed.failed, "{resumed:?}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parent_takes_back_a_queued_message_stops_a_turn_with_nothing_said_and_renames_its_child()
{
    let world = World::new();
    let host = world.host().await;
    let folder = world.project("steering");
    let parent = world.session(CLAUDE, &folder, "parent").await;
    parent
        .start(json!({ "task": "/busy hold", "name": "worker", "backend": OTHER }))
        .await
        .done();
    let worker = world.child_of(&parent, "worker").await;
    world.until_busy(&worker).await;

    let queued = parent.send("worker", "never mind this").await.done();
    let message = queued["message"].as_i64().expect("its number");
    let taken = parent
        .call(
            "agents_send",
            json!({ "child": "worker", "cancel": message }),
        )
        .await;
    assert_eq!(taken.done()["cancelled"], message, "{taken:?}");

    let renamed = parent
        .call(
            "agents_rename",
            json!({ "child": "worker", "name": "tests" }),
        )
        .await;
    assert_eq!(renamed.done()["name"], "tests", "{renamed:?}");
    assert_eq!(parent.children().await, ["tests"]);
    assert_eq!(world.record(worker.id()).await.name, "tests");

    // By its new name: the turn ends, and the next text is taken with the
    // one taken back never typed.
    let stopped = parent
        .call(
            "agents_send",
            json!({ "child": "tests", "interrupt": true }),
        )
        .await;
    assert_eq!(stopped.done()["interrupted"], true, "{stopped:?}");
    parent.send("tests", "now this").await.done();
    let run = world.took_whole(&worker, "now this").await;
    assert_eq!(run.interrupts, 1, "{run:?}");
    assert!(
        !run.received.iter().any(|line| line.contains("never mind")),
        "{:?}",
        run.received
    );
    let old = parent.send("worker", "x").await;
    assert!(old.refused().contains("worker"), "{old:?}");

    // One that was given to it says so.
    let given = run
        .prompts
        .iter()
        .any(|prompt| prompt.trim_end() == "now this");
    assert!(given, "{run:?}");
    let sent = message + 1;
    let late = parent
        .call("agents_send", json!({ "child": "tests", "cancel": sent }))
        .await;
    assert!(
        late.refused().contains("was delivered to tests already"),
        "{late:?}"
    );

    // Once a person has typed there, no stop key is pressed over them. The turn
    // they type in is held: the end of one would spend what they typed.
    world.give_a_held_turn(&parent, &worker, "tests").await;
    world.until_busy(&worker).await;
    let mut person = world.client().await;
    person.attach(1, worker.id()).await;
    person.type_into(1, b"half a line").await;
    person
        .request::<SessionList>(&())
        .await
        .expect("the keys are in");
    let held = parent
        .call(
            "agents_send",
            json!({ "child": "tests", "interrupt": true }),
        )
        .await;
    assert!(
        held.refused()
            .contains("a person has typed in tests's terminal"),
        "{held:?}"
    );
    assert_eq!(world.reread(&worker).interrupts, 1);
    host.stop(HostStopReason::Stop).await;
}
