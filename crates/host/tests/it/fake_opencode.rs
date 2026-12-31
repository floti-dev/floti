//! The fake OpenCode does what OpenCode 2.7.0 was seen to do where Floti's
//! plugin depends on it, and the plugin holds against it: a message goes to
//! the model chosen in Floti whatever the screen picked, and so do a title and
//! a subagent's work, a turn that was cut off is taken up by no other OpenCode,
//! and the session goes on after it. A Stop, an answer and the rules reach its
//! subagents, and a session that is ended leaves no turn under way. A session without the plugin is ended with
//! no message sent. And, so that no test can reach the real folders, it refuses
//! a start with none of the test's own.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;

use floti_host::agent::opencode::CONFIG_ENV;
use floti_host::agent::{
    AgentBackend, AgentToolServer, Composition, Launch, LaunchFolder, LaunchRequest, ResumeRequest,
    Resumer,
};
use floti_host::server::{HostConfig, TEST_READY_GRACE_MARKER};
use floti_host::testkit::{FakeOpenCode, RunningHost, TestClient, TestDirs, eventually};
use floti_protocol::channels::agents::{
    AgentsChange, AgentsListing, ConnectProvider, ConnectProviderRequest, ListAgents,
};
use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{
    AnswerPromptRequest, CloseSessionRequest, EffortLevel, PromptAnswer, PtermStreamOpen,
    SessionActivity, SessionAnswerPrompt, SessionClose, SessionInterrupt, SessionInterruptRequest,
    SessionStart, StartSessionRequest,
};
use floti_protocol::{BackendDescriptor, BackendId};
use serde_json::{Value, json};

use super::contract::scenarios::{ACTIVITY, next_state};
use super::contract::subjects::OpenCode;
use super::contract::world;

/// A model and an effort chosen in Floti.
fn choice() -> Composition {
    Composition {
        model: Some("standin/fast".into()),
        effort: Some(EffortLevel::new("high")),
        ..Composition::default()
    }
}

/// What the user last used there: another model, and another effort for the
/// one chosen in Floti.
const SAVED: &str = r#"{ "recent": [{ "providerID": "standin", "modelID": "other" }], "variant": { "standin/fast": "low" } }"#;

struct World {
    dirs: TestDirs,
    fake: FakeOpenCode,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let fake = FakeOpenCode::install(&dirs);
        fake.write("state/opencode/model.json", SAVED);
        Self { dirs, fake }
    }

    fn folder(&self) -> LaunchFolder {
        LaunchFolder::create(&self.dirs.folder("floti data")).unwrap()
    }

    fn launched(&self, prompt: Option<&str>, composition: Composition) -> Launch {
        let request = LaunchRequest {
            folder: self.dirs.folder("my app"),
            name: "a session".into(),
            prompt: prompt.map(str::to_owned),
            composition,
        };
        self.fake
            .backend()
            .launch(&request, &self.folder())
            .unwrap()
    }

    fn reopened(&self, id: &str, prompt: Option<&str>) -> Launch {
        let request = ResumeRequest {
            conversation_id: id.to_owned(),
            folder: self.dirs.folder("my app"),
            prompt: prompt.map(str::to_owned),
            composition: choice(),
        };
        self.fake
            .backend()
            .resume(&request, &self.folder())
            .unwrap()
    }

    /// The background service, as any plain `opencode` starts it.
    fn start_service(&self) {
        let settings = self.fake.settings();
        let ran = Command::new(&settings.program)
            .args(["service", "start"])
            .envs(settings.env)
            .output()
            .unwrap();
        assert!(ran.status.success());
    }

    /// Where the session `id` stands in its store.
    fn stored(&self, id: &str) -> Value {
        self.fake.session(id).expect("the session")
    }
}

/// The fake as a session, its screen read as it is shown.
struct Running {
    child: Child,
    input: ChildStdin,
    screen: ChildStdout,
    shown: Vec<u8>,
}

impl Running {
    /// Starts `launch` and types its first message.
    fn start(launch: &Launch) -> Self {
        let mut child = Command::new(&launch.spec.program)
            .args(&launch.spec.args)
            .current_dir(&launch.spec.cwd)
            .envs(launch.spec.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the fake opencode");
        let mut running = Self {
            input: child.stdin.take().unwrap(),
            screen: child.stdout.take().unwrap(),
            child,
            shown: Vec::new(),
        };
        if let Some(text) = &launch.first_message {
            running.enter(text);
        }
        running
    }

    /// Reads on until the screen has shown `text`.
    fn until(&mut self, text: &str) -> &mut Self {
        self.shown.clear();
        let mut byte = [0];
        while !self.shown.ends_with(text.as_bytes()) {
            let read = self.screen.read(&mut byte).unwrap();
            let shown = String::from_utf8_lossy(&self.shown);
            assert_eq!(read, 1, "it ended before {text}: {shown}");
            self.shown.push(byte[0]);
        }
        self
    }

    fn enter(&mut self, line: &str) -> &mut Self {
        self.input
            .write_all(format!("{line}\r").as_bytes())
            .unwrap();
        self
    }

    fn end(mut self) {
        self.enter("/exit");
        std::io::copy(&mut self.screen, &mut std::io::sink()).unwrap();
        assert!(self.child.wait().unwrap().success());
    }

    /// Cuts it off as a crash does.
    fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

/// Each message a turn took in the runs of `fake`: its text, its model and its
/// effort.
fn turns(fake: &FakeOpenCode) -> Vec<(String, String, Option<String>)> {
    let word = |value: &Value| value.as_str().map(str::to_owned);
    fake.logs()
        .iter()
        .flat_map(|log| log["turns"].as_array().cloned().unwrap_or_default())
        .map(|turn| {
            (
                word(&turn["text"]).unwrap(),
                word(&turn["model"]).unwrap_or_default(),
                word(&turn["effort"]),
            )
        })
        .collect()
}

fn turn(text: &str, model: &str, effort: Option<&str>) -> (String, String, Option<String>) {
    (text.into(), model.into(), effort.map(str::to_owned))
}

#[test]
fn it_starts_only_with_folders_of_the_tests_own() {
    let world = World::new();
    let settings = world.fake.settings();
    let starts = |change: &dyn Fn(&mut Command)| {
        let mut command = Command::new(&settings.program);
        command
            .arg("--standalone")
            .envs(settings.env.clone())
            .stdin(Stdio::null());
        change(&mut command);
        command.output().unwrap()
    };
    assert!(starts(&|_| ()).status.success());
    for (name, value) in [
        ("FLOTI_OPENCODE_DIR", ""),
        ("XDG_DATA_HOME", ""),
        ("OPENCODE_DB", world.dirs.home.to_str().unwrap()),
    ] {
        let refused = starts(&|command| {
            command.env(name, value);
        });
        assert!(!refused.status.success(), "{name}");
    }
}

#[test]
fn without_the_plugin_its_screen_goes_to_another_model_than_the_configs() {
    let world = World::new();
    let mut launch = world.launched(Some("hello"), choice());
    for (name, value) in &mut launch.spec.env {
        if name == CONFIG_ENV {
            let mut config: Value = serde_json::from_str(value.to_str().unwrap()).unwrap();
            assert_eq!(config["model"], "standin/fast");
            config["plugins"] = json!([]);
            *value = config.to_string().into();
        }
    }
    let mut session = Running::start(&launch);
    session.until("Noted: hello");
    session.end();
    assert_eq!(turns(&world.fake), [turn("hello", "standin/other", None)]);
}

#[test]
fn the_first_message_goes_to_the_model_and_effort_chosen_and_a_later_choice_of_the_users_stands() {
    let world = World::new();
    let mut session = Running::start(&world.launched(Some("first"), choice()));
    session
        .until("Noted: first")
        .enter("second")
        .until("Noted: second");
    session.end();
    assert_eq!(
        turns(&world.fake),
        [
            turn("first", "standin/fast", Some("high")),
            turn("second", "standin/fast", Some("high")),
        ]
    );
    assert_eq!(world.fake.logs()[0]["automations"], false);
}

#[test]
fn with_no_model_chosen_the_users_own_stands() {
    let world = World::new();
    let mut session = Running::start(&world.launched(Some("first"), Composition::default()));
    session.until("Noted: first");
    session.end();
    assert_eq!(turns(&world.fake), [turn("first", "standin/other", None)]);
}

#[test]
fn a_reopened_session_takes_its_messages_on_the_same_choice() {
    let world = World::new();
    let launch = world.launched(Some("before"), choice());
    let id = launch.spec.conversation_id.clone().unwrap();
    let mut session = Running::start(&launch);
    session.until("Noted: before");
    session.end();

    let launch = world.reopened(&id, Some("go on"));
    let mut session = Running::start(&launch);
    session
        .until("Noted: go on")
        .enter("typed")
        .until("Noted: typed");
    session.end();
    let mut taken = turns(&world.fake);
    taken.sort();
    assert_eq!(
        taken,
        [
            turn("before", "standin/fast", Some("high")),
            turn("go on", "standin/fast", Some("high")),
            turn("typed", "standin/fast", Some("high")),
        ]
    );
}

#[tokio::test]
async fn a_turn_cut_off_is_taken_up_by_no_other_opencode_and_the_session_goes_on_after_it() {
    let world = World::new();
    let launch = world.launched(Some("/busy hold"), choice());
    let id = launch.spec.conversation_id.clone().unwrap();
    let session = Running::start(&launch);
    eventually("the turn to begin", || {
        (world.fake.session(&id)?["claimed"] == true).then_some(())
    })
    .await;
    session.kill();
    world.start_service();
    assert!(world.fake.taken_up().is_empty());
    assert_eq!(
        world.stored(&id)["metadata"]["codemodeAgent"]["closed"],
        true
    );

    let mut session = Running::start(&world.reopened(&id, Some("go on")));
    session.until("Noted: go on");
    session.end();
    assert!(world.stored(&id)["metadata"]["codemodeAgent"]["closed"].is_null());
}

/// The service that starts while the turn runs closes the session under it,
/// and the plugin opens it again.
#[tokio::test]
async fn a_session_closed_while_it_runs_is_opened_again() {
    let world = World::new();
    let launch = world.launched(Some("/busy hold"), choice());
    let id = launch.spec.conversation_id.clone().unwrap();
    let mut session = Running::start(&launch);
    eventually("the turn to begin", || {
        (world.fake.session(&id)?["claimed"] == true).then_some(())
    })
    .await;
    world.start_service();
    eventually("the session to be open", || {
        world.stored(&id)["metadata"]["codemodeAgent"]["closed"]
            .is_null()
            .then_some(())
    })
    .await;
    session
        .enter("/idle")
        .until("Done.")
        .enter("next")
        .until("Noted: next");
    session.end();
    assert!(world.fake.taken_up().is_empty());
}

/// An OpenCode that is not Floti's: its session has no mark.
#[test]
fn a_turn_of_a_session_with_no_mark_is_taken_up() {
    let world = World::new();
    world.fake.write(
        "data/opencode/sessions/ses_users.json",
        r#"{ "id": "ses_users", "claimed": true, "messages": [] }"#,
    );
    world.start_service();
    assert_eq!(world.fake.taken_up(), ["ses_users"]);
}

/// What a tool server that knows only the revision before the newest answers
/// `method`.
fn answer_of(method: &str) -> Value {
    match method {
        "initialize" => json!({ "result": { "protocolVersion": "2025-11-25", "capabilities": {},
            "serverInfo": { "name": "x", "version": "1" } } }),
        "tools/list" => json!({ "result": { "tools": [{ "name": "ping", "inputSchema": {} }] } }),
        _ => json!({ "error": { "code": -32601, "message": "no such method" } }),
    }
}

/// Serves `listener`, a request to a connection, and hands on the method of
/// each and whether it came with `token`.
fn serve(
    listener: TcpListener,
    token: &'static str,
    heard: std::sync::mpsc::Sender<(String, bool)>,
) {
    for stream in listener.incoming() {
        let mut reader = BufReader::new(stream.unwrap());
        let (mut length, mut proved) = (0, false);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let lower = line.to_ascii_lowercase();
            if let Some(size) = lower.strip_prefix("content-length:") {
                length = size.trim().parse().unwrap();
            }
            proved |= lower.starts_with("authorization:") && line.trim().ends_with(token);
            if line.trim().is_empty() {
                break;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let Ok(asked) = serde_json::from_slice::<Value>(&body) else {
            continue;
        };
        let method = asked["method"].as_str().unwrap().to_owned();
        let mut answer = answer_of(&method);
        answer["jsonrpc"] = "2.0".into();
        answer["id"] = asked["id"].clone();
        let answer = answer.to_string();
        write!(
            reader.get_mut(),
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        )
        .unwrap();
        if heard.send((method, proved)).is_err() {
            return;
        }
    }
}

/// OpenCode waits for no tool server that is late, so the plugin holds the
/// first message for it. The token that proves the session to it is in no file.
#[tokio::test]
async fn the_first_turn_has_the_tools_of_a_late_server_and_its_token_is_in_no_file() {
    const TOKEN: &str = "a-token-of-the-test";
    let world = World::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let (heard, methods) = std::sync::mpsc::channel();
    std::thread::spawn(move || serve(listener, TOKEN, heard));
    world.fake.write("hold-mcp", "");
    let composition = Composition {
        agent_tools: vec![AgentToolServer {
            name: "floti-agents".into(),
            url,
            token: TOKEN.into(),
            ..AgentToolServer::default()
        }],
        ..choice()
    };
    let launch = world.launched(Some("/mcp floti-agents ping"), composition);
    let mut session = Running::start(&launch);
    eventually("the message to be typed", || {
        world.fake.logs().first()?["received"][0]
            .as_str()
            .map(|_| ())
    })
    .await;
    assert_eq!(world.fake.logs()[0]["turns"], json!([]));
    assert!(methods.try_recv().is_err());

    std::fs::remove_file(world.fake.dir().join("hold-mcp")).unwrap();
    // The plugin has no hook to ask here, and refuses a tool that is there.
    session.until("Floti could not check it");
    session.end();
    let asked: Vec<_> = methods.try_iter().collect();
    let expected = [
        "server/discover",
        "initialize",
        "notifications/initialized",
        "tools/list",
    ];
    assert_eq!(asked, expected.map(|method| (method.to_owned(), true)));
    let root = world.dirs.data.parent().expect("the test's root");
    for file in files_under(root) {
        let text = std::fs::read(&file).unwrap();
        let has = text
            .windows(TOKEN.len())
            .any(|part| part == TOKEN.as_bytes());
        assert!(!has, "{}", file.display());
    }
}

fn files_under(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                files.push(entry.path());
            }
        }
    }
    files
}

/// A host's session on the choice, with the first message `prompt`.
fn asked(world: &world::World<OpenCode>, prompt: &str) -> StartSessionRequest {
    StartSessionRequest {
        model: Some("standin/fast".into()),
        effort: Some(EffortLevel::new("high")),
        permission_mode: Some(PermissionMode::BypassPermissions),
        opening_prompt: Some(prompt.into()),
        ..world.request(&world.project("app"), "app")
    }
}

/// The user's own config, and the call of a subagent, name the cloud's.
#[tokio::test(flavor = "multi_thread")]
async fn a_subagent_a_title_and_a_summary_are_on_the_model_of_the_session() {
    let world = world::World::<OpenCode>::new();
    world.subject.install.write(
        "config/opencode/opencode.json",
        r#"{ "agents": { "title": { "model": "opencode/free-demo" }, "compaction": { "model": "opencode/free-demo" } } }"#,
    );
    let host = world.host().await;
    let session = world.start(asked(&world, "/child look around")).await;
    let log = eventually(
        "the subagent's turn, and the turn its report begins",
        || {
            world.subject.install.logs().into_iter().find(|log| {
                log["turns"]
                    .as_array()
                    .is_some_and(|turns| turns.len() == 3)
            })
        },
    )
    .await;
    let own = session.record.conversation_id.as_deref();
    let turns = log["turns"].as_array().unwrap();
    assert!(turns.iter().any(|turn| turn["sessionID"].as_str() != own));
    for turn in turns {
        assert_eq!(turn["model"], "standin/fast", "{turn}");
        assert_eq!(turn["effort"], "high", "{turn}");
    }
    let titles = log["titles"].as_array().unwrap();
    assert_eq!(titles.len(), 2, "{titles:?}");
    for title in titles {
        assert_eq!(title["model"], "standin/fast", "{title}");
    }
    world.type_line(&session, "/compact").await;
    let summary = eventually("the summary", || {
        world.subject.install.logs()[0]["summaries"][0]["model"]
            .as_str()
            .map(str::to_owned)
    })
    .await;
    assert_eq!(summary, "standin/fast");
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_without_the_plugin_is_ended_with_the_reason_and_no_message_sent() {
    let world = world::World::<OpenCode>::new();
    std::fs::write(world.dirs.data.join(TEST_READY_GRACE_MARKER), "0").unwrap();
    std::fs::write(world.subject.install.dir().join("no-plugins"), "").unwrap();
    let host = world.host().await;
    let mut client = world.client().await;
    let record = client
        .request::<SessionStart>(&asked(&world, "hello"))
        .await
        .expect("it starts");
    eventually("the session to be ended", || {
        (world.row_text(record.id, "status").as_deref() == Some("exited")).then_some(())
    })
    .await;
    assert_eq!(
        world.row_text(record.id, "stopped_by").as_deref(),
        Some("floti")
    );
    for log in world.subject.install.logs() {
        assert_eq!(log["received"], json!([]));
    }
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parent_hears_why_a_child_whose_session_could_not_be_made_was_ended() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let parent = world
        .start(world.request(&world.project("family"), "parent"))
        .await;
    world.subject.install.write("no-create", "");
    let start = json!({ "task": "hello", "name": "kid", "backend": "opencode" });
    parent.agents("agents_start", start).await.done();
    let mut heard = String::new();
    while !heard.contains("no room for a session") {
        let news = parent.agents("agents_wait", json!({ "children": ["kid"] }));
        heard += &news.await.done().to_string();
    }
    assert!(heard.contains("Floti's plugin could not begin"), "{heard}");
    host.stop(HostStopReason::Stop).await;
}

/// The run log of the one session there is.
fn log(world: &world::World<OpenCode>) -> Value {
    world.subject.install.logs().remove(0)
}

/// Its own stop keys leave the subagent at work, whose report then begins a
/// turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_a_subagents_turn_and_the_one_its_report_begins() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let session = world.start(asked(&world, "/child /busy hold")).await;
    let own = session.record.conversation_id.clone().unwrap();
    let child = eventually("the subagent alone to be at work", || {
        let log = log(&world);
        let turns = log["turns"].as_array()?;
        let child = turns.iter().find(|turn| turn["text"] == "/busy hold")?;
        let rests = world.subject.install.session(&own)?["claimed"] == false;
        rests.then(|| child["sessionID"].as_str().unwrap().to_owned())
    })
    .await;

    let stopped = world
        .client()
        .await
        .request::<SessionInterrupt>(&SessionInterruptRequest {
            host_session_id: session.id(),
        })
        .await
        .expect("it can be stopped");
    assert!(stopped.interrupted);
    let log = eventually("both to be stopped", || {
        let log = log(&world);
        (log["stopped"].as_array()?.len() == 2).then_some(log)
    })
    .await;
    assert_eq!(log["stopped"], json!([child, own]));
    for id in [&child, &own] {
        eventually("no turn to be left", || {
            (world.subject.install.session(id)?["claimed"] == false).then_some(())
        })
        .await;
    }
    host.stop(HostStopReason::Stop).await;
}

/// Escape on a subagent's request opens a box for the reason and refuses
/// nothing, so a client's answers go by order.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_allows_and_denies_what_a_subagent_asks_and_a_rule_refuses_it() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let mut phone = world.client().await;
    let session = world
        .start(world.request(&world.project("app"), "app"))
        .await;
    let id = session.id();
    let of_kind = |kind: &'static str, at: usize| {
        let log = log(&world);
        let actions = log["actions"].as_array()?.iter();
        let mut of_kind = actions.filter(|action| action["kind"] == kind);
        of_kind.nth(at)?["outcome"].as_str().map(str::to_owned)
    };
    for (at, (given, outcome)) in [
        (PromptAnswer::Deny, "declined"),
        (PromptAnswer::AllowOnce, "allowed"),
    ]
    .into_iter()
    .enumerate()
    {
        let line = format!("/child /act write made-{at}.txt");
        world.type_line(&session, &line).await;
        let state = next_state(&mut watcher, id, |state| state.prompt.is_some()).await;
        assert_eq!(state.activity, Some(SessionActivity::Waiting));
        let prompt = state.prompt.unwrap();
        assert!(
            prompt.text.contains(&format!("made-{at}.txt")),
            "{prompt:?}"
        );
        phone
            .request::<SessionAnswerPrompt>(&AnswerPromptRequest {
                host_session_id: id,
                prompt_id: prompt.id,
                answer: given,
            })
            .await
            .expect("the prompt that is open");
        let became = eventually("the answer", || of_kind("write", at)).await;
        assert_eq!(became, outcome);
        next_state(&mut watcher, id, |state| {
            state.activity == Some(SessionActivity::Idle)
        })
        .await;
    }
    assert_eq!(log(&world)["answers"], json!([]), "no key was pressed");

    // The launch folder's own files are refused in every mode.
    let rules = session.run.launch_dir.as_ref().unwrap().join("rules.json");
    let line = format!("/child /act write {}", rules.display());
    world.type_line(&session, &line).await;
    assert_eq!(
        eventually("the rule", || of_kind("write", 2)).await,
        "refused"
    );
    host.stop(HostStopReason::Stop).await;
}

/// Escape on a subagent's request opens a box for the reason and answers
/// nothing: it stays the prompt a client answers, and a Stop refuses it.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_subagent_asks_stays_open_after_escape_and_a_stop_refuses_it() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let mut phone = world.client().await;
    let session = world
        .start(world.request(&world.project("app"), "app"))
        .await;
    let id = session.id();
    let outcome = |at: usize| {
        let log = log(&world);
        let actions = log["actions"].as_array()?.iter();
        let mut writes = actions.filter(|action| action["kind"] == "write");
        writes.nth(at)?["outcome"].as_str().map(str::to_owned)
    };
    for at in 0..2 {
        let line = format!("/child /act write made-{at}.txt");
        world.type_line(&session, &line).await;
        let state = next_state(&mut watcher, id, |state| state.prompt.is_some()).await;
        world.press(&session, "\x1b").await;
        eventually("the box for the reason", || {
            (log(&world)["answers"].as_array()?.len() == at + 1).then_some(())
        })
        .await;
        if at == 0 {
            phone
                .request::<SessionAnswerPrompt>(&AnswerPromptRequest {
                    host_session_id: id,
                    prompt_id: state.prompt.unwrap().id,
                    answer: PromptAnswer::AllowOnce,
                })
                .await
                .expect("the prompt is still open");
            assert_eq!(eventually("the answer", || outcome(at)).await, "allowed");
        } else {
            let stopped = phone
                .request::<SessionInterrupt>(&SessionInterruptRequest {
                    host_session_id: id,
                })
                .await
                .expect("it can be stopped");
            assert!(stopped.interrupted);
            let became = eventually("the refusal", || outcome(at)).await;
            assert!(
                ["declined", "aborted"].contains(&became.as_str()),
                "{became}"
            );
        }
        next_state(&mut watcher, id, |state| {
            state.activity == Some(SessionActivity::Idle) && state.prompt.is_none()
        })
        .await;
    }
    world.type_line(&session, "go on").await;
    eventually("the next message", || {
        let log = log(&world);
        let mut turns = log["turns"].as_array()?.iter();
        turns.any(|turn| turn["text"] == "go on").then_some(())
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_always_allowed_in_opencode_is_not_asked_again() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let session = world
        .start(world.request(&world.project("app"), "app"))
        .await;
    let outcome = |at: usize| {
        let log = log(&world);
        log["actions"][at]["outcome"].as_str().map(str::to_owned)
    };
    world.type_line(&session, "/act run npm test").await;
    next_state(&mut watcher, session.id(), |state| state.prompt.is_some()).await;
    world.press(&session, "\x1b[B").await;
    world.press(&session, "\r").await;
    assert_eq!(eventually("the yes", || outcome(0)).await, "allowed");
    next_state(&mut watcher, session.id(), |state| {
        state.activity == Some(SessionActivity::Idle)
    })
    .await;
    world.type_line(&session, "/act run npm test").await;
    assert_eq!(eventually("the second run", || outcome(1)).await, "ran");
    host.stop(HostStopReason::Stop).await;
}

/// OpenCode is asked for them only by the first list, which does not wait.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_picker_is_told_once_its_models_are_read() {
    let world = World::new();
    world.fake.list_models(&["openai/demo"]);
    let endpoint = world.dirs.endpoint();
    let host = RunningHost::start(HostConfig {
        run: Default::default(),
        folders: world.dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(world.fake.backend())],
        inherited_env: std::env::vars_os().collect(),
    });
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_quietly(ACTIVITY, "agents:changed").await;
    client.request::<ListAgents>(&()).await.unwrap();

    let told = |change: &AgentsChange| change.names.is_empty();
    client.event_on(ACTIVITY, "the models", told).await;
    let read = client.request::<ListAgents>(&()).await.unwrap();
    assert_eq!(listed_models(read), ["openai/demo"]);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_connected_in_its_terminal_has_its_models_listed_once_that_ends() {
    let world = World::new();
    world.fake.list_models(&["opencode/free-demo"]);
    let offered = "opencode/free-demo\nopenrouter/x/demo";
    world.fake.write("fake-provider-models", offered);
    // What version 1 left: nothing but the sign-in itself runs version 2.
    world.fake.write("data/opencode/opencode.db", "version 1's");
    let endpoint = world.dirs.endpoint();
    let host = RunningHost::start(HostConfig {
        run: Default::default(),
        folders: world.dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(world.fake.backend())],
        inherited_env: std::env::vars_os().collect(),
    });
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_quietly(ACTIVITY, "agents:changed").await;
    assert!(
        listed_models(client.request::<ListAgents>(&()).await.unwrap()).is_empty(),
        "it is not asked yet"
    );

    let connect = ConnectProviderRequest {
        backend: BackendId::new("opencode"),
        cols: 100,
        rows: 30,
    };
    let opened = client.request::<ConnectProvider>(&connect).await.unwrap();
    let open = PtermStreamOpen {
        id: opened.terminal.id,
        watch: false,
        follow: None,
    };
    let open = floti_protocol::channel::to_payload(&open).unwrap();
    client.open_on(11, "pterm:data", open).await;
    client
        .read_stream_until(11, |bytes| {
            String::from_utf8_lossy(bytes).contains("Paste the key")
        })
        .await;
    client.type_into(11, b"made-up\r").await;

    let told = |change: &AgentsChange| change.names.is_empty();
    client.event_on(ACTIVITY, "the models", told).await;
    let read = client.request::<ListAgents>(&()).await.unwrap();
    assert_eq!(
        listed_models(read),
        ["opencode/free-demo", "openrouter/x/demo"]
    );
    assert!(world.fake.asked().contains(&"auth login".to_owned()));
    host.stop(HostStopReason::Stop).await;
}

fn listed_models(listing: AgentsListing) -> Vec<String> {
    let mut backends = listing.installed.unwrap().into_iter();
    let is = |each: &BackendDescriptor| each.id.as_str() == "opencode";
    backends.find(is).expect("OpenCode is listed").models
}

/// OpenCode takes up a turn that was cut off, so it is stopped first.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_ended_in_a_turn_leaves_none_under_way() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let session = world.start(asked(&world, "/busy hold")).await;
    let own = session.record.conversation_id.clone().unwrap();
    let claimed = || world.subject.install.session(&own).unwrap()["claimed"].clone();
    eventually("the turn to begin", || (claimed() == true).then_some(())).await;
    next_state(&mut watcher, session.id(), |state| {
        state.activity == Some(SessionActivity::Busy)
    })
    .await;
    world
        .client()
        .await
        .request::<SessionClose>(&CloseSessionRequest {
            id: session.id(),
            force: true,
        })
        .await
        .expect("it ends");
    world.gone(&session).await;
    assert_eq!(claimed(), false);
    assert_eq!(log(&world)["stopped"], json!([own]));
    host.stop(HostStopReason::Stop).await;
}

/// A turn that failed is a rest in OpenCode's reports, and its plugin says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_failed_shows_why_until_the_next() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let mut watcher = world.client().await;
    watcher.subscribe_on(ACTIVITY, "session:activity").await;
    let session = world.start(asked(&world, "/fail no credit")).await;
    let failed = next_state(&mut watcher, session.id(), |state| {
        state.activity == Some(SessionActivity::Error)
    })
    .await;
    assert_eq!(failed.message.as_deref(), Some("no credit"));
    world.type_line(&session, "hello").await;
    next_state(&mut watcher, session.id(), |state| {
        state.activity == Some(SessionActivity::Idle)
    })
    .await;
    host.stop(HostStopReason::Stop).await;
}

/// A child has to report, so its model is shown the tool for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_alone_is_shown_the_tool_it_reports_with() {
    let world = world::World::<OpenCode>::new();
    let host = world.host().await;
    let parent = world.start(asked(&world, "hello")).await;
    let start = json!({ "task": "go", "name": "kid", "backend": "opencode" });
    parent.agents("agents_start", start).await.done();
    for (text, pinned) in [
        ("hello", json!([])),
        ("go", json!(["floti-agents_agents_report"])),
    ] {
        let turn = eventually("its first turn", || {
            let logs = world.subject.install.logs();
            let mut turns = logs.iter().filter_map(|log| log["turns"][0].as_object());
            turns.find(|turn| turn["text"] == text).cloned()
        })
        .await;
        assert_eq!(turn["pinned"], pinned, "{text}");
    }
    host.stop(HostStopReason::Stop).await;
}
