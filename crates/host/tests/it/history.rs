//! History and the transcript archive through a real host on its socket:
//! the start-up pass, a conversation that ends in the host, the index and
//! every subscriber to it, the archive's ceiling, and a host with no backend
//! that keeps history. The index, the archive and a pass over Claude Code's
//! history on their own are unit tests in `history`.
//!
//! Every folder is temporary: the data folder with `floti.db`, the home and
//! the agent's config folder in it. No agent runs; the transcripts are
//! written as Claude Code writes them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use floti_host::history::archive;
use floti_host::platform::process_tree::Native as NativeTree;
use floti_host::server::{HostConfig, HostRun};
use floti_host::testkit::{
    FakeAntigravity, FakeCodex, FakePi, PATIENCE, RunningHost, TestClient, TestDirs, floti_exe,
};
use floti_protocol::channel::from_payload;
use floti_protocol::channels::host::{HostStop, HostStopReason, HostStopRequest};
use floti_protocol::channels::sessions::{
    ArchiveChanged, ArchiveConversation, ArchiveSessionState, ArchiveStats, BlockBody,
    ConversationSnapshot, HistoryChanged, HistoryPage, HistoryProjects, HistoryPrompts,
    HistoryQuery, HistoryRefresh, HistoryRename, HistoryResume, HistorySessionRef, HistorySessions,
    HistorySummary, HostSessionKey, ReadArchiveStats, ReadHistorySummary,
    RenameHistorySessionRequest, RestoreSessionsRequest, ResumeSessionRequest, SessionCommands,
    SessionConversation, SessionList, SessionRestorable, SessionRestore, SessionStart,
    SessionToRestore, StartSessionRequest,
};
use floti_protocol::{BackendId, EventChannel, Message, Payload};
use serde_json::{Value, json};

use crate::common::paths::resolved;

fn ids(page: &HistoryPage) -> Vec<&str> {
    page.sessions
        .iter()
        .map(|session| session.session_id.as_str())
        .collect()
}

/// A home with Claude Code's config folder in it, and a data folder.
struct Claude {
    dirs: TestDirs,
    config: PathBuf,
}

impl Claude {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let config = dirs.home.join(".claude");
        std::fs::create_dir_all(config.join("projects")).unwrap();
        Self { dirs, config }
    }

    fn backend(&self) -> ClaudeCodeBackend {
        ClaudeCodeBackend::new(
            ClaudeCodeSettings {
                search_first: Vec::new(),
                program: "claude".into(),
                leading_args: Vec::new(),
                config_dir: self.config.clone(),
                pass_config_dir: true,
                sign_in_var: None,
            },
            Arc::new(NativeTree),
        )
    }

    fn project(&self, name: &str) -> PathBuf {
        self.dirs.folder(name)
    }

    /// Writes a transcript under `projects/<folder>/`, rows as the CLI writes
    /// them, all from `cwd`, and appends each user row to `history.jsonl`,
    /// as the CLI records every prompt submitted.
    fn transcript(
        &self,
        folder: &str,
        id: &str,
        cwd: &Path,
        rows: &[(&str, &str, u64, &str)],
    ) -> PathBuf {
        let dir = self.config.join("projects").join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{id}.jsonl"));
        let text: String = rows
            .iter()
            .map(|(kind, uuid, at, text)| transcript_row(kind, uuid, cwd, *at, text))
            .collect();
        std::fs::write(&file, text).unwrap();
        for (_, _, at, text) in rows.iter().filter(|(kind, ..)| *kind == "user") {
            self.prompt(id, cwd, *at, text);
        }
        file
    }

    /// The prompt record.
    fn history_file(&self) -> PathBuf {
        self.config.join("history.jsonl")
    }

    /// Appends one prompt to the prompt record, as the CLI writes it.
    fn prompt(&self, id: &str, cwd: &Path, at: u64, text: &str) {
        self.append_history(&history_line(id, cwd, at, text));
    }

    fn append_history(&self, text: &str) {
        use std::io::Write as _;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.history_file())
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    fn config(&self) -> HostConfig {
        HostConfig {
            run: Default::default(),
            folders: self.dirs.folders(),
            endpoint: self.dirs.endpoint(),
            backends: vec![Arc::new(self.backend()) as Arc<dyn AgentBackend>],
            inherited_env: Vec::new(),
        }
    }

    /// A host whose Claude Code runs the fake `claude`
    /// (`test/fake-agents/claude-code.mjs`) under Node, keeping its records
    /// in this world's config folder as the CLI does.
    fn hosting_config(&self) -> HostConfig {
        let script = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("test")
            .join("fake-agents")
            .join("claude-code.mjs");
        let backend = ClaudeCodeBackend::new(
            ClaudeCodeSettings {
                search_first: Vec::new(),
                program: floti_host::testkit::node().into(),
                leading_args: vec![script.into_os_string()],
                config_dir: self.config.clone(),
                pass_config_dir: true,
                sign_in_var: None,
            },
            Arc::new(NativeTree),
        );
        HostConfig {
            inherited_env: std::env::vars_os().collect(),
            backends: vec![Arc::new(backend) as Arc<dyn AgentBackend>],
            ..self.config()
        }
    }
}

const ONE: &str = "11111111-1111-4111-8111-111111111111";
const TWO: &str = "22222222-2222-4222-8222-222222222222";

fn uuid(n: u64) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}

/// One transcript row as the CLI writes it. A `thinking` row is the
/// agent's row for one thinking block, with its signature.
fn transcript_row(kind: &str, uuid: &str, cwd: &Path, at_ms: u64, text: &str) -> String {
    let (kind, content) = match kind {
        "assistant" => (kind, json!([{ "type": "text", "text": text }])),
        "thinking" => (
            "assistant",
            json!([{ "type": "thinking", "thinking": text, "signature": "EqoBCkgIBxABGAIiQ" }]),
        ),
        _ => (kind, json!(text)),
    };
    let row = json!({
        "type": kind,
        "uuid": uuid,
        "sessionId": "ignored-for-the-file-name",
        "cwd": cwd.display().to_string(),
        "timestamp": iso(at_ms),
        "message": { "role": kind, "content": content },
    });
    format!("{row}\n")
}

fn history_line(id: &str, cwd: &Path, at_ms: u64, text: &str) -> String {
    let row = json!({
        "display": text,
        "pastedContents": {},
        "timestamp": at_ms,
        "project": cwd.display().to_string(),
        "sessionId": id,
    });
    format!("{row}\n")
}

fn iso(ms: u64) -> String {
    let (secs, millis) = (ms / 1000, ms % 1000);
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

const T0: u64 = 1_760_000_000_000;

/// `len` characters deflate cannot shorten much, different for each `seed`,
/// so a conversation's stored size stays near its raw size.
fn incompressible(seed: u64, len: usize) -> String {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (0..len)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            char::from(b'!' + ((state >> 33) % 94) as u8)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Through the host
// ---------------------------------------------------------------------------

/// The next event on `subscription`, within the test's patience.
async fn event_on(client: &mut TestClient, subscription: u64) -> Payload {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == subscription => {
                return event.payload;
            }
            Some(_) => {}
            None => panic!("no event on subscription {subscription} within {PATIENCE:?}"),
        }
    }
}

/// Waits for an event on `subscription` that `ready` accepts.
async fn event_until<T: serde::de::DeserializeOwned>(
    client: &mut TestClient,
    subscription: u64,
    ready: impl Fn(&T) -> bool,
) -> T {
    loop {
        let state: T = from_payload(&event_on(client, subscription).await).unwrap();
        if ready(&state) {
            return state;
        }
    }
}

fn snapshot<T: serde::de::DeserializeOwned>(message: Message) -> T {
    match message {
        Message::Snapshot(snapshot) => from_payload(&snapshot.state).unwrap(),
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_up_pass_indexes_and_archives_what_happened_while_the_host_was_closed() {
    let world = Claude::new();
    let alpha = world.project("alpha");
    world.transcript(
        "a",
        ONE,
        &alpha,
        &[
            ("user", &uuid(1), T0, "fix the launcher grid"),
            ("assistant", &uuid(2), T0 + 1, "fixed it"),
        ],
    );
    let config = world.config();
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &[]).await;

    // The start-up pass may have landed before the subscription: the
    // snapshot is the state then, and an event follows if it had not.
    let history: HistorySummary = snapshot(client.subscribe_on(1, HistoryChanged::NAME).await);
    if history.sessions == 0 {
        event_until::<HistorySummary>(&mut client, 1, |summary| summary.sessions == 1).await;
    }
    let stats: ArchiveStats = snapshot(client.subscribe_on(2, ArchiveChanged::NAME).await);
    if stats.sessions == 0 {
        event_until::<ArchiveStats>(&mut client, 2, |stats| stats.sessions == 1).await;
    }
    let summary = client.request::<ReadHistorySummary>(&()).await.unwrap();
    assert_eq!((summary.sessions, summary.prompts), (1, 1));
    let conversation = client
        .request::<ArchiveConversation>(&HistorySessionRef {
            session_id: ONE.to_owned(),
        })
        .await
        .unwrap()
        .expect("archived on the start-up pass");
    assert_eq!(conversation.message_count, 2);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_that_ends_in_the_host_is_indexed_and_archived_without_a_refresh() {
    let world = Claude::new();
    let project = world.project("alpha");
    let config = world.hosting_config();
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let start: HistorySummary = snapshot(client.subscribe_on(1, HistoryChanged::NAME).await);
    assert_eq!(start.sessions, 0);

    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::claude_code()),
            cwd: project.display().to_string(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    client.attach(2, session.id).await;
    client.type_into(2, b"plan the release\r/exit\r").await;

    // No refresh is asked for: the session's end is what indexes it.
    let summary =
        event_until::<HistorySummary>(&mut client, 1, |summary| summary.sessions == 1).await;
    assert_eq!(
        (summary.sessions, summary.prompts, summary.resumable),
        (1, 1, 1)
    );
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    assert_eq!(page.sessions[0].first_prompt, "plan the release");
    let conversation = client
        .request::<ArchiveConversation>(&HistorySessionRef {
            session_id: page.sessions[0].session_id.clone(),
        })
        .await
        .unwrap()
        .expect("archived by the same pass");
    assert_eq!(
        conversation
            .messages
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["plan the release", "You said: plan the release"]
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_gets_the_history_index_through_the_host_and_every_subscriber_each_change() {
    let world = Claude::new();
    let alpha = world.project("repos/alpha");
    let beta = world.project("repos/beta");
    world.transcript(
        "a",
        ONE,
        &alpha,
        &[
            ("user", &uuid(1), T0, "add geofencing to the map"),
            ("user", &uuid(2), T0 + 1, "now write the tests"),
        ],
    );
    let config = world.config();
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &[]).await;
    let mut watcher = TestClient::connect(&endpoint, &[]).await;
    let first = client.request::<HistoryRefresh>(&()).await.unwrap();
    assert_eq!(first.sessions, 1);
    let start: HistorySummary = snapshot(watcher.subscribe_on(7, HistoryChanged::NAME).await);
    assert_eq!(start, first);

    // A second conversation appears; a refresh indexes it and the watcher
    // is told.
    world.transcript(
        "b",
        TWO,
        &beta,
        &[("user", &uuid(3), T0 + 10, "fix the geofence radius")],
    );
    let refreshed = client.request::<HistoryRefresh>(&()).await.unwrap();
    assert_eq!(
        (refreshed.sessions, refreshed.prompts, refreshed.projects),
        (2, 3, 2)
    );
    let told: HistorySummary = from_payload(&event_on(&mut watcher, 7).await).unwrap();
    assert_eq!(told, refreshed);

    // Paged, searched, prompts, projects.
    let page = client
        .request::<HistorySessions>(&HistoryQuery {
            limit: Some(1),
            ..HistoryQuery::default()
        })
        .await
        .unwrap();
    assert_eq!((page.sessions.len(), page.total), (1, 2));
    assert_eq!(page.sessions[0].session_id, TWO);
    let found = client
        .request::<HistorySessions>(&HistoryQuery {
            search: Some("WRITE THE".to_owned()),
            ..HistoryQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(ids(&found), [ONE]);
    assert_eq!(
        found.sessions[0].matched.as_deref(),
        Some("now write the tests")
    );
    let prompts = client
        .request::<HistoryPrompts>(&HistorySessionRef {
            session_id: ONE.to_owned(),
        })
        .await
        .unwrap();
    assert_eq!(
        prompts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
        ["add geofencing to the map", "now write the tests"]
    );
    let projects = client.request::<HistoryProjects>(&()).await.unwrap();
    assert_eq!(
        projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["beta", "alpha"]
    );

    // A rename is answered, told to the watcher, and kept across a refresh.
    let renamed = client
        .request::<HistoryRename>(&RenameHistorySessionRequest {
            session_id: ONE.to_owned(),
            name: Some("Geofencing".to_owned()),
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(renamed.label.as_deref(), Some("Geofencing"));
    event_on(&mut watcher, 7).await;
    client.request::<HistoryRefresh>(&()).await.unwrap();
    let after = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    let one = after.sessions.iter().find(|s| s.session_id == ONE).unwrap();
    assert_eq!(one.label.as_deref(), Some("Geofencing"));
    assert_eq!(
        client
            .request::<HistoryRename>(&RenameHistorySessionRequest {
                session_id: "not-a-session".to_owned(),
                name: Some("x".to_owned()),
            })
            .await
            .unwrap(),
        None
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_oldest_conversations_are_evicted_to_stay_under_the_ceiling_and_subscribers_are_told() {
    let world = Claude::new();
    let alpha = world.project("alpha");
    for (n, id) in [ONE, TWO].iter().enumerate() {
        let text = incompressible(n as u64, 4000);
        world.transcript(
            &format!("p{n}"),
            id,
            &alpha,
            &[("user", &uuid(n as u64 + 1), T0 + n as u64, &text)],
        );
    }
    let config = world.config();
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &[]).await;
    client.request::<HistoryRefresh>(&()).await.unwrap();
    let full = client.request::<ReadArchiveStats>(&()).await.unwrap();
    assert_eq!(full.sessions, 2);
    let mut watcher = TestClient::connect(&endpoint, &[]).await;
    let start: ArchiveStats = snapshot(watcher.subscribe_on(3, ArchiveChanged::NAME).await);
    assert_eq!(start, full);

    // The ceiling is an ordinary setting, written beside the host.
    let ceiling = full.stored_bytes - 1;
    let db = rusqlite::Connection::open(world.dirs.data.join("floti.db")).unwrap();
    db.execute(
        "INSERT INTO app_settings (key, value) VALUES (?, ?)",
        rusqlite::params![archive::CEILING_SETTING, ceiling.to_string()],
    )
    .unwrap();
    drop(db);
    client.request::<HistoryRefresh>(&()).await.unwrap();
    let told: ArchiveStats = from_payload(&event_on(&mut watcher, 3).await).unwrap();
    assert_eq!(
        (told.sessions, told.evicted_sessions, told.max_bytes),
        (1, 1, ceiling)
    );
    assert!(told.stored_bytes <= ceiling);
    let dropped = client
        .request::<ArchiveConversation>(&HistorySessionRef {
            session_id: ONE.to_owned(),
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dropped.state, ArchiveSessionState::Evicted);
    assert!(dropped.messages.is_empty());
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_with_no_backend_that_keeps_history_answers_with_an_empty_index() {
    let dirs = TestDirs::new();
    let shell = floti_host::server::shell_backend(&dirs.user_env());
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(HostConfig {
        run: Default::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(shell) as Arc<dyn AgentBackend>],
        inherited_env: Vec::new(),
    });
    let mut client = TestClient::connect(&endpoint, &[]).await;
    let summary = client.request::<HistoryRefresh>(&()).await.unwrap();
    assert_eq!(
        (summary.sessions, summary.prompts, summary.error),
        (0, 0, None)
    );
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    assert!(page.sessions.is_empty());
    host.stop(HostStopReason::Stop).await;
}

/// The fake Codex's run log that `found` picks, once it has written one,
/// polled up to the shared patience.
async fn codex_log(codex: &FakeCodex, found: impl Fn(&Value) -> bool) -> Value {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        if let Some(log) = codex.logs().into_iter().find(|log| found(log)) {
            return log;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no run of the fake codex matched in time; its runs: {}",
            codex_runs(codex)
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}

/// Waits until the fake Codex reads its terminal raw. Typed sooner, a
/// terminal on macOS and Linux still reads lines and turns each CR into a
/// line feed, which is no submit key to Codex.
async fn codex_listens(codex: &FakeCodex) {
    codex_log(codex, |log| log["listening"] == true).await;
}

/// Waits until the rollout at `rollout` holds `prompt` as a user's message,
/// polled up to the shared patience.
async fn rollout_holds_prompt(rollout: &Path, prompt: &str) {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        let held = std::fs::read_to_string(rollout).is_ok_and(|text| {
            text.lines()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .any(|item| {
                    item["type"] == "event_msg"
                        && item["payload"]["type"] == "user_message"
                        && item["payload"]["message"] == prompt
                })
        });
        if held {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the rollout at {} never held {prompt:?}",
            rollout.display()
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}

/// Every run log the fake Codex wrote, for a failure to show what it did.
fn codex_runs(codex: &FakeCodex) -> String {
    serde_json::to_string_pretty(&codex.logs()).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_conversation_is_listed_archived_and_resumed_beside_claude_codes() {
    let world = Claude::new();
    let codex = FakeCodex::install(&world.dirs);
    // As Codex reports the folder it works in, links resolved.
    let project = resolved(&world.project("alpha"));
    let elsewhere = world.project("beta");
    let mut config = world.hosting_config();
    config
        .backends
        .push(Arc::new(codex.backend()) as Arc<dyn AgentBackend>);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let start: HistorySummary = snapshot(client.subscribe_on(1, HistoryChanged::NAME).await);
    assert_eq!(start.sessions, 0);

    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::new("codex")),
            cwd: project.display().to_string(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    client.attach(2, session.id).await;
    codex_listens(&codex).await;
    client
        .type_into(2, b"plan the release\r/act read notes.txt\r/exit\r")
        .await;

    // Its end is what indexes it, from the rollout the fake wrote.
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == 1 => {
                let summary: HistorySummary = from_payload(&event.payload).unwrap();
                if summary.sessions == 1 {
                    break;
                }
            }
            Some(_) => {}
            None => panic!(
                "the Codex conversation was never indexed; the fake's runs: {}",
                codex_runs(&codex)
            ),
        }
    }
    let ran = codex_log(&codex, |log| log["exitCode"].is_number()).await;
    let conversation = ran["conversation"].as_str().unwrap().to_owned();
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    let listed = &page.sessions[0];
    assert_eq!(listed.session_id, conversation);
    assert_eq!(listed.backend, BackendId::new("codex"));
    assert_eq!(Path::new(&listed.project), project);
    assert_eq!(listed.title, "plan the release");
    assert_eq!(listed.first_prompt, "plan the release");
    assert!(listed.first_at > 0 && listed.first_at <= listed.last_at);

    let archived = client
        .request::<ArchiveConversation>(&HistorySessionRef {
            session_id: conversation.clone(),
        })
        .await
        .unwrap()
        .expect("archived from its rollout");
    let texts: Vec<(&str, bool)> = archived
        .messages
        .iter()
        .map(|message| (message.text.as_str(), message.thinking))
        .collect();
    for expected in [
        ("plan the release", false),
        ("Reading the prompt.", true),
        ("Noted: plan the release", false),
        ("[tool: shell_command]", false),
    ] {
        assert!(texts.contains(&expected), "{expected:?} not in {texts:?}");
    }

    // Resumed from History, it reopens with `codex resume` in the folder it
    // ran in, not the one asked from, with this launch's hook and tools.
    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: conversation.clone(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("resume from history");
    assert_eq!(resumed.session.backend, BackendId::new("codex"));
    assert_eq!(Path::new(&resumed.session.cwd), project);
    assert_ne!(Path::new(&resumed.session.cwd), elsewhere);
    assert_eq!(
        resumed.session.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    let again = codex_log(&codex, |log| {
        log["resumed"] == true
            && log["hooks"]
                .as_array()
                .is_some_and(|hooks| !hooks.is_empty())
    })
    .await;
    let argv: Vec<&str> = again["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(argv[..2], ["resume", conversation.as_str()]);
    assert_eq!(again["conversation"], conversation.as_str());
    assert_eq!(Path::new(again["cwd"].as_str().unwrap()), project);
    assert_eq!(again["hooksTrusted"], true);
    assert!(
        again["hooks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|hook| hook["event"] == "SessionStart"),
        "the resume runs this launch's hook"
    );
    assert!(
        again["mcpServers"]
            .as_object()
            .is_some_and(|servers| !servers.is_empty()),
        "the resume has this launch's tools"
    );
    host.stop(HostStopReason::Stop).await;
}

/// The words of a fake Codex run's command line.
fn argv_of(log: &Value) -> Vec<String> {
    log["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// A profile of Claude Code's gives a Codex launch none of its model and
/// effort, fresh or reopening a Codex conversation, and a launcher's Claude
/// Code model sent to that reopening falls back to the profile's Codex one.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_code_profile_gives_a_codex_launch_and_resume_only_codexs_own_choices() {
    use floti_protocol::channels::sessions::{
        EffortLevel, LaunchChoices, LaunchSessionRequest, ProfileDraft, ProfileSave,
        SaveProfileRequest, SessionLaunch,
    };

    let world = Claude::new();
    let codex = FakeCodex::install(&world.dirs);
    let project = resolved(&world.project("alpha"));
    let mut config = world.hosting_config();
    config
        .backends
        .push(Arc::new(codex.backend()) as Arc<dyn AgentBackend>);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let start: HistorySummary = snapshot(client.subscribe_on(1, HistoryChanged::NAME).await);
    assert_eq!(start.sessions, 0);

    let draft = |models: &[(&str, &str)]| ProfileDraft {
        name: "claude work".into(),
        root: project.display().to_string(),
        overlays: Vec::new(),
        access: Vec::new(),
        model: None,
        effort: None,
        permission_mode: None,
        agent: None,
        mcp: Vec::new(),
        opening_prompt: None,
        pinned_order: None,
        session_agents: None,
        remote_control: None,
        backend: None,
        models: Some(
            models
                .iter()
                .map(|(backend, model)| ((*backend).to_owned(), (*model).to_owned()))
                .collect(),
        ),
        efforts: Some([("claude-code".to_owned(), EffortLevel::new("xhigh"))].into()),
        pi: None,
    };
    let profile = client
        .request::<ProfileSave>(&SaveProfileRequest {
            id: None,
            draft: draft(&[("claude-code", "opus")]),
        })
        .await
        .unwrap()
        .profile
        .expect("the profile is saved");
    let launch = |resume: Option<String>, chosen: Option<LaunchChoices>| LaunchSessionRequest {
        cwd: project.display().to_string(),
        project_path: None,
        name: None,
        profile_id: Some(profile.id),
        permission_mode: None,
        resume,
        backend: Some(BackendId::new("codex")),
        agent: None,
        chosen,
        cols: 80,
        rows: 24,
    };

    // A new Codex session from the Claude Code profile: Codex's defaults.
    let fresh = client
        .request::<SessionLaunch>(&launch(None, None))
        .await
        .expect("the Codex session starts");
    assert_eq!(fresh.session.backend, BackendId::new("codex"));
    client.attach(2, fresh.session.id).await;
    codex_listens(&codex).await;
    client.type_into(2, b"plan the release\r/exit\r").await;
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == 1 => {
                let summary: HistorySummary = from_payload(&event.payload).unwrap();
                if summary.sessions == 1 {
                    break;
                }
            }
            Some(_) => {}
            None => panic!(
                "the Codex conversation was never indexed; the fake's runs: {}",
                codex_runs(&codex)
            ),
        }
    }
    let ran = codex_log(&codex, |log| log["exitCode"].is_number()).await;
    let words = argv_of(&ran);
    assert!(
        !words.iter().any(|word| word == "-m"
            || word == "opus"
            || word.starts_with("model_reasoning_effort=")),
        "{words:?}"
    );
    let conversation = ran["conversation"].as_str().unwrap().to_owned();

    // The profile is given a Codex model of its own. Reopening the Codex
    // conversation with a launcher that sends Claude Code's opus runs
    // Codex's, and the effort Codex takes is passed on.
    client
        .request::<ProfileSave>(&SaveProfileRequest {
            id: Some(profile.id),
            draft: draft(&[("claude-code", "opus"), ("codex", "gpt-6-luna")]),
        })
        .await
        .unwrap()
        .profile
        .expect("the profile is saved");
    let reopened = client
        .request::<SessionLaunch>(&launch(
            Some(conversation.clone()),
            Some(LaunchChoices {
                model: Some("opus".into()),
                effort: Some(EffortLevel::new("high")),
            }),
        ))
        .await
        .expect("the Codex conversation reopens");
    assert_eq!(reopened.session.backend, BackendId::new("codex"));
    let again = codex_log(&codex, |log| log["resumed"] == true).await;
    let words = argv_of(&again);
    assert_eq!(words[..2], ["resume", conversation.as_str()]);
    let model_at = words.iter().position(|word| word == "-m").expect("a model");
    assert_eq!(words[model_at + 1], "gpt-6-luna", "{words:?}");
    assert!(!words.iter().any(|word| word == "opus"), "{words:?}");
    assert!(
        words
            .iter()
            .any(|word| word.ends_with("model_reasoning_effort=high")
                || word.ends_with("model_reasoning_effort=\"high\"")),
        "{words:?}"
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_session_stopped_for_an_update_is_restored_with_codex_resume_in_its_folder() {
    let world = Claude::new();
    let codex = FakeCodex::install(&world.dirs);
    // As Codex reports the folder it works in, links resolved.
    let project = resolved(&world.project("alpha"));
    let with_codex = || {
        let mut config = world.hosting_config();
        config
            .backends
            .push(Arc::new(codex.backend()) as Arc<dyn AgentBackend>);
        config
    };
    let config = with_codex();
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::new("codex")),
            cwd: project.display().to_string(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    client.attach(2, session.id).await;
    codex_listens(&codex).await;
    client.type_into(2, b"plan the release\r").await;
    // The turn is in its rollout and the hook's record named the conversation.
    let first = codex_log(&codex, |log| {
        log["prompts"]
            .as_array()
            .is_some_and(|prompts| !prompts.is_empty())
    })
    .await;
    let conversation = first["conversation"].as_str().unwrap().to_owned();
    // The fake logs a prompt before its turn reaches the rollout, and a stop
    // for an update in between leaves `codex resume` nothing to reopen.
    rollout_holds_prompt(
        Path::new(first["rollout"].as_str().unwrap()),
        "plan the release",
    )
    .await;
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        let listed = client.request::<SessionList>(&()).await.unwrap();
        if listed
            .iter()
            .any(|record| record.conversation_id.as_deref() == Some(conversation.as_str()))
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the conversation was never recorded"
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    client
        .request::<HostStop>(&HostStopRequest {
            reason: HostStopReason::Update,
        })
        .await
        .unwrap();
    assert_eq!(host.stopped().await, HostStopReason::Update);

    // The next start, on the same endpoint.
    let host = RunningHost::start(HostConfig {
        endpoint: endpoint.clone(),
        ..with_codex()
    });
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    assert!(
        client
            .request::<SessionRestorable>(&())
            .await
            .unwrap()
            .is_some()
    );
    let result = client
        .request::<SessionRestore>(&RestoreSessionsRequest {
            sessions: vec![SessionToRestore {
                id: session.id,
                cols: 80,
                rows: 24,
                without_agent: false,
                without_profile: false,
            }],
        })
        .await
        .unwrap();
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    let restored = &result.restored[0].launched.session;
    assert_eq!(restored.backend, BackendId::new("codex"));
    assert_eq!(Path::new(&restored.cwd), project);
    assert_eq!(
        restored.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    let again = codex_log(&codex, |log| {
        log["resumed"] == true
            && log["hooks"]
                .as_array()
                .is_some_and(|hooks| hooks.iter().any(|hook| hook["event"] == "SessionStart"))
    })
    .await;
    let argv: Vec<&str> = again["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(argv[..2], ["resume", conversation.as_str()]);
    assert_eq!(again["conversation"], conversation.as_str());
    assert_eq!(Path::new(again["cwd"].as_str().unwrap()), project);
    assert!(
        again["mcpServers"]
            .as_object()
            .is_some_and(|servers| !servers.is_empty()),
        "the restore has this launch's tools"
    );
    host.stop(HostStopReason::Stop).await;
}

// ---------------------------------------------------------------------------
// Antigravity, on the fake `agy`
// ---------------------------------------------------------------------------

/// The fake agy's run log that `found` picks, once it has written one,
/// polled up to the shared patience.
async fn agy_log(agy: &FakeAntigravity, found: impl Fn(&Value) -> bool) -> Value {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        if let Some(log) = agy.logs().into_iter().find(|log| found(log)) {
            return log;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no run of the fake agy matched in time; its runs: {}",
            serde_json::to_string_pretty(&agy.logs()).unwrap_or_default()
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}

/// Waits until the fake agy reads its terminal raw, as `codex_listens` does.
async fn agy_listens(agy: &FakeAntigravity) {
    agy_log(agy, |log| log["listening"] == true).await;
}

/// A host whose backends are Claude Code's fake and the fake agy.
fn with_agy(world: &Claude, agy: &FakeAntigravity) -> HostConfig {
    let mut config = world.hosting_config();
    config
        .backends
        .push(Arc::new(agy.backend()) as Arc<dyn AgentBackend>);
    config
}

/// Starts an Antigravity session in `project` and waits for its fake to
/// read its terminal.
async fn start_agy(client: &mut TestClient, agy: &FakeAntigravity, project: &Path) -> u64 {
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::new("antigravity")),
            cwd: project.display().to_string(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    client.attach(2, session.id).await;
    agy_listens(agy).await;
    session.id
}

/// The words of a fake run's command line.
fn words(log: &Value) -> Vec<&str> {
    log["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

/// Waits until the host's row for some session names `conversation`.
async fn recorded(client: &mut TestClient, conversation: &str) {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        let listed = client.request::<SessionList>(&()).await.unwrap();
        if listed
            .iter()
            .any(|record| record.conversation_id.as_deref() == Some(conversation))
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the conversation was never recorded"
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_conversation_is_listed_in_its_folder_archived_and_resumed_by_its_id() {
    let world = Claude::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let project = resolved(&world.project("alpha"));
    let config = with_agy(&world, &agy);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let start: HistorySummary = snapshot(client.subscribe_on(1, HistoryChanged::NAME).await);
    assert_eq!(start.sessions, 0);

    start_agy(&mut client, &agy, &project).await;
    client
        .type_into(2, b"plan the release\r/act read notes.txt\r/exit\r")
        .await;

    // Its end is what indexes it, from the transcript the fake wrote, in the
    // folder Floti launched it in.
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == 1 => {
                let summary: HistorySummary = from_payload(&event.payload).unwrap();
                if summary.sessions == 1 {
                    break;
                }
            }
            Some(_) => {}
            None => panic!(
                "the Antigravity conversation was never indexed; the fake's runs: {}",
                serde_json::to_string_pretty(&agy.logs()).unwrap_or_default()
            ),
        }
    }
    let ran = agy_log(&agy, |log| log["exitCode"].is_number()).await;
    let conversation = ran["conversation"].as_str().unwrap().to_owned();
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    let listed = &page.sessions[0];
    assert_eq!(listed.session_id, conversation);
    assert_eq!(listed.backend, BackendId::new("antigravity"));
    assert_eq!(Path::new(&listed.project), project);
    assert_eq!(listed.title, "plan the release");
    assert!(listed.first_at > 0 && listed.first_at <= listed.last_at);

    let archived = client
        .request::<ArchiveConversation>(&HistorySessionRef {
            session_id: conversation.clone(),
        })
        .await
        .unwrap()
        .expect("archived from its transcript");
    let texts: Vec<&str> = archived
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect();
    for expected in [
        "plan the release",
        "Noted: plan the release",
        "[tool: read_file]",
    ] {
        assert!(texts.contains(&expected), "{expected:?} not in {texts:?}");
    }

    // Resumed from History, it reopens with `--conversation` in the folder
    // it ran in, with this launch's hook and tools; the row knows its id
    // from the launch, as agy runs no SessionStart on a resume.
    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: conversation.clone(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("resume from history");
    assert_eq!(resumed.session.backend, BackendId::new("antigravity"));
    assert_eq!(Path::new(&resumed.session.cwd), project);
    assert_eq!(
        resumed.session.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    let again = agy_log(&agy, |log| {
        log["resumed"] == true && log["listening"] == true
    })
    .await;
    let argv = words(&again);
    let at = argv
        .iter()
        .position(|word| *word == "--conversation")
        .expect("a --conversation resume");
    assert_eq!(argv[at + 1], conversation);
    assert_eq!(again["conversation"], conversation.as_str());
    assert_eq!(Path::new(again["cwd"].as_str().unwrap()), project);
    assert!(
        again["hookCommands"]
            .as_object()
            .is_some_and(|hooks| hooks.contains_key("PreToolUse")),
        "the resume runs this launch's hook"
    );
    assert!(
        again["mcpServers"]
            .as_object()
            .is_some_and(|servers| !servers.is_empty()),
        "the resume has this launch's tools"
    );

    // A conversation agy ran outside Floti: its records name no folder, so
    // History lists it under none and refuses to reopen it in one sentence.
    const OUTSIDE: &str = "0b1d2e3f-0000-4000-8000-0000000000b7";
    let transcript =
        floti_host::agent::antigravity::history::transcript_file(agy.state_dir(), OUTSIDE);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(
        &transcript,
        format!(
            "{}\n",
            json!({ "step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
                    "status": "DONE", "created_at": "2026-12-17T10:00:00Z",
                    "content": "run outside floti" })
        ),
    )
    .unwrap();
    client.request::<HistoryRefresh>(&()).await.unwrap();
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    let outside = page
        .sessions
        .iter()
        .find(|session| session.session_id == OUTSIDE)
        .expect("listed without a folder");
    assert_eq!(outside.project, "");
    assert!(!outside.project_exists);
    let refused = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: OUTSIDE.to_owned(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect_err("no folder to reopen it in");
    assert!(
        format!("{refused:?}").contains(
            "Floti does not know which folder this Antigravity conversation ran in, so it cannot be resumed."
        ),
        "{refused:?}"
    );
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_session_stopped_for_an_update_is_restored_with_its_conversation() {
    let world = Claude::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let project = resolved(&world.project("alpha"));
    let config = with_agy(&world, &agy);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let id = start_agy(&mut client, &agy, &project).await;
    client.type_into(2, b"plan the release\r").await;
    // The first prompt ran SessionStart, whose record names the
    // conversation, and the turn is in its transcript.
    let first = agy_log(&agy, |log| {
        log["hooks"]
            .as_array()
            .is_some_and(|hooks| hooks.iter().any(|hook| hook["event"] == "SessionStart"))
            && log["prompts"]
                .as_array()
                .is_some_and(|prompts| !prompts.is_empty())
    })
    .await;
    let conversation = first["conversation"].as_str().unwrap().to_owned();
    recorded(&mut client, &conversation).await;
    client
        .request::<HostStop>(&HostStopRequest {
            reason: HostStopReason::Update,
        })
        .await
        .unwrap();
    assert_eq!(host.stopped().await, HostStopReason::Update);

    let host = RunningHost::start(HostConfig {
        endpoint: endpoint.clone(),
        ..with_agy(&world, &agy)
    });
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let result = client
        .request::<SessionRestore>(&RestoreSessionsRequest {
            sessions: vec![SessionToRestore {
                id,
                cols: 80,
                rows: 24,
                without_agent: false,
                without_profile: false,
            }],
        })
        .await
        .unwrap();
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    let restored = &result.restored[0].launched.session;
    assert_eq!(restored.backend, BackendId::new("antigravity"));
    assert_eq!(Path::new(&restored.cwd), project);
    assert_eq!(
        restored.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    let again = agy_log(&agy, |log| log["resumed"] == true).await;
    let argv = words(&again);
    assert!(
        argv.windows(2)
            .any(|pair| pair == ["--conversation", conversation.as_str()]),
        "{argv:?}"
    );
    assert_eq!(Path::new(again["cwd"].as_str().unwrap()), project);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_conversation_listed_before_its_row_knew_it_takes_its_folder_on_the_next_refresh()
 {
    let world = Claude::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let project = resolved(&world.project("alpha"));
    const ID: &str = "0b1d2e3f-0000-4000-8000-0000000000d4";
    let transcript = floti_host::agent::antigravity::history::transcript_file(agy.state_dir(), ID);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(
        &transcript,
        format!(
            "{}\n",
            json!({ "step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
                    "status": "DONE", "created_at": "2026-12-17T10:00:00Z",
                    "content": "plan the release" })
        ),
    )
    .unwrap();
    let config = with_agy(&world, &agy);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let listed = |page: &HistoryPage| {
        page.sessions
            .iter()
            .find(|session| session.session_id == ID)
            .cloned()
            .expect("listed")
    };
    client.request::<HistoryRefresh>(&()).await.unwrap();
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    assert_eq!(listed(&page).project, "", "no row names it yet");

    // Floti's row learns the conversation, as the hook's record names it
    // after the pass; the transcript does not change.
    rusqlite::Connection::open(world.dirs.data.join("floti.db"))
        .unwrap()
        .execute(
            "INSERT INTO sessions (name, cwd, argv, backend, claude_session_id, status) \
             VALUES ('agy', ?1, '[]', 'antigravity', ?2, 'exited')",
            rusqlite::params![project.display().to_string(), ID],
        )
        .unwrap();
    client.request::<HistoryRefresh>(&()).await.unwrap();
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    let placed = listed(&page);
    assert_eq!(Path::new(&placed.project), project);
    assert!(placed.project_exists);
    assert_eq!(placed.prompt_count, 1);
    host.stop(HostStopReason::Stop).await;
}

/// A conversation agy ran outside Floti in `folder`: its transcript, and its
/// entry in agy's metadata naming the folder it started in, then a folder it
/// was given with `--add-dir`, as agy 1.6.0 writes them.
fn outside_conversation(agy: &FakeAntigravity, id: &str, folder: &Path, added: &Path) {
    let transcript = floti_host::agent::antigravity::history::transcript_file(agy.state_dir(), id);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(
        &transcript,
        format!(
            "{}\n{}\n",
            json!({ "step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
                    "status": "DONE", "created_at": "2026-12-17T10:00:00Z",
                    "content": "run outside floti" }),
            json!({ "step_index": 1, "source": "MODEL", "type": "PLANNER_RESPONSE",
                    "status": "DONE", "created_at": "2026-12-17T10:00:01Z",
                    "content": "Noted: run outside floti", "tool_calls": [] })
        ),
    )
    .unwrap();
    let uri = |path: &Path| {
        // agy's spelling: forward slashes, an upper-case drive, no trailing
        // slash, which a URL of the path already is.
        url::Url::from_file_path(path).unwrap().to_string()
    };
    let metadata = floti_host::agent::antigravity::history::metadata_file(agy.state_dir());
    std::fs::create_dir_all(metadata.parent().unwrap()).unwrap();
    std::fs::write(
        metadata,
        json!({ "conversations": { id: {
            "summary": { "ID": id, "WorkspaceURIs": [uri(folder), uri(added)],
                         "UpdatedAt": "2026-12-17T10:00:01Z", "NumSteps": 2 },
            "is_internal": false, "last_modified_time": "2026-12-17T10:00:01Z" } } })
        .to_string(),
    )
    .unwrap();
}

/// An Antigravity conversation from outside Floti, in a folder called
/// `name`, is listed in that folder and reopens there by its id.
async fn an_outside_conversation_is_listed_in_its_folder_and_resumed(name: &str) {
    let world = Claude::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let folder = resolved(&world.project(name));
    // Sorts ahead of the folder it started in, and is never taken for it.
    let added = resolved(&world.project("0 added"));
    const ID: &str = "0b1d2e3f-0000-4000-8000-0000000000e5";
    outside_conversation(&agy, ID, &folder, &added);
    let config = with_agy(&world, &agy);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.request::<HistoryRefresh>(&()).await.unwrap();
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    let listed = page
        .sessions
        .iter()
        .find(|session| session.session_id == ID)
        .expect("listed");
    assert_eq!(Path::new(&listed.project), folder);
    assert!(listed.project_exists);
    assert_eq!(listed.title, "run outside floti");

    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: ID.to_owned(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("resume from history");
    assert_eq!(Path::new(&resumed.session.cwd), folder);
    assert_eq!(resumed.session.conversation_id.as_deref(), Some(ID));
    let again = agy_log(&agy, |log| log["resumed"] == true).await;
    let argv = words(&again);
    assert!(
        argv.windows(2).any(|pair| pair == ["--conversation", ID]),
        "{argv:?}"
    );
    assert_eq!(Path::new(again["cwd"].as_str().unwrap()), folder);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_conversation_from_outside_floti_is_listed_in_the_folder_agy_names_and_resumed()
 {
    an_outside_conversation_is_listed_in_its_folder_and_resumed("alpha").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_conversation_in_a_folder_with_spaces_is_listed_there_and_resumed() {
    an_outside_conversation_is_listed_in_its_folder_and_resumed("my work folder").await;
}

/// The first run of the fake Pi that `found` takes, once there is one.
async fn pi_log(pi: &FakePi, found: impl Fn(&Value) -> bool) -> Value {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        if let Some(log) = pi.logs().into_iter().find(|log| found(log)) {
            return log;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no run of the fake pi matched in time; its runs: {}",
            serde_json::to_string_pretty(&pi.logs()).unwrap_or_default()
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}

/// A host whose backends are Claude Code's fake and the fake Pi.
fn with_pi(world: &Claude, pi: &FakePi) -> HostConfig {
    let mut config = world.hosting_config();
    config
        .backends
        .push(Arc::new(pi.backend()) as Arc<dyn AgentBackend>);
    config
}

/// Starts a Pi session in `project` and waits for its fake to read its
/// terminal.
async fn start_pi(client: &mut TestClient, pi: &FakePi, project: &Path) -> u64 {
    let session = client
        .request::<SessionStart>(&StartSessionRequest {
            backend: Some(BackendId::new("pi")),
            cwd: project.display().to_string(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .unwrap();
    client.attach(2, session.id).await;
    pi_log(pi, |log| log["listening"] == true).await;
    session.id
}

/// Has Pi keep `project`'s conversations in a folder of the project's own.
fn keeps_its_own_conversations(project: &Path) {
    std::fs::create_dir_all(project.join(".pi")).unwrap();
    let settings = json!({ "sessionDir": "talks" });
    std::fs::write(project.join(".pi/settings.json"), settings.to_string()).unwrap();
}

/// The value after `flag` on a fake run's command line.
fn after<'a>(log: &'a Value, flag: &str) -> Option<&'a str> {
    let argv = words(log);
    let at = argv.iter().position(|word| *word == flag)?;
    argv.get(at + 1).copied()
}

/// Whether a run has Floti's extension, by the hook it ran, and its tools.
fn is_flotis(log: &Value) -> bool {
    let some = |key: &str| {
        log[key].as_array().is_some_and(|list| !list.is_empty())
            || log[key].as_object().is_some_and(|map| !map.is_empty())
    };
    after(log, "-e").is_some_and(|file| file.ends_with("floti.ts"))
        && some("hooks")
        && some("mcpServers")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pi_conversation_is_listed_archived_on_the_way_it_took_and_resumed_from_its_file() {
    let world = Claude::new();
    let pi = FakePi::install(&world.dirs);
    let project = resolved(&world.project("alpha"));
    std::fs::create_dir_all(project.join(".pi/prompts")).unwrap();
    std::fs::write(project.join(".pi/prompts/review.md"), "Look at it.").unwrap();
    let config = with_pi(&world, &pi);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let start: HistorySummary = snapshot(client.subscribe_on(1, HistoryChanged::NAME).await);
    assert_eq!(start.sessions, 0);

    let id = start_pi(&mut client, &pi, &project).await;
    let commands = client
        .request::<SessionCommands>(&HostSessionKey {
            host_session_id: id,
        })
        .await
        .expect("its commands");
    for expected in ["compact", "model", "review"] {
        assert!(
            commands.iter().any(|command| command.name == expected),
            "{expected} not in {commands:?}"
        );
    }
    client
        .type_into(
            2,
            b"plan the release\rgo the first way\r/tree\rgo the other way\r/act read notes.txt\r/exit\r",
        )
        .await;

    // Its end is what indexes it, from the file the fake wrote.
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match client.next(left).await {
            Some(Message::Event(event)) if event.subscription == 1 => {
                let summary: HistorySummary = from_payload(&event.payload).unwrap();
                if summary.sessions == 1 {
                    break;
                }
            }
            Some(_) => {}
            None => panic!(
                "the Pi conversation was never indexed; the fake's runs: {}",
                serde_json::to_string_pretty(&pi.logs()).unwrap_or_default()
            ),
        }
    }
    let ran = pi_log(&pi, |log| log["exitCode"].is_number()).await;
    let conversation = ran["conversation"].as_str().unwrap().to_owned();
    assert_eq!(after(&ran, "--session-id"), Some(conversation.as_str()));
    let page = client
        .request::<HistorySessions>(&HistoryQuery::default())
        .await
        .unwrap();
    let listed = &page.sessions[0];
    assert_eq!(listed.session_id, conversation);
    assert_eq!(listed.backend, BackendId::new("pi"));
    assert_eq!(resolved(Path::new(&listed.project)), project);
    assert_eq!(listed.title, "plan the release");
    assert!(listed.first_at > 0 && listed.first_at <= listed.last_at);

    let archived = client
        .request::<ArchiveConversation>(&HistorySessionRef {
            session_id: conversation.clone(),
        })
        .await
        .unwrap()
        .expect("archived from its file");
    let texts: Vec<&str> = archived
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "plan the release",
            "Noted: plan the release",
            "go the other way",
            "Noted: go the other way",
            "/act read notes.txt",
            "[tool: read]",
            "Done.",
        ]
    );

    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: conversation.clone(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("resume from history");
    assert_eq!(resumed.session.backend, BackendId::new("pi"));
    assert_eq!(resolved(Path::new(&resumed.session.cwd)), project);
    assert_eq!(
        resumed.session.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    let again = pi_log(&pi, |log| {
        log["resumed"] == true && log["listening"] == true && is_flotis(log)
    })
    .await;
    assert_eq!(again["conversation"], conversation.as_str());
    assert_eq!(after(&again, "--session"), ran["sessionFile"].as_str());
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pi_session_stopped_for_an_update_is_restored_with_its_conversation() {
    let world = Claude::new();
    let pi = FakePi::install(&world.dirs);
    let project = resolved(&world.project("alpha"));
    keeps_its_own_conversations(&project);
    let config = with_pi(&world, &pi);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let id = start_pi(&mut client, &pi, &project).await;
    client.type_into(2, b"plan the release\r").await;
    let first = pi_log(&pi, |log| {
        log["sessionFile"]
            .as_str()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .is_some_and(|text| text.contains("Noted: plan the release"))
    })
    .await;
    let conversation = first["conversation"].as_str().unwrap().to_owned();
    client
        .request::<HostStop>(&HostStopRequest {
            reason: HostStopReason::Update,
        })
        .await
        .unwrap();
    assert_eq!(host.stopped().await, HostStopReason::Update);

    let host = RunningHost::start(HostConfig {
        endpoint: endpoint.clone(),
        ..with_pi(&world, &pi)
    });
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let result = client
        .request::<SessionRestore>(&RestoreSessionsRequest {
            sessions: vec![SessionToRestore {
                id,
                cols: 80,
                rows: 24,
                without_agent: false,
                without_profile: false,
            }],
        })
        .await
        .unwrap();
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    let restored = &result.restored[0].launched;
    assert!(restored.warnings.is_empty(), "{:?}", restored.warnings);
    assert_eq!(
        restored.session.conversation_id.as_deref(),
        Some(conversation.as_str())
    );
    let again = pi_log(&pi, |log| log["resumed"] == true && is_flotis(log)).await;
    assert_eq!(again["conversation"], conversation.as_str());
    assert_eq!(resolved(Path::new(again["cwd"].as_str().unwrap())), project);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pi_conversation_in_its_projects_own_folder_is_found_by_every_later_host() {
    let world = Claude::new();
    let pi = FakePi::install(&world.dirs);
    let project = resolved(&world.project("alpha"));
    keeps_its_own_conversations(&project);
    let start_host = || {
        RunningHost::start(HostConfig {
            run: HostRun {
                keeper: floti_exe(),
                ..HostRun::default()
            },
            endpoint: world.dirs.floti_endpoint(),
            ..with_pi(&world, &pi)
        })
    };
    let endpoint = world.dirs.floti_endpoint();
    let host = start_host();
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let id = start_pi(&mut client, &pi, &project).await;
    client.type_into(2, b"plan the release\r").await;
    let first = pi_log(&pi, |log| {
        log["sessionFile"]
            .as_str()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .is_some_and(|text| text.contains("Noted: plan the release"))
    })
    .await;
    let file = PathBuf::from(first["sessionFile"].as_str().unwrap());
    assert_eq!(resolved(file.parent().unwrap()), project.join("talks"));
    TestClient::restart_frame(&endpoint, true).await;
    assert_eq!(host.stopped().await, HostStopReason::Restart);
    drop(client);

    // The session went on in the keeper, and its chat with it.
    let host = start_host();
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let key = HostSessionKey {
        host_session_id: id,
    };
    let chat: ConversationSnapshot =
        snapshot(client.subscribe_keyed::<SessionConversation>(5, &key).await);
    assert!(
        chat.blocks.iter().any(|block| matches!(
            &block.body,
            BlockBody::User { text, .. } if text == "plan the release"
        )),
        "{chat:?}"
    );
    host.stop(HostStopReason::Stop).await;

    let host = start_host();
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let conversation = first["conversation"].as_str().unwrap().to_owned();
    let resumed = client
        .request::<HistoryResume>(&ResumeSessionRequest {
            session_id: conversation.clone(),
            agent: None,
            session: None,
            cols: 80,
            rows: 24,
        })
        .await
        .expect("resume from history");
    assert_eq!(resumed.session.conversation_id, Some(conversation));
    let again = pi_log(&pi, |log| log["resumed"] == true).await;
    assert_eq!(again["sessionFile"], first["sessionFile"]);
    host.stop(HostStopReason::Stop).await;
}
