//! Launch and live sessions, and plain terminals, as a client of the host
//! sees them: every launch path through the agent backends, closing with a
//! confirmation, renaming, plain terminals, and the activity and overview
//! read from each backend's own records. Driven against the fake `claude`
//! (`test/fake-agents/claude-code.mjs`) and the fake agent, never a real
//! agent.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use floti_host::agent::AgentBackend;
use floti_host::agent::claude_code::ClaudeCodeSettings;
use floti_host::agent::launch_folder::{HookState, REPORT_FILE, read_report, read_status};
use floti_host::fake_agent;
use floti_host::keeper::TEST_KEEPER_LINK_VERSION;
use floti_host::platform::launcher::{self, ProgramLauncher};
use floti_host::platform::process_tree::{Native as NativeTree, ProcessTree};
use floti_host::platform::socket::Endpoint;
use floti_host::server::{HostConfig, HostRun};
use floti_host::session::{ReportState, Screen, TermSize};
use floti_host::testkit::pictures::png;
use floti_host::testkit::{
    FAKE_AGENT_LOG_VAR, FakeAgent, FakeAntigravity, FakeCodex, OtherAgent, OtherAgentBackend,
    PATIENCE, RunningHost, TestClient, TestDirs, eventually, floti_exe,
};
use floti_protocol::channel::EventChannel;
use floti_protocol::channel::from_payload;
use floti_protocol::channels::common::{EndedBy, PermissionMode, SessionRecord, SessionStatus};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{
    BackgroundSession, BackgroundSessionRequest, ClientMessage, ClientMessageState,
    CloseSessionRequest, EffortLevel, EnqueueMessageRequest, HistoryResume, HostSessionKey,
    LaunchProfileRequest, LaunchSessionRequest, LiveSession, MessageWait, OpenBackgroundRequest,
    ProfileLaunch, PtermClose, PtermCloseRequest, PtermOpen, PtermOpenRequest, PtermResize,
    PtermResizeRequest, PtermShells, PtermStreamOpen, RenameSessionRequest, ResumeSessionRequest,
    SessionActivity, SessionActivityState, SessionClose, SessionConfirmAnswer, SessionConfirmKind,
    SessionConfirmRequest, SessionConfirmed, SessionCrashed, SessionEnqueue, SessionExit,
    SessionFocus, SessionFocusRequest, SessionLaunch, SessionList, SessionMessages, SessionNotify,
    SessionOpenBackground, SessionPicture, SessionPictureRequest, SessionRename, SessionResize,
    SessionResizeRequest, SessionStart, SessionStopBackground, SessionsOverview,
    StartSessionRequest, TerminalFollow,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, ReadSetupStatus, WriteSettings};
use floti_protocol::message::{StreamClose, TerminalFillKind, TerminalPosition};
use floti_protocol::{BackendId, Bytes, Knowable, Message};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const TERMINAL: &[&str] = &["terminal"];

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// A host whose one backend is the fake agent.
fn fake_config(
    dirs: &TestDirs,
    endpoint: &Endpoint,
    agent: &FakeAgent,
    args: &[&str],
) -> HostConfig {
    HostConfig {
        run: Default::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(agent.backend(args.iter().copied())) as Arc<dyn AgentBackend>],
        // The shell a plain terminal opens: `%COMSPEC%` where it is set,
        // which is Windows, and otherwise this, rather than the user's own
        // shell and whatever its start-up files do.
        inherited_env: std::env::vars_os()
            .filter(|(key, _)| key != "SHELL")
            .chain([(OsString::from("SHELL"), OsString::from("/bin/sh"))])
            .collect(),
    }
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

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Today's backends, the shell first and then Claude Code, whose `claude`
/// is the fake keeping its records in `claude_config`.
fn todays_backends(dirs: &TestDirs, endpoint: &Endpoint, claude_config: &Path) -> HostConfig {
    let claude = ClaudeCodeSettings {
        search_first: Vec::new(),
        program: floti_host::testkit::node().into(),
        leading_args: vec![fake_claude().into_os_string()],
        config_dir: claude_config.to_path_buf(),
        pass_config_dir: true,
        sign_in_var: None,
    };
    HostConfig {
        run: Default::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends: floti_host::server::backends(&dirs.user_env(), Some(claude)),
        inherited_env: std::env::vars_os().collect(),
    }
}

/// A Claude Code world: a host on today's backends over a fake `claude`.
struct ClaudeWorld {
    dirs: TestDirs,
    endpoint: Endpoint,
    config: PathBuf,
}

impl ClaudeWorld {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let endpoint = dirs.endpoint();
        let config = resolved(&dirs.folder("claude config"));
        Self {
            dirs,
            endpoint,
            config,
        }
    }

    fn host(&self) -> RunningHost {
        RunningHost::start(todays_backends(&self.dirs, &self.endpoint, &self.config))
    }

    async fn client(&self) -> TestClient {
        TestClient::connect(&self.endpoint, TERMINAL).await
    }

    fn folder(&self, name: &str) -> PathBuf {
        resolved(&self.dirs.folder(name))
    }

    /// The host's database, as a test writes fixtures into it.
    fn db(&self) -> rusqlite::Connection {
        let db =
            rusqlite::Connection::open(self.dirs.data.join("floti.db")).expect("open floti.db");
        db.busy_timeout(PATIENCE)
            .expect("wait for the host's writes");
        db
    }

    /// A saved profile, as the profiles editor writes one.
    fn profile(&self, profile: &ProfileRow<'_>) -> u64 {
        // A model and an effort are each kept under the backend they are for:
        // this world's sessions run on Claude Code.
        let keyed = |value: Option<&str>| {
            json!(
                value
                    .map(|value| (BackendId::CLAUDE_CODE, value))
                    .into_iter()
                    .collect::<std::collections::BTreeMap<_, _>>()
            )
            .to_string()
        };
        let db = self.db();
        db.execute(
            "INSERT INTO profiles (name, root, overlays, access, models, efforts, permission_mode, agent, opening_prompt) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                profile.name,
                text(profile.root),
                json!(profile.overlays.iter().map(|p| text(p)).collect::<Vec<_>>()).to_string(),
                json!(profile.access.iter().map(|p| text(p)).collect::<Vec<_>>()).to_string(),
                keyed(profile.model),
                keyed(profile.effort),
                profile.permission_mode,
                profile.agent,
                profile.opening_prompt,
            ],
        )
        .expect("insert a profile");
        u64::try_from(db.last_insert_rowid()).unwrap()
    }

    /// Where the CLI keeps `conversation`'s transcript.
    fn transcript(&self, conversation: &str) -> PathBuf {
        self.config
            .join("projects")
            .join("indexed")
            .join(format!("{conversation}.jsonl"))
    }

    /// A conversation the CLI had in `project`, as its prompt in the prompt
    /// record and its transcript, for the history index to take in, as the
    /// CLI leaves them. Rows written straight into the index would be
    /// dropped by its next pass, which builds them from what the CLI keeps.
    fn history(&self, conversation: &str, project: &Path) {
        let file = self.transcript(conversation);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let row = json!({
            "type": "user",
            "uuid": format!("{conversation}-1"),
            "sessionId": conversation,
            "cwd": text(project),
            "timestamp": "2026-10-01T10:00:00.000Z",
            "message": { "role": "user", "content": "fix the export" },
        });
        std::fs::write(&file, format!("{row}\n")).unwrap();
        let prompt = json!({
            "display": "fix the export",
            "pastedContents": {},
            "timestamp": 1_790_848_800_000_u64,
            "project": text(project),
            "sessionId": conversation,
        });
        let record = self.config.join("history.jsonl");
        let mut prompts = std::fs::read_to_string(&record).unwrap_or_default();
        prompts.push_str(&format!("{prompt}\n"));
        std::fs::write(&record, prompts).unwrap();
    }

    /// Waits until the history index holds `conversation`.
    async fn indexed(&self, conversation: &str) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let found: Option<String> = self
                .db()
                .query_row(
                    "SELECT session_id FROM history_sessions WHERE session_id = ?1",
                    [conversation],
                    |row| row.get(0),
                )
                .ok();
            if found.is_some() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{conversation} was never indexed"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Every run the fake `claude` logged.
    fn runs(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.config.join("fake-agent")) else {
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

    /// The fake `claude`'s run whose arguments `matches`, waiting for it.
    fn run(&self, matches: impl Fn(&[String]) -> bool) -> Value {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(run) = self.runs().into_iter().find(|run| matches(&argv_of(run))) {
                return run;
            }
            assert!(
                Instant::now() < deadline,
                "the fake claude logged no such run: {:?}",
                self.runs()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The run in `folder`, waiting for it.
    fn run_in(&self, folder: &Path) -> Value {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(run) = self
                .runs()
                .into_iter()
                .find(|run| run_folder(run) == folder)
            {
                return run;
            }
            assert!(Instant::now() < deadline, "no run in {}", folder.display());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

struct ProfileRow<'a> {
    name: &'a str,
    root: &'a Path,
    overlays: &'a [PathBuf],
    access: &'a [PathBuf],
    model: Option<&'a str>,
    effort: Option<&'a str>,
    permission_mode: Option<&'a str>,
    agent: Option<&'a str>,
    opening_prompt: Option<&'a str>,
}

impl<'a> ProfileRow<'a> {
    fn at(name: &'a str, root: &'a Path) -> Self {
        Self {
            name,
            root,
            overlays: &[],
            access: &[],
            model: None,
            effort: None,
            permission_mode: None,
            agent: None,
            opening_prompt: None,
        }
    }
}

fn argv_of(run: &Value) -> Vec<String> {
    run["argv"]
        .as_array()
        .map(|args| {
            args.iter()
                .filter_map(|arg| arg.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn run_folder(run: &Value) -> PathBuf {
    resolved(Path::new(run["cwd"].as_str().unwrap_or_default()))
}

/// The value after `flag` in `argv`.
fn flag<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    argv.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_str())
}

fn has(argv: &[String], arg: &str) -> bool {
    argv.iter().any(|a| a == arg)
}

/// A workspace in Claude's shape, with a skill to compose.
fn claude_shaped_workspace(root: &Path) {
    let skill = root.join(".claude").join("skills").join("think");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\ndescription: think it through\n---\nthink",
    )
    .unwrap();
}

fn launch_request(folder: &Path) -> LaunchSessionRequest {
    LaunchSessionRequest {
        cwd: text(folder),
        project_path: None,
        name: None,
        profile_id: None,
        permission_mode: None,
        resume: None,
        backend: Some(BackendId::claude_code()),
        agent: None,
        chosen: None,
        cols: 80,
        rows: 24,
    }
}

fn start_request(folder: &Path) -> StartSessionRequest {
    StartSessionRequest {
        cwd: text(folder),
        cols: 80,
        rows: 24,
        ..StartSessionRequest::default()
    }
}

/// The next event or snapshot on `subscription` that `wanted` accepts.
async fn next_on<T: DeserializeOwned + std::fmt::Debug>(
    client: &mut TestClient,
    subscription: u64,
    wanted: impl Fn(&T) -> bool,
) -> T {
    let deadline = Instant::now() + PATIENCE;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let payload = match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == subscription => event.payload,
            Some(Message::Snapshot(snapshot)) if snapshot.subscription == subscription => {
                snapshot.state
            }
            Some(_) => continue,
            None => panic!("nothing wanted on subscription {subscription}; saw {seen:#?}"),
        };
        let value: T = from_payload(&payload).expect("decode a publication");
        if wanted(&value) {
            return value;
        }
        seen.push(value);
    }
}

/// Waits until every process in `pids` has ended.
async fn assert_all_end(pids: &[u32]) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let alive: Vec<u32> = pids
            .iter()
            .copied()
            .filter(|pid| NativeTree.is_alive(*pid) != Knowable::Known(false))
            .collect();
        if alive.is_empty() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "processes still running after {PATIENCE:?}: {alive:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The fake agent's run in `folder` and every child it started.
fn tree_in(agent: &FakeAgent, folder: &Path) -> Vec<u32> {
    let deadline = Instant::now() + PATIENCE;
    let real = resolved(folder);
    // The run that started a child, never the child: the fake agent runs
    // its children itself, and each records itself in the same folder.
    loop {
        if let Some(run) = agent.records().into_iter().find(|record| {
            (Path::new(&record.cwd) == folder || Path::new(&record.cwd) == real)
                && !record.children.is_empty()
        }) {
            return std::iter::once(run.pid).chain(run.children).collect();
        }
        assert!(
            Instant::now() < deadline,
            "no run in {} started a child",
            folder.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn listed_ids(sessions: &[SessionRecord]) -> Vec<u64> {
    sessions.iter().map(|session| session.id).collect()
}

// ---------------------------------------------------------------------------
// Starting a session
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_start_carries_the_whole_composition_to_the_agent_in_the_requested_folder() {
    let world = ClaudeWorld::new();
    let host = world.host();
    let mut client = world.client().await;
    let project = world.folder("work/cloud sync");
    let workspace = world.folder("workspace");
    claude_shaped_workspace(&workspace);
    let access = world.folder("repos/a");
    let profile_access = world.folder("repos/b");
    let elsewhere = world.folder("the profile's root");
    let profile = world.profile(&ProfileRow {
        model: Some("sonnet"),
        agent: Some("planner"),
        access: std::slice::from_ref(&profile_access),
        opening_prompt: Some("the profile's prompt"),
        ..ProfileRow::at("Cloud", &elsewhere)
    });

    let started = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::claude_code()),
            name: Some("cloud".into()),
            project_path: Some(text(&project)),
            profile_id: Some(profile),
            overlays: Some(vec![text(&workspace)]),
            extra_folders: Some(vec![text(&access)]),
            model: Some("opus".into()),
            effort: Some(EffortLevel::new("high")),
            permission_mode: Some(PermissionMode::Plan),
            opening_prompt: Some("review this".into()),
            ..start_request(&project)
        })
        .await
        .expect("start a composed session");
    assert_eq!(started.backend, BackendId::claude_code());
    assert_eq!(Path::new(&started.cwd), project);

    let run = world.run_in(&project);
    let argv = argv_of(&run);
    // Each choice the request makes replaces the profile's; one it leaves
    // keeps the profile's. The folder is the request's, never the root.
    assert_eq!(flag(&argv, "--model"), Some("opus"), "{argv:?}");
    assert_eq!(flag(&argv, "--effort"), Some("high"), "{argv:?}");
    assert_eq!(flag(&argv, "--agent"), Some("planner"), "{argv:?}");
    assert_eq!(flag(&argv, "--permission-mode"), Some("plan"), "{argv:?}");
    assert_eq!(flag(&argv, "-n"), Some("cloud"), "{argv:?}");
    assert!(has(&argv, &text(&access)), "{argv:?}");
    assert!(!has(&argv, &text(&profile_access)), "{argv:?}");
    assert!(
        has(&argv, "--plugin-dir"),
        "the overlay is composed: {argv:?}"
    );
    assert_eq!(run["openingPrompt"], "review this", "{run}");
    assert_eq!(
        run["sessionId"].as_str(),
        started.conversation_id.as_deref()
    );

    // The row records where it came from.
    let (profile_id, mode, project_path): (Option<i64>, Option<String>, Option<String>) = world
        .db()
        .query_row(
            "SELECT profile_id, permission_mode, project_path FROM sessions WHERE id = ?1",
            [i64::try_from(started.id).unwrap()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(profile_id, Some(i64::try_from(profile).unwrap()));
    assert_eq!(mode.as_deref(), Some("plan"));
    assert_eq!(project_path, Some(text(&project)));
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_in_a_folder_that_is_not_there_is_refused_in_a_sentence() {
    let world = ClaudeWorld::new();
    let host = world.host();
    let mut client = world.client().await;
    let gone = world.folder("somewhere").join("not here");
    let refused = client
        .request::<SessionStart>(&start_request(&gone))
        .await
        .expect_err("no folder, no session");
    assert!(refused.message.contains("is not a folder"), "{refused:?}");
    assert_eq!(client.request::<SessionList>(&()).await.unwrap(), vec![]);
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// The host's order for a launch that names no backend
// ---------------------------------------------------------------------------

/// Claude Code (installed: its `claude` is the fake, run by Node), then the
/// other fake agent, which has no executable to find and so always runs,
/// then the shell; the other agent is the host's default agent CLI.
async fn other_agent_default(world: &ClaudeWorld) -> (RunningHost, TestClient, BackendId) {
    let other = OtherAgent::new(&world.dirs);
    let mut config = todays_backends(&world.dirs, &world.endpoint, &world.config);
    config
        .backends
        .insert(1, Arc::new(other.backend()) as Arc<dyn AgentBackend>);
    let host = RunningHost::start(config);
    let mut client = world.client().await;
    let default = BackendId::new(OtherAgentBackend::ID);
    client
        .request::<WriteSettings>(&HostSettingsPatch {
            default_backend: Some(default.clone()),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("set the default agent CLI");
    (host, client, default)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_and_a_launch_naming_no_backend_run_on_the_hosts_default_not_its_first_adapter() {
    let world = ClaudeWorld::new();
    let (host, mut client, default) = other_agent_default(&world).await;

    // The desktop's plain start: project Start, the tree's +, a project page.
    let started = client
        .request::<SessionStart>(&start_request(&world.folder("plain start")))
        .await
        .expect("start with no backend");
    assert_eq!(started.backend, default);

    // A launch naming neither a backend nor a profile.
    let launched = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            backend: None,
            ..launch_request(&world.folder("bare launch"))
        })
        .await
        .expect("launch with no backend");
    assert_eq!(launched.session.backend, default);

    // A backend the launch names still wins over the default.
    let named = client
        .request::<SessionLaunch>(&launch_request(&world.folder("named launch")))
        .await
        .expect("launch naming Claude Code");
    assert_eq!(named.session.backend, BackendId::claude_code());
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_naming_no_backend_runs_on_the_hosts_default_launched_or_started_from() {
    let world = ClaudeWorld::new();
    let (host, mut client, default) = other_agent_default(&world).await;
    let root = world.folder("profile root");
    let profile = world.profile(&ProfileRow::at("No backend", &root));

    let launched = client
        .request::<ProfileLaunch>(&LaunchProfileRequest {
            profile_id: profile,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("launch the profile");
    assert_eq!(launched.session.backend, default);

    let from_launcher = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            profile_id: Some(profile),
            backend: None,
            ..launch_request(&world.folder("launcher with profile"))
        })
        .await
        .expect("launch with the profile");
    assert_eq!(from_launcher.session.backend, default);

    let started = client
        .request::<SessionStart>(&StartSessionRequest {
            profile_id: Some(profile),
            ..start_request(&world.folder("start with profile"))
        })
        .await
        .expect("start with the profile");
    assert_eq!(started.backend, default);
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Profiles
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_launch_runs_at_its_root_named_after_it_in_its_own_permission_mode() {
    let world = ClaudeWorld::new();
    let host = world.host();
    let mut client = world.client().await;
    let root = world.folder("reviewer root");
    let profile = world.profile(&ProfileRow {
        permission_mode: Some("acceptEdits"),
        effort: Some("max"),
        opening_prompt: Some("look at the diff"),
        ..ProfileRow::at("Reviewer", &root)
    });

    let launched = client
        .request::<ProfileLaunch>(&LaunchProfileRequest {
            profile_id: profile,
            cols: 100,
            rows: 30,
        })
        .await
        .expect("launch the profile");
    assert_eq!(launched.profile.id, profile);
    assert_eq!(launched.profile.name, "Reviewer");
    assert_eq!(launched.session.backend, BackendId::claude_code());
    assert_eq!(launched.session.name, "Reviewer");
    assert_eq!(Path::new(&launched.session.cwd), root);

    let run = world.run_in(&root);
    let argv = argv_of(&run);
    assert_eq!(
        flag(&argv, "--permission-mode"),
        Some("acceptEdits"),
        "{argv:?}"
    );
    assert_eq!(flag(&argv, "--effort"), Some("max"), "{argv:?}");
    assert_eq!(flag(&argv, "-n"), Some("Reviewer"), "{argv:?}");
    assert_eq!(run["openingPrompt"], "look at the diff", "{run}");

    let gone = client
        .request::<ProfileLaunch>(&LaunchProfileRequest {
            profile_id: profile + 100,
            cols: 80,
            rows: 24,
        })
        .await
        .expect_err("a deleted profile does not launch");
    assert!(gone.message.contains("no longer exists"), "{gone:?}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_launchers_permission_none_passes_no_flag_whatever_the_profile_says() {
    let world = ClaudeWorld::new();
    let host = world.host();
    let mut client = world.client().await;
    let root = world.folder("profile root");
    let profile = world.profile(&ProfileRow {
        permission_mode: Some("plan"),
        model: Some("opus"),
        ..ProfileRow::at("Planner", &root)
    });

    let quiet = world.folder("no flag");
    let launched = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            profile_id: Some(profile),
            permission_mode: None,
            ..launch_request(&quiet)
        })
        .await
        .expect("launch with the profile and no permission mode");
    assert_eq!(Path::new(&launched.session.cwd), quiet);
    let argv = argv_of(&world.run_in(&quiet));
    assert!(!has(&argv, "--permission-mode"), "{argv:?}");
    assert_eq!(
        flag(&argv, "--model"),
        Some("opus"),
        "the profile composes: {argv:?}"
    );

    let chosen = world.folder("a flag");
    client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            profile_id: Some(profile),
            permission_mode: Some(PermissionMode::AcceptEdits),
            ..launch_request(&chosen)
        })
        .await
        .expect("launch with the launcher's own permission mode");
    let argv = argv_of(&world.run_in(&chosen));
    assert_eq!(
        flag(&argv, "--permission-mode"),
        Some("acceptEdits"),
        "{argv:?}"
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Resuming from history
// ---------------------------------------------------------------------------

const CONVERSATION: &str = "0b5f2c1e-8d1a-4c3e-9f00-1a2b3c4d5e6f";

fn assert_resumed(run: &Value, folder: &Path) {
    assert_eq!(run["exitCode"], Value::Null, "the resume failed: {run}");
    assert_eq!(run["resumed"], true, "{run}");
    assert_eq!(run["sessionId"], CONVERSATION, "{run}");
    assert_eq!(run_folder(run), folder);
    assert_eq!(run["openingPrompt"], Value::Null, "{run}");
    let argv = argv_of(run);
    for new_only in ["-n", "--session-id"] {
        assert!(!has(&argv, new_only), "{argv:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_from_history_resumes_in_its_recorded_folder_on_its_backend() {
    let world = ClaudeWorld::new();
    let project = world.folder("the export");
    world.history(CONVERSATION, &project);
    let host = world.host();
    let mut client = world.client().await;
    world.indexed(CONVERSATION).await;

    // The host's default backend is the shell; the conversation is Claude
    // Code's and runs there.
    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: CONVERSATION.into(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("resume from history");
    assert_eq!(resumed.session.backend, BackendId::claude_code());
    assert_eq!(Path::new(&resumed.session.cwd), project);
    assert_eq!(resumed.history.session_id, CONVERSATION);
    assert_eq!(
        resumed.session.conversation_id.as_deref(),
        Some(CONVERSATION)
    );
    let run = world.run(|argv| flag(argv, "--resume") == Some(CONVERSATION));
    assert_resumed(&run, &project);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_of_a_conversation_already_running_starts_nothing_and_names_the_running_session() {
    let world = ClaudeWorld::new();
    let project = world.folder("the export");
    world.history(CONVERSATION, &project);
    let host = world.host();
    let mut client = world.client().await;
    world.indexed(CONVERSATION).await;
    let resume = ResumeSessionRequest {
        session_id: CONVERSATION.into(),
        agent: None,
        session: None,
        cols: 80,
        rows: 24,
    };
    let first = client
        .request::<HistoryResume>(&resume)
        .await
        .expect("the first resume");
    assert!(!first.already_running);
    world.run(|argv| flag(argv, "--resume") == Some(CONVERSATION));

    // History again, and the launcher: neither starts a second process on
    // the conversation.
    let again = client
        .request::<HistoryResume>(&resume)
        .await
        .expect("a resume of a running conversation is answered");
    assert!(again.already_running);
    assert_eq!(again.session.id, first.session.id);
    assert_eq!(again.history.session_id, CONVERSATION);
    let launcher = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            resume: Some(CONVERSATION.into()),
            backend: None,
            ..launch_request(&project)
        })
        .await
        .expect_err("the launcher does not reopen it a second time");
    assert!(launcher.message.contains("already running"), "{launcher:?}");
    let listed = client.request::<SessionList>(&()).await.unwrap();
    assert_eq!(
        listed.iter().map(|record| record.id).collect::<Vec<_>>(),
        [first.session.id],
        "one session holds the conversation"
    );
    host.stop(HostStopReason::Stop).await;
}

/// A session that crashed is listed until it is resumed, and is brought back as
/// it was launched, not as History resumes its conversation. One whose profile
/// was deleted comes back without it, and says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_resume_naming_the_ended_session_brings_it_back_as_it_was_launched() {
    let world = ClaudeWorld::new();
    let project = world.folder("the export");
    world.history(CONVERSATION, &project);
    let host = world.host();
    let mut client = world.client().await;
    world.indexed(CONVERSATION).await;
    let profile = world.profile(&ProfileRow {
        model: Some("opus"),
        ..ProfileRow::at("Planner", &project)
    });
    client.subscribe_quietly(EXITS, SessionExit::NAME).await;
    let launched = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            resume: Some(CONVERSATION.into()),
            backend: None,
            profile_id: Some(profile),
            permission_mode: Some(PermissionMode::Plan),
            name: Some("the plan".into()),
            ..launch_request(&project)
        })
        .await
        .expect("launch with a profile and a mode")
        .session;
    world.run(|argv| flag(argv, "--resume") == Some(CONVERSATION));

    let mut ended = launched.id;
    for profile_gone in [false, true] {
        if profile_gone {
            world.db().execute("DELETE FROM profiles", []).unwrap();
        }
        client.attach(ended, ended).await;
        client.type_into(ended, b"/crash 3\r").await;
        heard_until_exit_of(&mut client, ended).await;
        let crashed = client.request::<SessionCrashed>(&()).await.unwrap();
        assert_eq!(
            crashed.iter().map(|record| record.id).collect::<Vec<_>>(),
            [ended]
        );

        let resumed = client
            .request::<HistoryResume>(&ResumeSessionRequest {
                session_id: CONVERSATION.into(),
                agent: None,
                session: Some(ended),
                cols: 80,
                rows: 24,
            })
            .await
            .expect("the session resumes");
        assert!(!resumed.already_running);
        assert_eq!(resumed.session.name, launched.name);
        assert_eq!(resumed.session.permission_mode, Some(PermissionMode::Plan));
        assert_eq!(resumed.session.conversation_id, launched.conversation_id);
        assert_eq!(
            flag(&resumed.session.argv, "--permission-mode"),
            Some("plan")
        );
        let model = flag(&resumed.session.argv, "--model");
        if profile_gone {
            assert_eq!(model, None);
            assert!(
                resumed.warnings[0].contains("no longer exists"),
                "{:?}",
                resumed.warnings
            );
        } else {
            assert_eq!(resumed.session.profile_id, Some(profile));
            assert_eq!(model, Some("opus"));
            assert_eq!(resumed.warnings, [""; 0]);
        }
        assert_eq!(
            client.request::<SessionCrashed>(&()).await.unwrap(),
            Vec::new()
        );
        ended = resumed.session.id;
        assert_ne!(ended, launched.id);
    }

    // It runs, so there is nothing to bring back, and it is what is shown.
    let refused = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: CONVERSATION.into(),
            agent: None,
            session: Some(ended),
            cols: 80,
            rows: 24,
        })
        .await
        .expect_err("it has not ended");
    assert!(
        refused.message.contains("not one that ended"),
        "{refused:?}"
    );
    let shown = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: CONVERSATION.into(),
            agent: None,
            session: Some(launched.id),
            cols: 80,
            rows: 24,
        })
        .await
        .expect("a resume of what already runs is answered");
    assert!(shown.already_running);
    assert_eq!(shown.session.id, ended);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_launchers_resume_runs_in_the_folder_history_recorded_not_the_one_picked() {
    let world = ClaudeWorld::new();
    let project = world.folder("the export");
    let picked = world.folder("somewhere else");
    world.history(CONVERSATION, &project);
    let host = world.host();
    let mut client = world.client().await;
    world.indexed(CONVERSATION).await;

    let launched = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            resume: Some(CONVERSATION.into()),
            backend: None,
            ..launch_request(&picked)
        })
        .await
        .expect("resume from the launcher");
    assert_eq!(launched.session.backend, BackendId::claude_code());
    assert_eq!(Path::new(&launched.session.cwd), project);
    let run = world.run(|argv| flag(argv, "--resume") == Some(CONVERSATION));
    assert_resumed(&run, &project);
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// The program a backend runs
// ---------------------------------------------------------------------------

/// The name the decoys go by: one no machine has, so nothing but a decoy
/// answers to it.
const DECOY: &str = "floti-decoy-claude";

/// A program named [`DECOY`] in `folder`: a copy of the fake agent, which
/// records each run in the folder `FLOTI_FAKE_AGENT_LOG` names.
fn write_decoy(folder: &Path) -> PathBuf {
    let decoy = folder.join(format!("{DECOY}{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_floti-fake-agent"), &decoy).unwrap();
    decoy
}

/// How many runs the decoys recorded in `marks`.
fn decoy_runs(marks: &Path) -> usize {
    std::fs::read_dir(marks).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .count()
    })
}

/// A program chosen for a backend (`backendPaths`) is started as given. With
/// decoys of the backend's program in the user's program folder, which
/// discovery looks in first, and first on the sessions' `PATH`, where a
/// launch by name finds one, a start and a resume from history run the
/// chosen program, and no decoy runs. Claude Code is the backend whose
/// program can be chosen.
#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_program_is_started_as_given_never_one_in_the_users_program_folder_or_on_path() {
    let world = ClaudeWorld::new();
    let marks = world.folder("decoy runs");
    let local_bin = world.dirs.home.join(".local").join("bin");
    std::fs::create_dir_all(&local_bin).unwrap();
    let in_local_bin = write_decoy(&local_bin);
    let on_path = world.folder("first on path");
    write_decoy(&on_path);
    let chosen_folder = world.folder("the chosen claude");
    let chosen = chosen_folder.join(launcher::Native.write_wrapper_script(
        &chosen_folder,
        "claude",
        floti_host::testkit::node(),
        &[&fake_claude()],
    ));
    let resumed_in = world.folder("the export");
    world.history(CONVERSATION, &resumed_in);

    let path = std::env::join_paths(
        std::iter::once(on_path.clone()).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )),
    )
    .unwrap();
    let claude = ClaudeCodeSettings {
        program: DECOY.into(),
        leading_args: Vec::new(),
        config_dir: world.config.clone(),
        pass_config_dir: true,
        sign_in_var: None,
        search_first: vec![local_bin.clone()],
    };
    let host = RunningHost::start(HostConfig {
        run: Default::default(),
        folders: world.dirs.folders(),
        endpoint: world.endpoint.clone(),
        backends: floti_host::server::backends(&world.dirs.user_env(), Some(claude)),
        inherited_env: std::env::vars_os()
            .filter(|(key, _)| !key.eq_ignore_ascii_case("PATH"))
            .chain([
                (OsString::from("PATH"), path),
                (OsString::from(FAKE_AGENT_LOG_VAR), marks.clone().into()),
            ])
            .collect(),
    });
    let mut client = world.client().await;
    world.indexed(CONVERSATION).await;

    // Unchosen, discovery finds the decoy in the user's program folder, and a
    // launch by name runs the one on the sessions' PATH.
    let status = client.request::<ReadSetupStatus>(&()).await.unwrap();
    assert_eq!(
        status.backends[&BackendId::claude_code()].path.as_deref(),
        Some(text(&in_local_bin).as_str())
    );
    client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::claude_code()),
            ..start_request(&world.folder("unchosen"))
        })
        .await
        .expect("a start by name");
    let deadline = Instant::now() + PATIENCE;
    while decoy_runs(&marks) == 0 {
        if Instant::now() >= deadline {
            let listed = client.request::<SessionList>(&()).await;
            panic!("the decoy on PATH never ran: {listed:#?}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    client
        .request::<WriteSettings>(&HostSettingsPatch {
            backend_paths: Some([(BackendId::claude_code(), text(&chosen))].into()),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("choose the program");
    let started_in = world.folder("chosen");
    client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::claude_code()),
            ..start_request(&started_in)
        })
        .await
        .expect("a start with the program chosen");
    assert_eq!(world.run_in(&started_in)["exitCode"], Value::Null);
    client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: CONVERSATION.into(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("a resume with the program chosen");
    let run = world.run(|argv| flag(argv, "--resume") == Some(CONVERSATION));
    assert_resumed(&run, &resumed_in);

    assert_eq!(decoy_runs(&marks), 1, "only the unchosen start ran a decoy");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_whose_record_moved_since_the_last_pass_still_resumes() {
    let world = ClaudeWorld::new();
    let project = world.folder("the export");
    world.history(CONVERSATION, &project);
    let host = world.host();
    let mut client = world.client().await;
    world.indexed(CONVERSATION).await;
    // The agent moves the record after the pass, as Codex compresses an
    // older rollout in place: the path the index saved is gone, and the
    // row is held to it, as it is until the next pass.
    let saved = world.transcript(CONVERSATION);
    let moved = world
        .config
        .join("projects")
        .join("elsewhere")
        .join(format!("{CONVERSATION}.jsonl"));
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    std::fs::rename(&saved, &moved).unwrap();
    world
        .db()
        .execute(
            "UPDATE history_sessions SET transcript_file = ?1 WHERE session_id = ?2",
            [text(&saved), CONVERSATION.to_owned()],
        )
        .unwrap();

    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: CONVERSATION.into(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("the agent still holds it, so it resumes");
    assert_eq!(
        resumed.session.conversation_id.as_deref(),
        Some(CONVERSATION)
    );
    let run = world.run(|argv| flag(argv, "--resume") == Some(CONVERSATION));
    assert_resumed(&run, &project);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_whose_folder_or_transcript_is_gone_is_refused_in_a_sentence() {
    let world = ClaudeWorld::new();
    let removed = world.folder("removed project");
    world.history("aaaaaaaa-0000-4000-8000-000000000001", &removed);
    std::fs::remove_dir_all(&removed).unwrap();
    let kept = world.folder("kept project");
    world.history("aaaaaaaa-0000-4000-8000-000000000002", &kept);
    let host = world.host();
    let mut client = world.client().await;
    world.indexed("aaaaaaaa-0000-4000-8000-000000000001").await;
    world.indexed("aaaaaaaa-0000-4000-8000-000000000002").await;
    // The CLI has since cleaned the second one's transcript away.
    std::fs::remove_file(world.transcript("aaaaaaaa-0000-4000-8000-000000000002")).unwrap();

    let resume = |id: &str| ResumeSessionRequest {
        session_id: id.into(),
        agent: None,
        session: None,
        cols: 80,
        rows: 24,
    };
    let folder_gone = client
        .request::<HistoryResume>(&resume("aaaaaaaa-0000-4000-8000-000000000001"))
        .await
        .expect_err("its folder is gone");
    assert!(
        folder_gone.message.contains("is no longer on disk")
            && folder_gone.message.contains(&text(&removed)),
        "{folder_gone:?}"
    );
    let transcript_gone = client
        .request::<HistoryResume>(&resume("aaaaaaaa-0000-4000-8000-000000000002"))
        .await
        .expect_err("its transcript is gone");
    assert!(
        transcript_gone
            .message
            .contains("deleted this conversation"),
        "{transcript_gone:?}"
    );
    let unknown = client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            resume: Some("not-in-the-index".into()),
            ..launch_request(&kept)
        })
        .await
        .expect_err("not in the index");
    assert!(
        unknown.message.contains("no longer in History"),
        "{unknown:?}"
    );
    assert_eq!(client.request::<SessionList>(&()).await.unwrap(), vec![]);
    assert!(world.runs().is_empty(), "no agent ran: {:?}", world.runs());
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Closing and renaming
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn closing_a_running_session_asks_first_and_ends_its_tree_only_on_yes() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &["--fake-child"]));
    let folder = dirs.folder("a project");
    let mut client = TestClient::connect(&endpoint, TERMINAL).await;
    let mut other = TestClient::connect(&endpoint, TERMINAL).await;
    client.subscribe_quietly(3, "session:confirm").await;
    client.subscribe_quietly(4, "session:exit").await;
    other.subscribe_quietly(4, "session:exit").await;

    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            name: Some("export fix".into()),
            ..start_request(&folder)
        })
        .await
        .unwrap();
    let tree = tree_in(&agent, &folder);

    // Not forced: the host asks, and the session runs on.
    let answer = client
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id,
            force: false,
        })
        .await
        .unwrap();
    assert!(!answer.closed);
    let question: SessionConfirmRequest =
        next_on(&mut client, 3, |_: &SessionConfirmRequest| true).await;
    assert_eq!(question.kind, SessionConfirmKind::CloseSession);
    assert_eq!(
        question.message,
        "\u{201c}export fix\u{201d} is still running."
    );
    assert!(question.detail.contains(&session.cwd), "{question:?}");
    assert_eq!(question.confirm_label, "End session");
    assert_eq!(question.session_names, ["export fix"]);

    // No ends nothing, and a question is answered once.
    client
        .request::<SessionConfirmed>(&SessionConfirmAnswer {
            id: question.id,
            agreed: false,
        })
        .await
        .unwrap();
    client
        .request::<SessionConfirmed>(&SessionConfirmAnswer {
            id: question.id,
            agreed: true,
        })
        .await
        .expect_err("a question is answered once");
    // A no is settled in its request: the session is listed and its tree
    // alive once it is answered, and the close below is asked again.
    assert_eq!(
        listed_ids(&client.request::<SessionList>(&()).await.unwrap()),
        [session.id]
    );
    assert!(
        tree.iter()
            .all(|pid| NativeTree.is_alive(*pid) == Knowable::Known(true))
    );

    // Yes ends the tree, records the exit and tells every client.
    client
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id,
            force: false,
        })
        .await
        .unwrap();
    let again: SessionConfirmRequest = next_on(&mut client, 3, |next: &SessionConfirmRequest| {
        next.id != question.id
    })
    .await;
    client
        .request::<SessionConfirmed>(&SessionConfirmAnswer {
            id: again.id,
            agreed: true,
        })
        .await
        .unwrap();
    assert_all_end(&tree).await;
    for client in [&mut client, &mut other] {
        let ended: SessionRecord = next_on(client, 4, |_: &SessionRecord| true).await;
        assert_eq!(ended.id, session.id);
        assert_eq!(ended.status, SessionStatus::Exited);
        assert!(ended.ended_at.is_some(), "{ended:?}");
    }
    assert_eq!(client.request::<SessionList>(&()).await.unwrap(), vec![]);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forced_close_ends_the_tree_at_once_and_a_closed_session_closes_again_quietly() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &["--fake-child"]));
    let folder = dirs.folder("a project");
    let mut client = TestClient::connect(&endpoint, TERMINAL).await;
    client.subscribe_quietly(3, "session:confirm").await;
    client.subscribe_quietly(4, "session:exit").await;
    let session = client
        .request::<SessionStart>(&start_request(&folder))
        .await
        .unwrap();
    let tree = tree_in(&agent, &folder);

    let force = CloseSessionRequest {
        id: session.id,
        force: true,
    };
    assert!(client.request::<SessionClose>(&force).await.unwrap().closed);
    assert_all_end(&tree).await;
    let ended: SessionRecord = next_on(&mut client, 4, |_: &SessionRecord| true).await;
    assert_eq!(ended.id, session.id);
    assert!(ended.exit_code.is_some(), "{ended:?}");
    // It has ended: closing it again is done, without a question.
    assert!(
        client
            .request::<SessionClose>(&CloseSessionRequest {
                id: session.id,
                force: false,
            })
            .await
            .unwrap()
            .closed
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_is_made_unique_against_the_running_sessions_on_launch_and_rename() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let folder = dirs.folder("floti");
    let mut client = TestClient::connect(&endpoint, TERMINAL).await;

    let first = client
        .request::<SessionStart>(&start_request(&folder))
        .await
        .unwrap();
    let second = client
        .request::<SessionStart>(&start_request(&folder))
        .await
        .unwrap();
    assert_eq!(first.name, "floti");
    assert_eq!(second.name, "floti 2");

    // Against the other sessions, never itself, and ignoring case.
    let renamed = client
        .request::<SessionRename>(&RenameSessionRequest {
            id: second.id,
            label: Some("FLOTI".into()),
        })
        .await
        .unwrap();
    assert_eq!(renamed.label.as_deref(), Some("FLOTI 2"));
    let same = client
        .request::<SessionRename>(&RenameSessionRequest {
            id: first.id,
            label: Some("floti".into()),
        })
        .await
        .unwrap();
    assert_eq!(same.label.as_deref(), Some("floti"));
    let cleared = client
        .request::<SessionRename>(&RenameSessionRequest {
            id: second.id,
            label: Some("   ".into()),
        })
        .await
        .unwrap();
    assert_eq!(cleared.label, None);
    assert_eq!(cleared.name, second.name);

    // The list holds the row as renamed.
    let listed = client.request::<SessionList>(&()).await.unwrap();
    assert!(
        listed
            .iter()
            .any(|row| row.id == second.id && row.label.is_none())
    );

    // Which sessions a client can see is taken.
    client
        .request::<SessionFocus>(&SessionFocusRequest {
            ids: vec![first.id],
            active: None,
        })
        .await
        .unwrap();
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Exit notifications
// ---------------------------------------------------------------------------

/// Where a client hears of exits.
const EXITS: u64 = 4;
/// Where a client is sent the exits worth an OS notification to it.
const NOTIFY: u64 = 5;

/// One event a client was sent, with its number.
#[derive(Debug)]
struct Heard {
    subscription: u64,
    seq: u64,
    session: SessionRecord,
}

/// Every event `client` is sent on [`EXITS`] and [`NOTIFY`] up to and
/// including session `id`'s exit. A notification goes out before its exit,
/// so whatever a client is sent for that exit is in what this returns.
async fn heard_until_exit_of(client: &mut TestClient, id: u64) -> Vec<Heard> {
    let deadline = Instant::now() + PATIENCE;
    let mut heard = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Some(message) = client.next(left).await else {
            panic!("no exit of session {id}; heard {heard:#?}");
        };
        let Message::Event(event) = message else {
            continue;
        };
        if event.subscription != EXITS && event.subscription != NOTIFY {
            continue;
        }
        let session: SessionRecord = from_payload(&event.payload).expect("a finished row");
        let done = event.subscription == EXITS && session.id == id;
        heard.push(Heard {
            subscription: event.subscription,
            seq: event.seq,
            session,
        });
        if done {
            return heard;
        }
    }
}

/// The sessions `heard` names on `subscription`, in the order sent.
fn sessions_on(heard: &[Heard], subscription: u64) -> Vec<u64> {
    heard
        .iter()
        .filter(|heard| heard.subscription == subscription)
        .map(|heard| heard.session.id)
        .collect()
}

/// The numbers of what `heard` holds on `subscription`, in the order sent.
fn numbers_on(heard: &[Heard], subscription: u64) -> Vec<u64> {
    heard
        .iter()
        .filter(|heard| heard.subscription == subscription)
        .map(|heard| heard.seq)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_exit_is_sent_for_a_notification_only_to_the_clients_whose_user_cannot_see_the_session()
{
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let folder = dirs.folder("a project");
    // One client whose user can see both sessions, one that sees only the
    // second, and one that never says what it sees.
    let mut watching = TestClient::connect(&endpoint, TERMINAL).await;
    let mut elsewhere = TestClient::connect(&endpoint, TERMINAL).await;
    let mut silent = TestClient::connect(&endpoint, TERMINAL).await;
    for client in [&mut watching, &mut elsewhere, &mut silent] {
        client.subscribe_quietly(EXITS, SessionExit::NAME).await;
        client.subscribe_quietly(NOTIFY, SessionNotify::NAME).await;
        // Once this is answered, the client hears of what the others do.
        client.request::<SessionList>(&()).await.unwrap();
    }
    let first = watching
        .request::<SessionStart>(&start_request(&folder))
        .await
        .unwrap();
    let second = watching
        .request::<SessionStart>(&start_request(&folder))
        .await
        .unwrap();
    watching
        .request::<SessionFocus>(&SessionFocusRequest {
            ids: vec![first.id, second.id],
            active: None,
        })
        .await
        .unwrap();
    elsewhere
        .request::<SessionFocus>(&SessionFocusRequest {
            ids: vec![second.id],
            active: None,
        })
        .await
        .unwrap();

    // The first ends on its own: the two clients that cannot see it are
    // sent its finished row to notify with, and every client the exit.
    watching.attach(1, first.id).await;
    watching.type_into(1, b"/exit 3\r").await;
    let watching_first = heard_until_exit_of(&mut watching, first.id).await;
    let elsewhere_first = heard_until_exit_of(&mut elsewhere, first.id).await;
    let silent_first = heard_until_exit_of(&mut silent, first.id).await;
    assert_eq!(sessions_on(&watching_first, NOTIFY), Vec::<u64>::new());
    assert_eq!(sessions_on(&elsewhere_first, NOTIFY), [first.id]);
    assert_eq!(sessions_on(&silent_first, NOTIFY), [first.id]);
    let notified = elsewhere_first
        .iter()
        .find(|heard| heard.subscription == NOTIFY)
        .unwrap();
    assert_eq!(notified.session.status, SessionStatus::Exited);
    assert_eq!(notified.session.exit_code, Some(3));
    assert_eq!(notified.session.ended_by, Some(EndedBy::Exited));
    assert!(notified.session.ended_at.is_some(), "{notified:?}");
    for heard in [&watching_first, &elsewhere_first, &silent_first] {
        assert_eq!(sessions_on(heard, EXITS), [first.id]);
    }

    // The second ends where only the silent client's user cannot see it.
    watching.attach(2, second.id).await;
    watching.type_into(2, b"/exit 0\r").await;
    let watching_second = heard_until_exit_of(&mut watching, second.id).await;
    let elsewhere_second = heard_until_exit_of(&mut elsewhere, second.id).await;
    let silent_second = heard_until_exit_of(&mut silent, second.id).await;
    assert_eq!(sessions_on(&watching_second, NOTIFY), Vec::<u64>::new());
    assert_eq!(sessions_on(&elsewhere_second, NOTIFY), Vec::<u64>::new());
    assert_eq!(sessions_on(&silent_second, NOTIFY), [second.id]);

    // A session a client closed was meant to end: nobody is notified, and
    // every client still hears the exit.
    let third = elsewhere
        .request::<SessionStart>(&start_request(&folder))
        .await
        .unwrap();
    elsewhere
        .request::<SessionClose>(&CloseSessionRequest {
            id: third.id,
            force: true,
        })
        .await
        .unwrap();
    let watching_third = heard_until_exit_of(&mut watching, third.id).await;
    let elsewhere_third = heard_until_exit_of(&mut elsewhere, third.id).await;
    let silent_third = heard_until_exit_of(&mut silent, third.id).await;
    for heard in [&watching_third, &elsewhere_third, &silent_third] {
        assert_eq!(sessions_on(heard, NOTIFY), Vec::<u64>::new());
        assert_eq!(sessions_on(heard, EXITS), [third.id]);
        // Its record says a person stopped it, whichever device did.
        assert!(
            heard
                .iter()
                .all(|heard| heard.session.ended_by == Some(EndedBy::Person)),
            "{heard:?}"
        );
    }

    // Each client's numbers run on without a gap: notifications are
    // numbered for each client alone, and the exits they all share.
    let all = |heard: [Vec<Heard>; 3]| heard.into_iter().flatten().collect::<Vec<_>>();
    let watching = all([watching_first, watching_second, watching_third]);
    let elsewhere = all([elsewhere_first, elsewhere_second, elsewhere_third]);
    let silent = all([silent_first, silent_second, silent_third]);
    assert_eq!(numbers_on(&watching, NOTIFY), Vec::<u64>::new());
    assert_eq!(numbers_on(&elsewhere, NOTIFY), [1]);
    assert_eq!(numbers_on(&silent, NOTIFY), [1, 2]);
    for heard in [&watching, &elsewhere, &silent] {
        assert_eq!(numbers_on(heard, EXITS), [1, 2, 3]);
    }
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Plain terminals
// ---------------------------------------------------------------------------

/// Polls until the folder `path` exists.
async fn wait_for_folder(path: &Path) {
    let deadline = Instant::now() + PATIENCE;
    while !path.is_dir() {
        assert!(
            Instant::now() < deadline,
            "{} was never made",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_terminal_runs_a_shell_in_its_folder_on_the_stream_and_says_when_it_ends() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let folder = resolved(&dirs.folder("a project"));
    let mut client = TestClient::connect(&endpoint, TERMINAL).await;
    client.subscribe_quietly(6, "pterm:exit").await;

    let shells = client.request::<PtermShells>(&()).await.unwrap();
    assert!(!shells.is_empty(), "the host found no shell");
    assert!(
        shells
            .iter()
            .all(|shell| Path::new(&shell.path).is_absolute())
    );

    let open = PtermOpenRequest {
        path: text(&folder),
        cols: 80,
        rows: 24,
        shell: None,
        separate: false,
    };
    let opened = client.request::<PtermOpen>(&open).await.unwrap();
    assert_eq!(opened.problem, None, "{opened:?}");
    // The folder's shell is shared; a separate one is its own.
    let reopened = client.request::<PtermOpen>(&open).await.unwrap();
    assert_eq!(reopened.id, opened.id);
    let separate = client
        .request::<PtermOpen>(&PtermOpenRequest {
            separate: true,
            ..open.clone()
        })
        .await
        .unwrap();
    assert_ne!(separate.id, opened.id);

    // Typed input reaches the shell, which runs in the folder.
    client
        .open_on(
            11,
            "pterm:data",
            floti_protocol::channel::to_payload(&PtermStreamOpen {
                id: opened.id,
                watch: false,
                follow: Some(TerminalFollow::default()),
            })
            .unwrap(),
        )
        .await;
    // It is followed as a session is.
    let (_, state) = client.next_state(11).await;
    assert_eq!((state.cols, state.rows), (80, 24));
    assert!(state.answers);
    assert_eq!(
        state.fill.map(|fill| fill.kind),
        Some(TerminalFillKind::Whole)
    );
    client
        .request::<PtermResize>(&PtermResizeRequest {
            id: opened.id,
            cols: 120,
            rows: 40,
        })
        .await
        .expect("the resize lands");
    let (_, state) = client.next_state(11).await;
    assert_eq!((state.cols, state.rows, state.fill), (120, 40, None));
    // `mkdir` does the same in every shell, and its mark has no encoding: a
    // redirect in Windows PowerShell writes UTF-16.
    client.type_into(11, b"mkdir floti-was-here\r").await;
    wait_for_folder(&folder.join("floti-was-here")).await;
    let bytes = client
        .read_stream_until(11, |bytes| {
            String::from_utf8_lossy(bytes).contains("floti-was-here")
        })
        .await;
    assert!(!bytes.is_empty());

    // Its shell exiting is told, and its stream ends.
    client.type_into(11, b"exit\r").await;
    let exited: floti_protocol::channels::sessions::PtermExited = next_on(
        &mut client,
        6,
        |exit: &floti_protocol::channels::sessions::PtermExited| exit.id == opened.id,
    )
    .await;
    assert_eq!(exited.id, opened.id);
    client.wait_stream_closed(11).await;

    // Closing one ends it and tells the client too.
    client
        .request::<PtermClose>(&PtermCloseRequest { id: separate.id })
        .await
        .unwrap();
    let closed: floti_protocol::channels::sessions::PtermExited = next_on(
        &mut client,
        6,
        |exit: &floti_protocol::channels::sessions::PtermExited| exit.id == separate.id,
    )
    .await;
    assert_eq!(closed.id, separate.id);

    // A plain terminal is not a session.
    assert_eq!(client.request::<SessionList>(&()).await.unwrap(), vec![]);
    let missing = client
        .request::<PtermOpen>(&PtermOpenRequest {
            path: text(&folder.join("not here")),
            ..open
        })
        .await
        .expect_err("no folder, no shell");
    assert!(missing.message.contains("is not a folder"), "{missing:?}");
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Activity and the overview
// ---------------------------------------------------------------------------

fn activity_of(states: &[SessionActivityState], id: u64) -> Option<&SessionActivityState> {
    states.iter().find(|state| state.id == id)
}

#[tokio::test(flavor = "multi_thread")]
async fn activity_comes_from_the_agents_own_records_and_the_whole_set_is_sent_on_each_change() {
    let world = ClaudeWorld::new();
    let host = world.host();
    let mut client = world.client().await;
    let first: Vec<SessionActivityState> = match client.subscribe_on(8, "session:activity").await {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("no snapshot: {other:?}"),
    };
    assert_eq!(first, vec![]);

    let project = world.folder("a project");
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::claude_code()),
            ..start_request(&project)
        })
        .await
        .unwrap();
    let other_project = world.folder("another project");
    let other = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::claude_code()),
            ..start_request(&other_project)
        })
        .await
        .unwrap();

    // Both are listed in every publication, whatever each is doing.
    let listed: Vec<SessionActivityState> =
        next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
            activity_of(states, session.id).is_some() && activity_of(states, other.id).is_some()
        })
        .await;
    assert_eq!(listed.len(), 2, "{listed:?}");

    client.attach(1, session.id).await;
    client.type_into(1, b"/wait\r").await;
    let waiting: Vec<SessionActivityState> =
        next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
            activity_of(states, session.id)
                .is_some_and(|state| state.activity == Some(SessionActivity::Waiting))
        })
        .await;
    let state = activity_of(&waiting, session.id).unwrap();
    assert_eq!(state.waiting_for.as_deref(), Some("permission prompt"));
    assert_eq!(state.conversation_id, session.conversation_id);
    assert!(
        activity_of(&waiting, other.id).is_some(),
        "the whole set: {waiting:?}"
    );

    // A cleared conversation is a new id in the same process, and the row
    // learns it.
    client.type_into(1, b"y\r/clear\r").await;
    let cleared: Vec<SessionActivityState> =
        next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
            activity_of(states, session.id).is_some_and(|state| {
                state.conversation_id.is_some() && state.conversation_id != session.conversation_id
            })
        })
        .await;
    let now = activity_of(&cleared, session.id)
        .and_then(|state| state.conversation_id.clone())
        .unwrap();
    let deadline = Instant::now() + PATIENCE;
    loop {
        let recorded: Option<String> = world
            .db()
            .query_row(
                "SELECT last_claude_session_id FROM sessions WHERE id = ?1",
                [i64::try_from(session.id).unwrap()],
                |row| row.get(0),
            )
            .unwrap();
        if recorded.as_deref() == Some(now.as_str()) {
            break;
        }
        assert!(Instant::now() < deadline, "the row never learned {now}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // An ended session leaves the set, and says the conversation it was in
    // last, which a client resumes it by.
    let mut exits = world.client().await;
    exits.subscribe_quietly(9, SessionExit::NAME).await;
    // Messages of one client are handled in order: once this is answered, it
    // hears of exits, whichever client a session is ended from.
    exits.request::<SessionList>(&()).await.unwrap();
    client.type_into(1, b"/exit\r").await;
    let _: Vec<SessionActivityState> =
        next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
            activity_of(states, session.id).is_none() && activity_of(states, other.id).is_some()
        })
        .await;
    let ended: SessionRecord = next_on(&mut exits, 9, |ended: &SessionRecord| {
        ended.id == session.id
    })
    .await;
    assert_eq!(ended.conversation_id, Some(now));

    // Only the records were read: the credential beside each is never
    // opened, which the record reader's own tests show; here, it is there.
    assert!(
        std::fs::read_dir(world.config.join("sessions"))
            .unwrap()
            .filter_map(|entry| entry.ok())
            .any(|entry| entry.path().extension().is_some_and(|ext| ext == "key"))
    );
    host.stop(HostStopReason::Stop).await;
}

/// Now, as an agent's record says when it was written.
fn now_ms() -> u64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    u64::try_from(since.as_millis()).unwrap()
}

fn record(dir: &Path, pid: u32, conversation: &str, cwd: &Path, name: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let record = json!({
        "pid": pid,
        "sessionId": conversation,
        "cwd": text(cwd),
        "startedAt": now_ms(),
        "version": "2.1.300",
        "entrypoint": "cli",
        "name": name,
        "status": "busy",
        "statusUpdatedAt": now_ms(),
    });
    std::fs::write(dir.join(format!("{pid}.json")), record.to_string()).unwrap();
}

/// A process that ran and has ended, and its pid. Keep it for as long as the
/// pid must stay dead: on Windows, the handle it holds stops the pid being
/// given to a new process (the sessions the test starts would otherwise take
/// it), while the ended process still reads as not alive.
fn ended_process() -> (std::process::Child, u32) {
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    (child, pid)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_overview_is_every_live_agent_session_on_the_machine_with_the_hosts_marked() {
    let world = ClaudeWorld::new();
    let sessions = world.config.join("sessions");
    let outside = world.folder("started elsewhere");
    // A session this host does not run, alive; one whose process is gone;
    // and a file that is not a record.
    record(
        &sessions,
        std::process::id(),
        "outside-conversation",
        &outside,
        "elsewhere",
    );
    let (_ended, ended_pid) = ended_process();
    record(
        &sessions,
        ended_pid,
        "stale-conversation",
        &outside,
        "stale",
    );
    std::fs::write(sessions.join("garbage.json"), "{ not json").unwrap();

    let host = world.host();
    let mut client = world.client().await;
    let first: SessionsOverview = match client.subscribe_on(9, "sessions:overview").await {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("no snapshot: {other:?}"),
    };
    let names = |overview: &SessionsOverview| -> Vec<Option<String>> {
        overview.sessions.iter().map(|s| s.name.clone()).collect()
    };
    assert_eq!(names(&first), [Some("elsewhere".to_owned())], "{first:?}");
    let elsewhere: &LiveSession = &first.sessions[0];
    assert_eq!(elsewhere.host_session_id, None);
    assert_eq!(elsewhere.pid, std::process::id());
    assert!(elsewhere.registered);
    assert_eq!(elsewhere.activity, Some(SessionActivity::Busy));
    assert_eq!(elsewhere.backend, BackendId::claude_code());
    assert_eq!(elsewhere.version.as_deref(), Some("2.1.300"));

    let project = world.folder("a project");
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::claude_code()),
            name: Some("hosted".into()),
            ..start_request(&project)
        })
        .await
        .unwrap();
    let both: SessionsOverview = next_on(&mut client, 9, |overview: &SessionsOverview| {
        overview
            .sessions
            .iter()
            .any(|s| s.host_session_id == Some(session.id) && s.registered)
    })
    .await;
    // Hosted first, then the rest.
    assert_eq!(both.sessions.len(), 2, "{both:?}");
    assert_eq!(both.sessions[0].host_session_id, Some(session.id));
    assert_eq!(
        both.sessions[0].conversation_id.as_deref(),
        session.conversation_id.as_deref()
    );
    assert_eq!(both.sessions[1].host_session_id, None);
    assert!(both.read_at_ms > 0);

    // An ended session is gone from the next one.
    client
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id,
            force: true,
        })
        .await
        .unwrap();
    let after: SessionsOverview = next_on(&mut client, 9, |overview: &SessionsOverview| {
        overview
            .sessions
            .iter()
            .all(|s| s.host_session_id.is_none())
    })
    .await;
    assert_eq!(names(&after), [Some("elsewhere".to_owned())]);
    host.stop(HostStopReason::Stop).await;
}

/// The Codex sessions an overview lists.
fn codex_sessions(overview: &SessionsOverview) -> Vec<&LiveSession> {
    overview
        .sessions
        .iter()
        .filter(|session| session.backend == BackendId::new("codex"))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_session_started_outside_floti_is_listed_by_its_thread_until_codex_lets_it_go() {
    let world = ClaudeWorld::new();
    let codex = FakeCodex::install(&world.dirs);
    let outside_folder = world.folder("outside codex");
    let hosted_folder = world.folder("hosted codex");
    let mut config = todays_backends(&world.dirs, &world.endpoint, &world.config);
    config
        .backends
        .retain(|backend| backend.id() != &BackendId::new("codex"));
    config
        .backends
        .push(Arc::new(codex.backend()) as Arc<dyn AgentBackend>);
    let host = RunningHost::start(config);
    let mut client = world.client().await;
    let first: SessionsOverview = match client.subscribe_on(9, "sessions:overview").await {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("no snapshot: {other:?}"),
    };
    assert!(codex_sessions(&first).is_empty(), "{first:?}");

    // Started in a terminal of its own, outside the host.
    let mut outside = codex.start_outside(&outside_folder);
    let log = loop_until_log(&codex, |log| log["listening"] == true).await;
    let thread = log["conversation"].as_str().unwrap().to_owned();
    let lock = codex
        .home()
        .join("thread-writer-locks")
        .join(format!("{thread}.lock"));
    if floti_host::platform::file_holders::FileHolders::holders(
        &floti_host::platform::file_holders::Native,
        &lock,
    ) == Knowable::Unknown
    {
        // This OS cannot say who holds a file yet: Codex's sessions are
        // Unknown, and none is listed rather than one guessed.
        let overview: SessionsOverview = match client.subscribe_on(10, "sessions:overview").await {
            Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
            other => panic!("no snapshot: {other:?}"),
        };
        assert!(codex_sessions(&overview).is_empty(), "{overview:?}");
        outside.quit();
        host.stop(HostStopReason::Stop).await;
        return;
    }

    // Before its first message Codex has recorded no folder for it.
    let listed = next_on(&mut client, 9, |overview: &SessionsOverview| {
        codex_sessions(overview).len() == 1
    })
    .await;
    let session = codex_sessions(&listed)[0];
    assert_eq!(session.host_session_id, None);
    assert_eq!(session.key.as_deref(), Some(thread.as_str()));
    assert_eq!(session.conversation_id.as_deref(), Some(thread.as_str()));
    assert_eq!(session.shared_process, Some(true));
    assert_eq!(session.details_pending, Some(true));
    assert_eq!(session.cwd, None);
    assert_eq!(session.name, None);

    // From its first message on, its folder.
    outside.type_text("plan the release\r");
    let listed = next_on(&mut client, 9, |overview: &SessionsOverview| {
        codex_sessions(overview)
            .first()
            .is_some_and(|session| session.cwd.is_some())
    })
    .await;
    let session = codex_sessions(&listed)[0];
    assert_eq!(Path::new(session.cwd.as_deref().unwrap()), outside_folder);
    assert_eq!(session.details_pending, None);
    assert_eq!(session.entrypoint.as_deref(), Some("cli"));

    // A Codex session the host runs is listed once, as the host's: the
    // thread its server holds for it is claimed, not listed again.
    let hosted = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::new("codex")),
            cwd: text(&hosted_folder),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    let listed = next_on(&mut client, 9, |overview: &SessionsOverview| {
        let codex = codex_sessions(overview);
        codex.len() == 2
            && codex.iter().any(|session| {
                session.host_session_id == Some(hosted.id) && session.conversation_id.is_some()
            })
    })
    .await;
    let mine = codex_sessions(&listed)
        .into_iter()
        .find(|session| session.host_session_id == Some(hosted.id))
        .unwrap();
    assert_eq!(
        mine.shared_process, None,
        "its own process, not the server's"
    );
    let others: Vec<_> = codex_sessions(&listed)
        .into_iter()
        .filter(|session| session.host_session_id.is_none())
        .collect();
    assert_eq!(others.len(), 1);
    assert_eq!(others[0].key.as_deref(), Some(thread.as_str()));

    // Quit, Codex lets its thread go, and it leaves the list.
    outside.quit();
    assert!(!lock.exists(), "its server removed the lock file");
    next_on(&mut client, 9, |overview: &SessionsOverview| {
        codex_sessions(overview)
            .iter()
            .all(|session| session.host_session_id.is_some())
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

/// Starts a session on `backend` in `folder`, with no opening prompt.
async fn start_on(client: &mut TestClient, backend: &str, folder: &Path) -> u64 {
    client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::new(backend)),
            cwd: text(folder),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap()
        .id
}

/// Queues `text` with `pictures` for `session`, as a phone does. The
/// message's id.
async fn enqueue(client: &mut TestClient, session: u64, text: &str, pictures: &[&str]) -> u64 {
    client
        .request::<SessionEnqueue>(&EnqueueMessageRequest {
            host_session_id: session,
            text: text.to_owned(),
            pictures: pictures.iter().map(|&id| id.to_owned()).collect(),
            once: None,
        })
        .await
        .unwrap()
        .message_id
}

/// The update menu's first choice installs the new Codex and ends this one,
/// so the submit key of a message typed there would lose the session and the
/// message. A message with a picture waits until a person has skipped the
/// menu and Codex is at its composer.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_while_codex_is_on_its_update_menu_waits_and_is_typed_once_it_is_ready() {
    let world = ClaudeWorld::new();
    let codex = FakeCodex::install(&world.dirs);
    codex.open_on_update_menu();
    let mut config = todays_backends(&world.dirs, &world.endpoint, &world.config);
    config.backends = vec![Arc::new(codex.backend()) as Arc<dyn AgentBackend>];
    let host = RunningHost::start(config);
    let mut client = world.client().await;
    let session = start_on(&mut client, "codex", &world.folder("update menu")).await;
    loop_until_log(&codex, |log| log["updateMenu"].is_array()).await;

    let key = HostSessionKey {
        host_session_id: session,
    };
    client.subscribe_keyed::<SessionMessages>(9, &key).await;
    let picture = png(3, 2);
    client
        .request::<SessionPicture>(&SessionPictureRequest {
            host_session_id: session,
            upload_id: "one".to_owned(),
            offset: 0,
            total_bytes: picture.len() as u64,
            body: Bytes(picture),
        })
        .await
        .unwrap();
    let message = enqueue(&mut client, session, "look at this", &["one"]).await;
    let stands = |messages: &Vec<ClientMessage>, state| {
        messages
            .iter()
            .find(|each| each.id == message && each.state == state)
            .map(|each| each.waits_for)
    };
    let waiting = next_on(&mut client, 9, |messages| {
        stands(messages, ClientMessageState::Queued).is_some()
    })
    .await;
    assert_eq!(
        stands(&waiting, ClientMessageState::Queued),
        Some(Some(MessageWait::NotStarted))
    );

    client.attach(1, session).await;
    client.type_into(1, b"2").await;
    next_on(&mut client, 9, |messages| {
        stands(messages, ClientMessageState::Sent).is_some()
    })
    .await;
    let log = loop_until_log(&codex, |log| {
        log["prompts"]
            .as_array()
            .is_some_and(|prompts| !prompts.is_empty())
    })
    .await;
    assert_eq!(
        log["updateMenu"],
        json!(["2"]),
        "the menu read the person's key alone"
    );
    assert_eq!(log["updated"], false);
    let prompts = log["prompts"].as_array().unwrap();
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    assert!(
        prompts[0].as_str().unwrap().contains("look at this"),
        "{prompts:?}"
    );
    assert_eq!(
        log["pastes"].as_array().map(Vec::len),
        Some(2),
        "the picture, then the text"
    );
    host.stop(HostStopReason::Stop).await;
}

/// An agent that reported itself ready to a host that has gone reports
/// nothing more until its next turn, so the next host waits for no report
/// before it types.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_taken_back_after_a_host_restart_takes_a_message_though_it_has_not_reported_since()
 {
    let world = ClaudeWorld::new();
    let codex = FakeCodex::install(&world.dirs);
    let agy = FakeAntigravity::install(&world.dirs);
    let start_host = || {
        let mut config = todays_backends(&world.dirs, &world.endpoint, &world.config);
        config.run = HostRun {
            keeper: floti_exe(),
            ..HostRun::default()
        };
        config.backends = vec![Arc::new(codex.backend()), Arc::new(agy.backend())];
        RunningHost::start(config)
    };
    let first = start_host();
    let mut client = world.client().await;
    let on_codex = start_on(&mut client, "codex", &world.folder("kept codex")).await;
    let on_agy = start_on(&mut client, "antigravity", &world.folder("kept agy")).await;
    loop_until_log(&codex, |log| log["listening"] == true).await;
    agy_log(&agy, |log| log["listening"] == true).await;
    drop(client);
    first.crash().await;

    let second = start_host();
    let mut client = world.client().await;
    for session in [on_codex, on_agy] {
        enqueue(&mut client, session, "carry on", &[]).await;
    }
    let took = |log: &Value| took(log, "carry on");
    eventually("both to take their message", || {
        (codex.logs().iter().any(took) && agy.logs().iter().any(took)).then_some(())
    })
    .await;
    second.stop(HostStopReason::Stop).await;
}

/// agy ends a turn that leaves a plan to review with a report that it is
/// blocked, and nothing after it, though its composer takes the next message.
#[tokio::test(flavor = "multi_thread")]
async fn an_agy_with_a_plan_to_review_is_idle_and_takes_messages_one_kept_over_a_host_restart_too()
{
    use SessionActivity::{Busy, Idle};
    let world = ClaudeWorld::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let start_host = || {
        let mut config = todays_backends(&world.dirs, &world.endpoint, &world.config);
        config.run = HostRun {
            keeper: floti_exe(),
            ..HostRun::default()
        };
        config.backends = vec![Arc::new(agy.backend())];
        RunningHost::start(config)
    };
    let first = start_host();
    let mut client = world.client().await;
    client.subscribe_quietly(8, "session:activity").await;
    let turn = world.folder("turns").join("turn");
    let plan = format!("/review while {}", turn.display());

    // The turn a message gave ends with a plan: the next message goes in.
    let session = start_on(&mut client, "antigravity", &world.folder("planning")).await;
    std::fs::write(&turn, "").unwrap();
    enqueue(&mut client, session, &plan, &[]).await;
    all_do(&mut client, &[(session, Busy)]).await;
    std::fs::remove_file(&turn).unwrap();
    all_do(&mut client, &[(session, Idle)]).await;
    enqueue(&mut client, session, "change the plan", &[]).await;
    agy_log(&agy, |log| took(log, "change the plan")).await;

    // One waits behind a turn that ends with a plan while no host is there.
    let session = start_on(&mut client, "antigravity", &world.folder("left alone")).await;
    std::fs::write(&turn, "").unwrap();
    enqueue(&mut client, session, &plan, &[]).await;
    all_do(&mut client, &[(session, Busy)]).await;
    enqueue(&mut client, session, "carry on", &[]).await;
    drop(client);
    first.crash().await;
    std::fs::remove_file(&turn).unwrap();
    let log = agy_log(&agy, |log| {
        log["reviews"] == 1 && !took(log, "change the plan")
    })
    .await;
    assert!(!took(&log, "carry on"), "{log:#}");

    let second = start_host();
    agy_log(&agy, |log| took(log, "carry on")).await;
    second.stop(HostStopReason::Stop).await;
}

/// Whether the agent whose run log is `log` took `text` as a turn. An agent
/// that reads a paste together with the submit key after it takes the key for
/// a line break at the end of the text, and the host's second press submits it.
fn took(log: &Value, text: &str) -> bool {
    log["prompts"].as_array().is_some_and(|prompts| {
        prompts
            .iter()
            .filter_map(Value::as_str)
            .any(|prompt| prompt.trim_end() == text)
    })
}

/// A Codex session in `folder` that has used a tool and rests after it, so
/// that its hook's record, which hears of no turn's end, says it works.
async fn rested_after_a_tool(client: &mut TestClient, codex: &FakeCodex, folder: &Path) -> u64 {
    std::fs::write(folder.join("note.txt"), "a note").unwrap();
    let session = start_on(client, "codex", folder).await;
    enqueue(client, session, "/act read note.txt", &[]).await;
    let log = codex_in(codex, folder, |log| log["turnsEnded"] == 1).await;
    let launch = PathBuf::from(log["launchDir"].as_str().unwrap());
    eventually("the host to keep that it rests", || {
        read_report(&launch).filter(|kept| kept.report.state == ReportState::Done)
    })
    .await;
    assert_eq!(read_status(&launch).unwrap().state, HookState::Working);
    session
}

/// The run log of the fake Codex in `folder`, once `found` picks it.
async fn codex_in(codex: &FakeCodex, folder: &Path, found: impl Fn(&Value) -> bool) -> Value {
    loop_until_log(codex, |log| {
        log["cwd"]
            .as_str()
            .is_some_and(|cwd| resolved(Path::new(cwd)) == folder)
            && found(log)
    })
    .await
}

/// Sends each session in `sessions` a message, and waits until the Codex in
/// its folder has it as a turn.
async fn each_takes_a_message(
    client: &mut TestClient,
    codex: &FakeCodex,
    sessions: &[(u64, &Path)],
) {
    for (session, folder) in sessions {
        enqueue(client, *session, "carry on", &[]).await;
        codex_in(codex, folder, |log| took(log, "carry on")).await;
    }
}

/// A host on `world` whose one backend is `codex`, its sessions in a keeper.
fn kept_codex_host(world: &ClaudeWorld, codex: &FakeCodex) -> RunningHost {
    let mut config = todays_backends(&world.dirs, &world.endpoint, &world.config);
    config.run = HostRun {
        keeper: floti_exe(),
        ..HostRun::default()
    };
    config.backends = vec![Arc::new(codex.backend())];
    RunningHost::start(config)
}

/// Waits until session `id` of each pair does what the pair says.
async fn all_do(client: &mut TestClient, wanted: &[(u64, SessionActivity)]) {
    next_on(client, 8, |states: &Vec<SessionActivityState>| {
        wanted.iter().all(|(id, activity)| {
            activity_of(states, *id).is_some_and(|state| state.activity == Some(*activity))
        })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_restart_keeps_what_each_codex_does_and_hears_of_a_turn_that_ended_meanwhile() {
    let world = ClaudeWorld::new();
    let codex = FakeCodex::install(&world.dirs);
    let first = kept_codex_host(&world, &codex);
    let mut client = world.client().await;
    client.subscribe_quietly(8, "session:activity").await;
    let folders = ["resting", "ending", "working"].map(|name| world.folder(name));
    let [resting_in, ending_in, working_in] = &folders;
    let resting = rested_after_a_tool(&mut client, &codex, resting_in).await;
    let ending = rested_after_a_tool(&mut client, &codex, ending_in).await;
    let working = rested_after_a_tool(&mut client, &codex, working_in).await;
    for (session, folder) in [(ending, ending_in), (working, working_in)] {
        let turn = folder.join("turn");
        std::fs::write(&turn, "").unwrap();
        let busy = format!("/busy while {}", turn.display());
        enqueue(&mut client, session, &busy, &[]).await;
    }
    use SessionActivity::{Busy, Idle};
    all_do(&mut client, &[(ending, Busy), (working, Busy)]).await;
    drop(client);
    first.crash().await;
    std::fs::remove_file(ending_in.join("turn")).unwrap();
    codex_in(&codex, ending_in, |log| log["turnsEnded"] == 2).await;

    let second = kept_codex_host(&world, &codex);
    let mut client = world.client().await;
    client.subscribe_quietly(8, "session:activity").await;
    all_do(
        &mut client,
        &[(resting, Idle), (ending, Idle), (working, Busy)],
    )
    .await;
    each_takes_a_message(
        &mut client,
        &codex,
        &[(resting, resting_in), (ending, ending_in)],
    )
    .await;
    std::fs::remove_file(working_in.join("turn")).unwrap();
    all_do(&mut client, &[(working, Idle)]).await;
    second.stop(HostStopReason::Stop).await;
}

/// A keeper outlives every update until it holds nothing, so one from before
/// keepers told a status goes on under newer hosts.
#[tokio::test(flavor = "multi_thread")]
async fn a_keeper_that_tells_no_status_leaves_it_to_what_the_last_host_kept() {
    let world = ClaudeWorld::new();
    let codex = FakeCodex::install(&world.dirs);
    let marker = world.dirs.data.join(TEST_KEEPER_LINK_VERSION);
    std::fs::write(&marker, "none").unwrap();
    let first = kept_codex_host(&world, &codex);
    let mut client = world.client().await;
    let resting_in = world.folder("resting");
    let unkept_in = world.folder("not kept");
    let resting = rested_after_a_tool(&mut client, &codex, &resting_in).await;
    let unkept = rested_after_a_tool(&mut client, &codex, &unkept_in).await;
    drop(client);
    first.crash().await;
    std::fs::remove_file(&marker).unwrap();
    // As a host from before hosts kept one leaves it.
    let log = codex_in(&codex, &unkept_in, |_| true).await;
    let launch = PathBuf::from(log["launchDir"].as_str().unwrap());
    std::fs::remove_file(launch.join(REPORT_FILE)).unwrap();

    let second = kept_codex_host(&world, &codex);
    let mut client = world.client().await;
    client.subscribe_quietly(8, "session:activity").await;
    // With nothing kept, its hook's record is all there is.
    all_do(
        &mut client,
        &[
            (resting, SessionActivity::Idle),
            (unkept, SessionActivity::Busy),
        ],
    )
    .await;
    each_takes_a_message(&mut client, &codex, &[(resting, &resting_in)]).await;
    second.stop(HostStopReason::Stop).await;
}

/// The Antigravity sessions an overview lists.
fn agy_sessions(overview: &SessionsOverview) -> Vec<&LiveSession> {
    overview
        .sessions
        .iter()
        .filter(|session| session.backend == BackendId::new("antigravity"))
        .collect()
}

/// The fake agy's run log that `found` picks, polled up to the patience.
async fn agy_log(agy: &FakeAntigravity, found: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(log) = agy.logs().into_iter().find(|log| found(log)) {
            return log;
        }
        assert!(
            Instant::now() < deadline,
            "no run of the fake agy matched in time: {:#?}",
            agy.logs()
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agy_started_outside_floti_is_listed_from_when_its_tui_opens_until_it_exits() {
    let world = ClaudeWorld::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let outside_folder = world.folder("outside agy");
    let hosted_folder = world.folder("hosted agy");
    let mut config = todays_backends(&world.dirs, &world.endpoint, &world.config);
    config
        .backends
        .retain(|backend| backend.id() != &BackendId::new("antigravity"));
    config
        .backends
        .push(Arc::new(agy.backend()) as Arc<dyn AgentBackend>);
    let host = RunningHost::start(config);
    let mut client = world.client().await;
    let first: SessionsOverview = match client.subscribe_on(9, "sessions:overview").await {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("no snapshot: {other:?}"),
    };
    assert!(agy_sessions(&first).is_empty(), "{first:?}");

    // Started in a terminal of its own, outside the host: its TUI is open
    // and nobody has typed a prompt.
    let outside = agy.start_outside(&outside_folder);
    let log = agy_log(&agy, |log| log["listening"] == true).await;
    let conversation = log["conversation"].as_str().unwrap().to_owned();
    assert!(log["prompts"].as_array().is_none_or(Vec::is_empty));
    let lock = agy.presence_lock(&conversation);
    if floti_host::platform::file_holders::FileHolders::holders(
        &floti_host::platform::file_holders::Native,
        &lock,
    ) == Knowable::Unknown
    {
        // This OS cannot say who holds a file yet: agy's sessions are
        // Unknown, and none is listed rather than one guessed.
        let overview: SessionsOverview = match client.subscribe_on(10, "sessions:overview").await {
            Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
            other => panic!("no snapshot: {other:?}"),
        };
        assert!(agy_sessions(&overview).is_empty(), "{overview:?}");
        outside.quit();
        host.stop(HostStopReason::Stop).await;
        return;
    }

    // Listed with the folder it started in, from agy's conversation
    // metadata, which agy writes as it creates the conversation.
    let listed = next_on(&mut client, 9, |overview: &SessionsOverview| {
        let agy = agy_sessions(overview);
        agy.len() == 1 && agy[0].cwd.is_some()
    })
    .await;
    let session = agy_sessions(&listed)[0];
    assert_eq!(session.host_session_id, None);
    assert_eq!(session.key.as_deref(), Some(conversation.as_str()));
    assert_eq!(
        session.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    assert_eq!(session.shared_process, None, "its own process");
    assert_eq!(session.details_pending, None);
    assert_eq!(
        std::fs::canonicalize(session.cwd.as_deref().unwrap()).unwrap(),
        std::fs::canonicalize(&outside_folder).unwrap(),
        "the folder it started in"
    );

    // An agy session the host runs is listed once, as the host's: its own
    // presence lock is claimed, not listed again.
    let hosted = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::new("antigravity")),
            cwd: text(&hosted_folder),
            opening_prompt: Some("plan the release".to_owned()),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    let listed = next_on(&mut client, 9, |overview: &SessionsOverview| {
        let agy = agy_sessions(overview);
        agy.len() == 2
            && agy.iter().any(|session| {
                session.host_session_id == Some(hosted.id) && session.conversation_id.is_some()
            })
    })
    .await;
    let others: Vec<_> = agy_sessions(&listed)
        .into_iter()
        .filter(|session| session.host_session_id.is_none())
        .collect();
    assert_eq!(others.len(), 1, "{listed:#?}");
    assert_eq!(others[0].key.as_deref(), Some(conversation.as_str()));

    // It exits, lets its lock go and leaves the list; its file stays.
    outside.quit();
    next_on(&mut client, 9, |overview: &SessionsOverview| {
        agy_sessions(overview)
            .iter()
            .all(|session| session.host_session_id.is_some())
    })
    .await;
    assert!(lock.exists(), "agy leaves its presence file behind");
    host.stop(HostStopReason::Stop).await;
}

/// The fake Codex's run log that `found` picks, polled up to the patience.
async fn loop_until_log(codex: &FakeCodex, found: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(log) = codex.logs().into_iter().find(|log| found(log)) {
            return log;
        }
        assert!(
            Instant::now() < deadline,
            "no run of the fake codex matched in time: {:#?}",
            codex.logs()
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_background_session_is_listed_as_one_opened_in_a_tab_through_attach_and_stopped_through_stop()
 {
    let world = ClaudeWorld::new();
    let sessions = world.config.join("sessions");
    let folder = world.folder("survival");
    std::fs::create_dir_all(&sessions).unwrap();
    // `claude --bg`'s record, for a process that is running: this test's own.
    let pid = std::process::id();
    let record = sessions.join(format!("{pid}.json"));
    std::fs::write(
        &record,
        json!({
            "pid": pid,
            "sessionId": "84fd6118-da77-41ec-a7f6-bfbfe678140c",
            "cwd": text(&folder),
            "startedAt": now_ms(),
            "version": "2.1.346",
            "kind": "bg",
            "entrypoint": "cli",
            "name": "survival-overhaul 3",
            "jobId": "84fd6118",
            "status": "idle",
            "statusUpdatedAt": now_ms(),
            "unwatched": true,
        })
        .to_string(),
    )
    .unwrap();

    let host = world.host();
    let mut client = world.client().await;
    let first: SessionsOverview = match client.subscribe_on(9, "sessions:overview").await {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("no snapshot: {other:?}"),
    };
    assert_eq!(first.sessions.len(), 1, "{first:?}");
    assert_eq!(first.sessions[0].host_session_id, None);
    assert_eq!(
        first.sessions[0].background,
        Some(BackgroundSession {
            job_id: "84fd6118".into(),
            attached: false,
        })
    );

    // A job no record names is refused, and nothing runs.
    let request = |job: &str| BackgroundSessionRequest {
        backend: BackendId::claude_code(),
        job_id: job.into(),
    };
    let refused = client
        .request::<SessionStopBackground>(&request("0000dead"))
        .await
        .unwrap_err();
    assert!(refused.message.contains("no longer running"), "{refused:?}");

    // Open: a session in its folder, named as its record names it, running the
    // agent's own attach, which shows it as watched.
    let opened = client
        .request::<SessionOpenBackground>(&OpenBackgroundRequest {
            backend: BackendId::claude_code(),
            job_id: "84fd6118".into(),
            cols: 100,
            rows: 30,
        })
        .await
        .unwrap();
    assert_eq!(opened.cwd, text(&folder));
    assert_eq!(opened.name, "survival-overhaul 3");
    let attach = world.run(|argv| argv.first().map(String::as_str) == Some("attach"));
    assert_eq!(attach["attached"], "84fd6118");
    assert_eq!(argv_of(&attach), ["attach", "84fd6118"]);
    next_on(&mut client, 9, |overview: &SessionsOverview| {
        overview.sessions.iter().any(|session| {
            session
                .background
                .as_ref()
                .is_some_and(|background| background.attached)
        })
    })
    .await;

    // Stop: the agent's own stop, and it leaves the lists.
    client
        .request::<SessionStopBackground>(&request("84fd6118"))
        .await
        .unwrap();
    assert!(!record.exists(), "the stop ran");
    next_on(&mut client, 9, |overview: &SessionsOverview| {
        overview
            .sessions
            .iter()
            .all(|session| session.background.is_none())
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_whose_agent_keeps_no_records_is_listed_with_its_activity_unknown() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let mut client = TestClient::connect(&endpoint, TERMINAL).await;
    client.subscribe_on(8, "session:activity").await;
    let session = client
        .request::<SessionStart>(&start_request(&dirs.folder("a project")))
        .await
        .unwrap();
    let states: Vec<SessionActivityState> =
        next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
            activity_of(states, session.id).is_some()
        })
        .await;
    let state = activity_of(&states, session.id).unwrap();
    assert_eq!(state.activity, None);
    assert_eq!(state.waiting_for, None);
    host.stop(HostStopReason::Stop).await;
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn b64(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

/// Whether `bytes` hold `part` as one unbroken run.
fn holds(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_with_no_records_reports_its_status_in_osc_7501_and_its_bytes_reach_clients_untouched()
 {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let trigger = dirs.folder("trigger").join("second half");
    // One report in two writes: the first half at start, the rest once the
    // trigger file is there.
    let working = b"\x1b]7501;state=working:app=build\x1b\\";
    let (first, second) = working.split_at(15);
    let print_first = format!("--fake-print={}", hex(first));
    let print_on = format!("--fake-print-on={}", text(&trigger));
    let host = RunningHost::start(fake_config(
        &dirs,
        &endpoint,
        &agent,
        &[&print_first, &print_on],
    ));
    let mut client = TestClient::connect(&endpoint, TERMINAL).await;
    client.subscribe_on(8, "session:activity").await;
    let session = client
        .request::<SessionStart>(&start_request(&dirs.folder("a project")))
        .await
        .unwrap();
    let id = session.id;
    let activity = |states: &Vec<SessionActivityState>| activity_of(states, id).cloned();

    // Attached, and the screen drawn, before the rest of the report comes.
    client.attach(1, id).await;
    client.read_stream_until(1, |bytes| !bytes.is_empty()).await;
    let partial = trigger.with_extension("partial");
    std::fs::write(&partial, hex(second)).unwrap();
    std::fs::rename(&partial, &trigger).unwrap();
    let states = next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        activity(states).is_some_and(|state| state.activity == Some(SessionActivity::Busy))
    })
    .await;
    assert_eq!(activity(&states).unwrap().message, None);

    let blocked = format!(
        "\x1b]7501;state=blocked:kind=permission:msg={}\x07",
        b64("Apply the patch?")
    );
    client
        .type_into(
            1,
            format!("/print {}\r", hex(blocked.as_bytes())).as_bytes(),
        )
        .await;
    let states = next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        activity(states).is_some_and(|state| state.activity == Some(SessionActivity::Waiting))
    })
    .await;
    assert_eq!(
        activity(&states).unwrap().waiting_for.as_deref(),
        Some("permission prompt")
    );

    // Screen text that looks like a status, a state the protocol does not
    // have and a malformed report change nothing; the error after them does.
    let noise: [&[u8]; 3] = [
        b"working | Waiting for permission | error | ",
        b"\x1b]7501;state=sleeping\x1b\\",
        b"\x1b]7501;state=idle:broken\x07",
    ];
    for bytes in noise {
        client
            .type_into(1, format!("/print {}\r", hex(bytes)).as_bytes())
            .await;
    }
    let long = "e".repeat(260);
    let error = format!("\x1b]7501;state=error:msg={}\x1b\\", b64(&long));
    client
        .type_into(1, format!("/print {}\r", hex(error.as_bytes())).as_bytes())
        .await;
    let states = next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        let now = activity(states).and_then(|state| state.activity);
        assert!(
            matches!(now, Some(SessionActivity::Waiting | SessionActivity::Error)),
            "only the error moves it: {states:?}"
        );
        now == Some(SessionActivity::Error)
    })
    .await;
    assert_eq!(
        activity(&states).unwrap().message,
        Some("e".repeat(200)),
        "the program's message, cut to 200 characters"
    );

    let clear = b"\x1b]7501;state=clear\x07";
    client
        .type_into(1, format!("/print {}\r", hex(clear)).as_bytes())
        .await;
    let _ = next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        activity(states).is_some_and(|state| state.activity.is_none())
    })
    .await;

    // The terminal carried every report as the program wrote it. Plain
    // text is left out: a Windows pseudoconsole draws text again its own
    // way, before the host reads anything.
    let bytes = client
        .read_stream_until(1, |bytes| holds(bytes, clear))
        .await;
    for part in [working.as_slice(), blocked.as_bytes(), error.as_bytes()]
        .into_iter()
        .chain(noise.into_iter().skip(1))
    {
        assert!(
            holds(&bytes, part),
            "{:?} did not reach the client whole",
            String::from_utf8_lossy(part)
        );
    }

    client.type_into(1, b"/exit\r").await;
    let _ = next_on(&mut client, 8, |states: &Vec<SessionActivityState>| {
        activity(states).is_none()
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

/// Where `needle` first occurs in `bytes`, after `from`.
fn find(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

/// How many times `needle` occurs in `bytes`.
fn count(bytes: &[u8], needle: &[u8]) -> usize {
    bytes
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

/// `bytes` from the first `start` to the end of the first `end` after it.
fn between<'a>(bytes: &'a [u8], start: &[u8], end: &[u8]) -> &'a [u8] {
    let from = find(bytes, start, 0).expect("the start");
    let to = find(bytes, end, from).expect("the end") + end.len();
    &bytes[from..to]
}

#[tokio::test(flavor = "multi_thread")]
async fn s10_a_client_that_falls_behind_skips_to_the_current_screen_while_the_session_and_others_go_on()
 {
    const SCREEN: u64 = 1;
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let mut typist = TestClient::connect(&endpoint, TERMINAL).await;
    let session: SessionRecord = typist
        .request::<SessionStart>(&start_request(&dirs.folder("a project")))
        .await
        .unwrap();
    let mut watcher = TestClient::connect(&endpoint, TERMINAL).await;
    let mut slow = TestClient::connect(&endpoint, TERMINAL).await;
    slow.withhold_credit();
    // As slow, and following the terminal.
    let mut follower = TestClient::connect(&endpoint, TERMINAL).await;
    follower.withhold_credit();
    follower
        .follow(SCREEN, session.id, TerminalFollow::default())
        .await;
    let (_, begun) = follower.next_state(SCREEN).await;
    // Each is attached before anything is typed: its screen comes first, and
    // a client attached after the echo would have it in that screen rather
    // than in its output, and not the same bytes as the others.
    for client in [&mut typist, &mut watcher, &mut slow] {
        client.attach(SCREEN, session.id).await;
        client
            .read_stream_until(SCREEN, |bytes| bytes.starts_with(b"\x1bc"))
            .await;
    }
    typist.type_into(SCREEN, b"before\r").await;
    for client in [&mut typist, &mut watcher, &mut slow] {
        client
            .read_stream_until(SCREEN, |bytes| find(bytes, b"echo: before", 0).is_some())
            .await;
    }

    // Far more than the slow client has credit for, and than the host keeps
    // for it, in floods the clients that keep up take one at a time: each is
    // well inside what the host keeps for a client, so only a client that
    // stops taking output falls behind. The slow one takes nothing more, and
    // does not even read its socket, as on a link that stalled.
    const FLOODS: usize = 16;
    let mut searched = [0usize; 2];
    for flood in 1..=FLOODS {
        typist.type_into(SCREEN, b"/flood 5000\r").await;
        // The session never waits on the slow client: it writes all of it.
        // The typist and the watcher are read in turns, each granting credit
        // as it reads.
        let mut ended = [false; 2];
        while ended.contains(&false) {
            for (at, client) in [&mut typist, &mut watcher].into_iter().enumerate() {
                if ended[at] {
                    continue;
                }
                client.read_more(SCREEN).await;
                let bytes = client.stream_bytes(SCREEN);
                if let Some(done) = find(bytes, b"flood done", searched[at]) {
                    ended[at] = true;
                    searched[at] = done + 1;
                } else {
                    searched[at] = bytes.len().saturating_sub(b"flood done".len());
                }
            }
        }
        assert_eq!(
            count(typist.stream_bytes(SCREEN), b"flood done"),
            flood,
            "the typist took each flood to its end"
        );
    }
    let before_grant = slow
        .read_stream_until(SCREEN, |bytes| bytes.len() >= 200 * 1024)
        .await
        .len();
    assert!(
        count(slow.stream_bytes(SCREEN), b"flood done") < FLOODS,
        "the slow client had no credit for the end"
    );

    // Once it grants again, it is sent a reset and the screen as it is now,
    // which ends with the last flood's last line, and then what comes next.
    slow.grant_withheld().await;
    let caught_up = slow
        .read_stream_until(SCREEN, |bytes| {
            find(bytes, b"\x1bc", before_grant)
                .is_some_and(|reset| find(bytes, b"flood done", reset).is_some())
        })
        .await;
    typist.type_into(SCREEN, b"after\r").await;
    for client in [&mut typist, &mut watcher, &mut slow] {
        client
            .read_stream_until(SCREEN, |bytes| find(bytes, b"echo: after", 0).is_some())
            .await;
    }

    // The one that follows is told its terminal starts over, and is given it
    // once.
    follower.grant_withheld().await;
    let (at, state, fill) = loop {
        // It was told as well when the typist's terminal took over answering.
        let (at, state) = follower.next_state(SCREEN).await;
        if let Some(fill) = state.fill {
            break (at, state, fill);
        }
    };
    assert_eq!(fill.kind, TerminalFillKind::Whole);
    assert_eq!(state.position.run, begun.position.run);
    assert!(state.position.offset > begun.position.offset + 1024 * 1024);
    let bytes = follower
        .read_stream_until(SCREEN, |bytes| find(bytes, b"echo: after", at).is_some())
        .await;
    assert!(bytes[at..].starts_with(b"\x1bc"));
    assert_eq!(count(&bytes[at..], b"\x1bc"), 1);

    // It skipped what it fell behind on; the other clients got every byte,
    // the same bytes.
    let typed = typist.stream_bytes(SCREEN);
    let watched = watcher.stream_bytes(SCREEN);
    assert!(
        caught_up.len() + 1024 * 1024 < between(typed, b"echo: before", b"echo: after").len(),
        "the slow client was sent {} bytes of {}",
        caught_up.len(),
        typed.len()
    );
    assert_eq!(
        between(typed, b"echo: before", b"echo: after"),
        between(watched, b"echo: before", b"echo: after"),
        "the watching client got every byte the typing one did"
    );

    typist
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id,
            force: true,
        })
        .await
        .unwrap();
    host.stop(HostStopReason::Stop).await;
}

/// Has the session `typist` has open on `stream` print `lines` coloured lines,
/// in pieces a client that reads keeps up with.
async fn paint(typist: &mut TestClient, stream: u64, lines: u32) {
    for from in (0..lines).step_by(1_000) {
        let to = (from + 1_000).min(lines);
        let had = typist.stream_bytes(stream).len();
        typist
            .type_into(stream, format!("/paint {from} {to}\r").as_bytes())
            .await;
        let done = format!("painted {to}");
        while find(typist.stream_bytes(stream), done.as_bytes(), had).is_none() {
            typist.read_more(stream).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_coloured_history_arrives_once_while_the_session_writes_on() {
    const SCREEN: u64 = 1;
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let mut typist = TestClient::connect(&endpoint, TERMINAL).await;
    let session: SessionRecord = typist
        .request::<SessionStart>(&start_request(&dirs.folder("a project")))
        .await
        .unwrap();
    typist.attach(SCREEN, session.id).await;
    paint(&mut typist, SCREEN, 10_000).await;

    // A client on a slow link has had only its first credit's worth of the
    // screen when the session writes more.
    let mut slow = TestClient::connect(&endpoint, TERMINAL).await;
    slow.withhold_credit();
    slow.attach(SCREEN, session.id).await;
    slow.read_stream_until(SCREEN, |bytes| bytes.len() >= 200 * 1024)
        .await;
    typist.type_into(SCREEN, b"meanwhile\r").await;
    typist
        .read_stream_until(SCREEN, |bytes| find(bytes, b"echo: meanwhile", 0).is_some())
        .await;
    slow.grant_withheld().await;
    typist.type_into(SCREEN, b"after\r").await;
    let bytes = slow
        .read_stream_until(SCREEN, |bytes| find(bytes, b"echo: after", 0).is_some())
        .await;
    assert!(
        bytes.len() > 1024 * 1024 + 256 * 1024,
        "the screen is more than the host holds for a client: {} bytes",
        bytes.len()
    );
    assert_eq!(count(&bytes, b"\x1bc"), 1, "the screen was begun once");
    assert_eq!(count(&bytes, b"echo: meanwhile"), 1);
    host.stop(HostStopReason::Stop).await;
}

/// Everything on the host's screen of `session` and above it, without its
/// blanks, as a client that comes now is sent it.
async fn all_text(endpoint: &Endpoint, session: u64) -> String {
    const SCREEN: u64 = 1;
    let mut client = TestClient::connect_phone(endpoint, TERMINAL).await;
    client
        .follow(SCREEN, session, TerminalFollow::default())
        .await;
    let (_, state) = client.next_state(SCREEN).await;
    let fill = state.fill.expect("a screen comes first");
    assert_eq!(fill.kind, TerminalFillKind::Whole);
    let bytes = client
        .read_stream_until(SCREEN, |bytes| bytes.len() as u64 >= fill.bytes)
        .await;
    let mut screen = Screen::new(TermSize::new(state.cols, state.rows));
    screen.feed(&bytes);
    screen.text(usize::MAX).concat().replace(' ', "")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_of_another_size_keeps_each_line_that_scrolled_off_once_and_in_order() {
    const LINES: u32 = 200;
    // A painted line takes 61 columns, so it wraps at 50 and not at 80.
    let changes: [&[(u16, u16)]; 9] = [
        &[(80, 36), (50, 44), (100, 52)],
        // From a phone held upright to a window.
        &[(50, 45), (120, 45)],
        &[(50, 45), (120, 36)],
        &[(50, 45), (120, 52)],
        // A line that the screen's top cuts.
        &[(50, 23), (50, 30)],
        &[(50, 24), (50, 31)],
        // Narrower and shorter.
        &[(50, 24)],
        &[(50, 18)],
        &[(80, 18)],
    ];
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let mut desk = TestClient::connect(&endpoint, TERMINAL).await;
    let folder = dirs.folder("a project");
    let mut expected: String = (0..LINES)
        .map(|n| format!("paint{n:05}{}", "word".repeat(10)))
        .collect();
    expected.push_str(&format!("painted{LINES}"));

    let mut wrong = Vec::new();
    for (stream, sizes) in (1..).zip(changes) {
        let session: SessionRecord = desk
            .request::<SessionStart>(&start_request(&folder))
            .await
            .unwrap();
        desk.attach(stream, session.id).await;
        paint(&mut desk, stream, LINES).await;
        for &(cols, rows) in sizes {
            desk.request::<SessionResize>(&SessionResizeRequest {
                id: session.id,
                cols,
                rows,
            })
            .await
            .unwrap();
            // What a pseudoconsole draws for the new size comes before what
            // the program writes in it.
            let settled = format!("settled at {cols} by {rows}");
            desk.type_into(stream, format!("{settled}\r").as_bytes())
                .await;
            let echo = format!("echo: {settled}");
            desk.read_stream_until(stream, |bytes| find(bytes, echo.as_bytes(), 0).is_some())
                .await;
            let text = all_text(&endpoint, session.id).await;
            let numbers: Vec<_> = text
                .split("paint0")
                .skip(1)
                .filter_map(|line| line.get(..4)?.parse::<u32>().ok())
                .collect();
            if numbers.len() != LINES as usize || !text.contains(&expected) {
                let missing: Vec<_> = (0..LINES).filter(|n| !numbers.contains(n)).collect();
                let last = (cols, rows);
                wrong.push(format!(
                    "{sizes:?} at {last:?}: {} lines, without {missing:?}",
                    numbers.len()
                ));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_follows_is_told_the_size_and_who_answers_and_takes_up_where_it_left() {
    const SCREEN: u64 = 1;
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let mut desk = TestClient::connect(&endpoint, TERMINAL).await;
    let session: SessionRecord = desk
        .request::<SessionStart>(&start_request(&dirs.folder("a project")))
        .await
        .unwrap();
    desk.attach(SCREEN, session.id).await;
    paint(&mut desk, SCREEN, 200).await;

    // The visible screen, then the history it left out.
    let mut phone = TestClient::connect_phone(&endpoint, TERMINAL).await;
    let screen_first = TerminalFollow {
        from: None,
        screen_first: true,
    };
    phone.follow(SCREEN, session.id, screen_first.clone()).await;
    let (_, state) = phone.next_state(SCREEN).await;
    let fill = state.fill.expect("a screen comes first");
    assert_eq!(fill.kind, TerminalFillKind::Screen);
    assert!(!state.answers, "the computer's terminal answers");
    let history = phone.read_history(SCREEN).await;
    let screen = &phone.stream_bytes(SCREEN)[..usize::try_from(fill.bytes).unwrap()];
    assert!(find(screen, b"paint 00199", 0).is_some());
    assert!(find(screen, b"paint 00000", 0).is_none());
    assert!(find(&history, b"paint 00000", 0).is_some());
    assert!(find(&history, b"paint 00199", 0).is_some());

    // The computer changes the size, then goes.
    desk.request::<SessionResize>(&SessionResizeRequest {
        id: session.id,
        cols: 100,
        rows: 30,
    })
    .await
    .unwrap();
    let (_, state) = phone.next_state(SCREEN).await;
    assert_eq!((state.cols, state.rows, state.fill), (100, 30, None));
    desk.type_into(SCREEN, b"settled\r").await;
    phone
        .read_stream_until(SCREEN, |bytes| find(bytes, b"echo: settled", 0).is_some())
        .await;
    drop(desk);
    let (at, state) = phone.next_state(SCREEN).await;
    assert!(state.answers, "only the phone is left to answer");
    assert_eq!((state.cols, state.rows, state.fill), (100, 30, None));

    // Its connection ends, and the session writes on.
    let left = TerminalPosition {
        offset: state.position.offset + (phone.stream_bytes(SCREEN).len() - at) as u64,
        run: state.position.run,
    };
    drop(phone);
    let mut desk = TestClient::connect(&endpoint, TERMINAL).await;
    desk.attach(SCREEN, session.id).await;
    desk.type_into(SCREEN, b"away\r").await;
    desk.read_stream_until(SCREEN, |bytes| find(bytes, b"echo: away", 0).is_some())
        .await;

    let mut phone = TestClient::connect_phone(&endpoint, TERMINAL).await;
    let from = |position: TerminalPosition| TerminalFollow {
        from: Some(position),
        ..screen_first.clone()
    };
    phone.follow(SCREEN, session.id, from(left.clone())).await;
    let (_, state) = phone.next_state(SCREEN).await;
    let fill = state.fill.expect("what it missed comes first");
    assert_eq!(fill.kind, TerminalFillKind::Missed);
    assert_eq!(state.position.offset, left.offset + fill.bytes);
    let missed = phone
        .read_stream_until(SCREEN, |bytes| bytes.len() as u64 >= fill.bytes)
        .await;
    assert!(find(&missed, b"echo: away", 0).is_some());
    assert!(find(&missed, b"paint", 0).is_none(), "none of it again");

    // A place in another run is nobody's here.
    let elsewhere = TerminalPosition {
        run: "another run".to_owned(),
        ..left
    };
    phone.follow(2, session.id, from(elsewhere)).await;
    let (_, state) = phone.next_state(2).await;
    assert_eq!(
        state.fill.map(|fill| fill.kind),
        Some(TerminalFillKind::Screen)
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_the_latest_of_a_clients_streams_on_a_session_leaves_the_answering_to_another() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(fake_config(&dirs, &endpoint, &agent, &[]));
    let mut desk = TestClient::connect(&endpoint, TERMINAL).await;
    let session: SessionRecord = desk
        .request::<SessionStart>(&start_request(&dirs.folder("a project")))
        .await
        .unwrap();
    for stream in [1, 2] {
        desk.follow(stream, session.id, TerminalFollow::default())
            .await;
        assert!(desk.next_state(stream).await.1.answers);
    }
    let mut phone = TestClient::connect_phone(&endpoint, TERMINAL).await;
    phone.follow(1, session.id, TerminalFollow::default()).await;
    assert!(!phone.next_state(1).await.1.answers);

    // The older stream is still open, and is nobody's terminal any more.
    desk.send(&Message::StreamClose(StreamClose {
        stream: 2,
        reason: None,
    }))
    .await;
    assert!(phone.next_state(1).await.1.answers);
    host.stop(HostStopReason::Stop).await;
}
