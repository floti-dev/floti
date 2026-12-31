//! Local models through a running host: what a client is told, and that the
//! settings reach it. What is found and what fits is `src/local_models`'s to
//! show.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::local_models::{Given, LocalModelsFrom, ProgramFrom};
use floti_host::platform::socket::Endpoint;
use floti_host::server::{HostConfig, HostRun};
use floti_host::testkit::{
    FakeAgent, FakeCodex, FakePi, LOCAL_MODELS_FILE, OtherAgent, OtherAgentBackend, PATIENCE,
    RunningHost, TestClient, TestDirs, eventually, gguf_model, http_client,
};
use floti_protocol::channel::{EventChannel, from_payload};
use floti_protocol::channels::agent_desktop::{AgentDesktopCalls, AgentDesktopToolCall};
use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::local_models::{
    LocalModelOptions, LocalModelSetOptionsRequest, LocalModelsLook, LocalModelsSetOptions,
    LocalModelsState,
};
use floti_protocol::channels::sessions::{
    ConversationSnapshot, HistoryRefresh, HistoryResume, HostSessionKey, LaunchChoices,
    LaunchSessionRequest, LaunchedSession, RestoreSessionsRequest, ResumeSessionRequest,
    ResumedSession, SessionActivity, SessionActivityState, SessionConversation, SessionDoing,
    SessionLaunch, SessionList, SessionRestore, SessionToRestore,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};
use floti_protocol::message::ErrorReply;
use floti_protocol::{BackendId, Message};
use serde_json::{Value, json};

const STATUS: u64 = 50;
const ACTIVITY: u64 = 51;
const CHAT: u64 = 52;
const CALLS: u64 = 53;

struct World {
    client: TestClient,
    host: RunningHost,
    agent: FakeAgent,
    other: OtherAgent,
    pi: FakePi,
    codex: FakeCodex,
    folder: PathBuf,
    endpoint: Endpoint,
    dirs: TestDirs,
}

impl World {
    async fn start() -> Self {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let other = OtherAgent::new(&dirs);
        let pi = FakePi::install(&dirs);
        let codex = FakeCodex::install(&dirs);
        let folder = dirs.folder("my models");
        let config = Self::config(&dirs, &agent, &other, &pi, &codex);
        let endpoint = config.endpoint.clone();
        let host = RunningHost::start(config);
        Self {
            client: TestClient::connect(&endpoint, &["terminal"]).await,
            host,
            agent,
            other,
            pi,
            codex,
            folder,
            endpoint,
            dirs,
        }
    }

    fn config(
        dirs: &TestDirs,
        agent: &FakeAgent,
        other: &OtherAgent,
        pi: &FakePi,
        codex: &FakeCodex,
    ) -> HostConfig {
        let given = Given {
            program: ProgramFrom::Given {
                own: Some(env!("CARGO_BIN_EXE_floti-fake-llama").into()),
                archives: None,
            },
            ..Given::default()
        };
        HostConfig {
            run: HostRun {
                local_models: LocalModelsFrom::Given(Box::new(given)),
                ..HostRun::default()
            },
            folders: dirs.folders(),
            endpoint: dirs.endpoint(),
            backends: vec![
                Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>,
                Arc::new(other.backend()),
                Arc::new(pi.backend()),
                Arc::new(codex.backend()),
            ],
            inherited_env: std::env::vars_os().collect(),
        }
    }

    /// Stops the host as an update does, which ends every session, and starts
    /// one after it.
    async fn update(self) -> Self {
        self.host.stop(HostStopReason::Update).await;
        let config = Self::config(&self.dirs, &self.agent, &self.other, &self.pi, &self.codex);
        let endpoint = config.endpoint.clone();
        let host = RunningHost::start(config);
        Self {
            client: TestClient::connect(&endpoint, &["terminal"]).await,
            host,
            endpoint,
            ..self
        }
    }

    /// Adds the user's folder with a model called One, and answers its id.
    async fn with_a_model(&mut self) -> String {
        std::fs::write(self.folder.join("one.gguf"), gguf_model("One", 15)).unwrap();
        self.client.subscribe_on(STATUS, "localModels:status").await;
        let patch = HostSettingsPatch {
            local_model_folders: Some(vec![self.folder.to_string_lossy().into_owned()]),
            ..HostSettingsPatch::default()
        };
        self.client.request::<WriteSettings>(&patch).await.unwrap();
        let state = self
            .told("the model is listed", |state| !state.models.is_empty())
            .await;
        state.models[0].id.clone()
    }

    /// Takes the model away again.
    async fn without_a_model(&mut self) {
        std::fs::remove_file(self.folder.join("one.gguf")).unwrap();
        self.client.request::<LocalModelsLook>(&()).await.unwrap();
        self.told("it is gone", |state| state.models.is_empty())
            .await;
    }

    async fn launch(&mut self, backend: &str, model: &str) -> Result<LaunchedSession, ErrorReply> {
        let cwd = self.dirs.folder("a project").to_string_lossy().into_owned();
        self.client
            .request::<SessionLaunch>(&LaunchSessionRequest {
                cwd,
                project_path: None,
                name: None,
                profile_id: None,
                permission_mode: Some(PermissionMode::BypassPermissions),
                resume: None,
                backend: Some(BackendId::new(backend)),
                agent: None,
                chosen: Some(LaunchChoices {
                    model: Some(model.to_owned()),
                    effort: None,
                }),
                cols: 80,
                rows: 24,
            })
            .await
    }

    /// Waits until the host has seen `session` end, a moment after its program.
    async fn has_ended(&mut self, session: u64) {
        let ends = async {
            loop {
                let all = self.client.request::<SessionList>(&()).await.unwrap();
                let of_it = all.iter().find(|one| one.id == session);
                if of_it.is_none_or(|one| one.ended_at.is_some()) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let ended = tokio::time::timeout(PATIENCE, ends).await;
        assert!(ended.is_ok(), "session {session} did not end");
    }

    /// Makes `folder` one Floti tracks, as a saved profile's root does.
    fn track(&self, folder: &Path) {
        let folder = folder.to_string_lossy();
        let db = rusqlite::Connection::open(self.dirs.data.join("floti.db")).expect("open it");
        db.busy_timeout(PATIENCE)
            .expect("wait for the host's writes");
        db.execute(
            "INSERT INTO profiles (name, root, overlays, access, permission_mode, \
                 agent, opening_prompt, session_agents) \
                 VALUES ('one', ?1, '[]', '[]', NULL, NULL, NULL, NULL)",
            [&*folder],
        )
        .expect("insert a profile");
    }

    async fn resume(&mut self, conversation: &str) -> Result<ResumedSession, ErrorReply> {
        let read = self.client.request::<HistoryRefresh>(&()).await;
        read.expect("the history is read");
        self.client
            .request::<HistoryResume>(&ResumeSessionRequest {
                session_id: conversation.to_owned(),
                agent: None,
                session: None,
                cols: 80,
                rows: 24,
            })
            .await
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(folder).unwrap().flatten();
        entries
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    }

    /// The model clients are shown for `session`.
    async fn model_shown(&mut self, session: u64) -> Option<String> {
        let key = HostSessionKey {
            host_session_id: session,
        };
        let told = self
            .client
            .subscribe_keyed::<SessionConversation>(CHAT, &key)
            .await;
        let Message::Snapshot(told) = told else {
            panic!("no snapshot: {told:?}");
        };
        let chat: ConversationSnapshot = from_payload(&told.state).unwrap();
        chat.using?.model
    }

    async fn told(
        &mut self,
        what: &str,
        wanted: impl Fn(&LocalModelsState) -> bool,
    ) -> LocalModelsState {
        self.client.event_on(STATUS, what, wanted).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_is_told_the_models_of_the_folders_in_the_settings() {
    let mut world = World::start().await;
    std::fs::write(world.folder.join("one.gguf"), gguf_model("One", 15)).unwrap();
    world
        .client
        .subscribe_on(STATUS, "localModels:status")
        .await;
    world
        .told("the first look is done", |state| !state.looking)
        .await;

    let patch = HostSettingsPatch {
        local_model_folders: Some(vec![world.folder.to_string_lossy().into_owned()]),
        ..HostSettingsPatch::default()
    };
    world
        .client
        .request::<WriteSettings>(&patch)
        .await
        .expect("the folder is added");
    let state = world
        .told("the model is listed", |state| !state.models.is_empty())
        .await;
    assert_eq!(state.models[0].name, "One");

    let options = LocalModelOptions {
        context_size: Some(8192),
        ..LocalModelOptions::default()
    };
    world
        .client
        .request::<LocalModelsSetOptions>(&LocalModelSetOptionsRequest {
            id: state.models[0].id.clone(),
            options: Some(options.clone()),
        })
        .await
        .expect("its options are set");
    world
        .told("its options are told", |state| {
            state
                .models
                .first()
                .and_then(|model| model.options.as_ref())
                == Some(&options)
        })
        .await;

    std::fs::write(world.folder.join("two.gguf"), gguf_model("Two", 15)).unwrap();
    world
        .client
        .request::<LocalModelsLook>(&())
        .await
        .expect("it looks again");
    world
        .told("the new model is listed", |state| state.models.len() == 2)
        .await;
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_on_a_local_model_is_given_the_way_to_it_and_shows_what_it_waits_for() {
    let mut world = World::start().await;
    let id = world.with_a_model().await;
    let gate = world.dirs.root().join("loaded");
    let options = LocalModelOptions {
        extra: Some(vec![
            "--chat-template-kwargs".to_owned(),
            serde_json::json!({ "fake-loads-at": gate }).to_string(),
        ]),
        ..LocalModelOptions::default()
    };
    world
        .client
        .request::<LocalModelsSetOptions>(&LocalModelSetOptionsRequest {
            id: id.clone(),
            options: Some(options),
        })
        .await
        .expect("its options are set");

    world
        .client
        .subscribe_on(ACTIVITY, "session:activity")
        .await;
    let launched = world
        .launch(OtherAgentBackend::ID, &format!("local/{id}"))
        .await
        .expect("it starts");
    let session = launched.session.id;
    let run = eventually("the session's program", || {
        world.other.records().into_iter().next()
    })
    .await;
    let folder = PathBuf::from(run.launch_dir.expect("its launch folder"));
    let access = std::fs::read(folder.join(LOCAL_MODELS_FILE)).expect("the way to the models");
    let access: serde_json::Value = serde_json::from_slice(&access).unwrap();
    let token = access["token"].as_str().unwrap().to_owned();
    assert!(!run.argv.iter().any(|word| word.contains(&token)));

    world
        .client
        .event_on(
            ACTIVITY,
            "that it is at its prompt",
            |states: &Vec<SessionActivityState>| {
                let state = states.iter().find(|state| state.id == session);
                state.is_some_and(|state| state.activity == Some(SessionActivity::Idle))
            },
        )
        .await;
    world.client.attach(1, session).await;
    world.client.type_into(1, b"/busy hold\r").await;
    let url = format!("{}/v1/chat/completions", access["url"].as_str().unwrap());
    let body = serde_json::json!({ "model": id, "stream": true });
    let mut answer = http_client()
        .post(url)
        .bearer_auth(token)
        .body(body.to_string())
        .send()
        .await
        .expect("it is answered");
    let shows = |doing: Option<SessionDoing>, progress: Option<u8>| {
        move |states: &Vec<SessionActivityState>| {
            let state = states.iter().find(|state| state.id == session);
            state.is_some_and(|state| {
                (&state.doing, state.progress) == (&doing, progress) && state.activity.is_some()
            })
        }
    };
    let model = "One".to_owned();
    let loading = shows(Some(SessionDoing::LoadingModel { model }), Some(50));
    world
        .client
        .event_on(ACTIVITY, "that it loads", loading)
        .await;
    std::fs::write(&gate, "").unwrap();
    world
        .client
        .event_on(ACTIVITY, "that it answers", shows(None, None))
        .await;
    let mut said = String::new();
    while let Some(piece) = answer.chunk().await.expect("it goes on") {
        said.push_str(std::str::from_utf8(&piece).unwrap());
    }
    assert!(said.contains(&format!("{id} load 1 ")), "{said}");
    world.host.stop(HostStopReason::Stop).await;
}

/// The value after `flag` on a fake run's command line.
fn after<'a>(log: &'a Value, flag: &str) -> Option<&'a str> {
    let argv = log["argv"].as_array().unwrap();
    let at = argv.iter().position(|word| word == flag)?;
    argv.get(at + 1)?.as_str()
}

/// The first run of the fakes in `logs` that `is` takes.
async fn run_of(what: &str, logs: impl Fn() -> Vec<Value>, is: impl Fn(&Value) -> bool) -> Value {
    eventually(what, || logs().into_iter().find(|log| is(log))).await
}

const TOOL: &str = "mcp__floti_sessions__session_title";

#[tokio::test(flavor = "multi_thread")]
async fn a_pi_session_works_with_tools_on_a_local_model_and_reopens_on_it() {
    let mut world = World::start().await;
    let id = world.with_a_model().await;
    let model = format!("local/{id}");
    let before = World::names_in(world.pi.agent_dir());

    let launched = world.launch("pi", &model).await.expect("it starts");
    assert!(launched.warnings.is_empty(), "{:?}", launched.warnings);
    let session = launched.session.id;
    run_of(
        "it listens",
        || world.pi.logs(),
        |log| log["listening"] == true,
    )
    .await;
    world.client.attach(1, session).await;
    let turn = format!("call {TOOL} {{\"title\":\"Fix the build\"}}\r");
    world.client.type_into(1, turn.as_bytes()).await;
    let ran = run_of(
        "the model is told what its call came to",
        || world.pi.logs(),
        |log| {
            log["asked"]
                .as_array()
                .is_some_and(|asked| asked.len() == 2)
        },
    )
    .await;
    let asked = &ran["asked"];
    assert_eq!(asked[0]["model"], id.as_str());
    assert_eq!(asked[0]["said"], TOOL);
    let tools = asked[0]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|tool| tool == "codemode"), "{tools:?}");
    assert!(!tools.iter().any(|tool| tool == "tool_search"), "{tools:?}");
    let said = asked[1]["said"].as_str().unwrap();
    assert!(
        said.starts_with("It said: ") && said.contains("Fix the build"),
        "{said}"
    );
    assert_eq!(ran["providers"]["local"][0]["name"], "One");
    assert_eq!(ran["providers"]["local"][0]["contextWindow"], 32768);

    // The way every other tool is reached.
    let by_script =
        "call codemode {\"tool\":\"mcp__floti_sessions__sessions_list\",\"arguments\":{}}\r";
    world.client.type_into(1, by_script.as_bytes()).await;
    let ran = run_of(
        "a script's call is answered",
        || world.pi.logs(),
        |log| {
            log["asked"]
                .as_array()
                .is_some_and(|asked| asked.len() == 4)
        },
    )
    .await;
    let said = ran["asked"][3]["said"].as_str().unwrap();
    assert!(!said.contains("not found"), "{said}");
    assert_eq!(world.model_shown(session).await.as_deref(), Some("One"));

    let conversation = ran["conversation"].as_str().unwrap().to_owned();
    world.client.type_into(1, b"/exit\r").await;
    run_of(
        "it ends",
        || world.pi.logs(),
        |log| log["exitCode"].is_number(),
    )
    .await;
    world.has_ended(session).await;
    let resumed = world.resume(&conversation).await.expect("it resumes");
    assert!(resumed.warnings.is_empty(), "{:?}", resumed.warnings);
    let again = run_of(
        "it is reopened",
        || world.pi.logs(),
        |log| log["resumed"] == true && log["listening"] == true,
    )
    .await;
    assert_eq!(after(&again, "--model"), Some(model.as_str()));
    // What it held when it was loaded.
    assert_eq!(again["providers"]["local"][0]["contextWindow"], 24576);
    world.client.attach(2, resumed.session.id).await;
    world.client.type_into(2, b"/exit\r").await;
    let session = resumed.session.id;
    run_of(
        "it ends again",
        || world.pi.logs(),
        |log| log["resumed"] == true && log["exitCode"].is_number(),
    )
    .await;

    world.has_ended(session).await;
    world.without_a_model().await;
    let resumed = world.resume(&conversation).await.expect("it still opens");
    assert!(
        resumed.warnings.iter().any(|warning| warning.contains(&id)),
        "{:?}",
        resumed.warnings
    );
    let last = run_of(
        "it is reopened without its model",
        || world.pi.logs(),
        |log| log["resumed"] == true && after(log, "--model").is_none(),
    )
    .await;
    assert!(last["providers"].as_object().unwrap().is_empty());
    let refused = world.launch("pi", &model).await.unwrap_err();
    assert!(refused.message.contains(&id), "{}", refused.message);

    // Nothing of Floti's is in Pi's own folder.
    let mut after = World::names_in(world.pi.agent_dir());
    after.retain(|name| !before.contains(name));
    after.retain(|name| !["fake-agent", "fake-asks.log", "sessions"].contains(&name.as_str()));
    assert_eq!(after, Vec::<String>::new());
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_said_nothing_yet_is_restored_on_its_local_model() {
    let mut world = World::start().await;
    let id = world.with_a_model().await;
    let model = format!("local/{id}");
    let launched = world.launch("pi", &model).await.expect("it starts");
    run_of(
        "it listens",
        || world.pi.logs(),
        |log| log["listening"] == true,
    )
    .await;

    let mut world = world.update().await;
    let result = world
        .client
        .request::<SessionRestore>(&RestoreSessionsRequest {
            sessions: vec![SessionToRestore {
                id: launched.session.id,
                cols: 80,
                rows: 24,
                without_agent: false,
                without_profile: false,
            }],
        })
        .await
        .unwrap();
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    let runs = eventually("both runs", || {
        let logs = world.pi.logs();
        (logs.len() == 2).then_some(logs)
    })
    .await;
    for run in &runs {
        assert_eq!(after(run, "--model"), Some(model.as_str()));
    }
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_codex_session_works_with_tools_on_a_local_model_and_stays_on_these() {
    let mut world = World::start().await;
    let id = world.with_a_model().await;
    let model = format!("local/{id}");
    let config = world.codex.home().join("config.toml");
    std::fs::write(&config, "model = \"gpt-6-luna\"\n").unwrap();

    let launched = world.launch("codex", &model).await.expect("it starts");
    assert!(launched.warnings.is_empty(), "{:?}", launched.warnings);
    let session = launched.session.id;
    let listens = |log: &Value| log["listening"] == true;
    let run = run_of("it listens", || world.codex.logs(), listens).await;
    assert_eq!(run["profile"], "floti-local");
    assert_eq!(run["provider"], "floti_local");
    assert_eq!(run["catalog"][0]["display_name"], "One");
    assert_eq!(run["catalog"][0]["context_window"], 32768);
    world.client.attach(1, session).await;
    let turn = format!("call {TOOL} {{\"title\":\"Fix the build\"}}\r");
    world.client.type_into(1, turn.as_bytes()).await;
    let ran = run_of(
        "the model is told what its call came to",
        || world.codex.logs(),
        |log| {
            log["asked"]
                .as_array()
                .is_some_and(|asked| asked.len() == 2)
        },
    )
    .await;
    // Named back, as Codex names it.
    assert_eq!(ran["asked"][0]["said"], "mcp__floti_sessions session_title");
    let said = ran["asked"][1]["said"].as_str().unwrap();
    assert!(
        said.starts_with("It said: ") && said.contains("Fix the build"),
        "{said}"
    );
    assert_eq!(world.model_shown(session).await.as_deref(), Some("One"));
    let conversation = ran["conversation"].as_str().unwrap().to_owned();
    world.client.type_into(1, b"/exit\r").await;
    run_of(
        "it ends",
        || world.codex.logs(),
        |log| log["exitCode"].is_number(),
    )
    .await;

    world.has_ended(session).await;
    let resumed = world.resume(&conversation).await.expect("it resumes");
    assert!(resumed.warnings.is_empty(), "{:?}", resumed.warnings);
    let is_again = |log: &Value| log["resumed"] == true && log["listening"] == true;
    let again = run_of("it is reopened", || world.codex.logs(), is_again).await;
    assert_eq!(after(&again, "-m"), Some(id.as_str()));
    assert_eq!(again["provider"], "floti_local");
    world.client.attach(2, resumed.session.id).await;
    world.client.type_into(2, b"go on\r").await;
    run_of(
        "it goes on with all that was said",
        || world.codex.logs(),
        |log| {
            let said = log["asked"][0]["said"].as_str();
            log["resumed"] == true && said.is_some_and(|said| said.starts_with(&id))
        },
    )
    .await;
    world.client.type_into(2, b"/exit\r").await;
    let ended = |log: &Value| log["resumed"] == true && log["exitCode"].is_number();
    run_of("it ends again", || world.codex.logs(), ended).await;
    world.has_ended(resumed.session.id).await;

    world.without_a_model().await;
    let runs = world.codex.logs().len();
    let refused = world.resume(&conversation).await.unwrap_err();
    assert!(refused.message.contains(&id), "{}", refused.message);
    assert_eq!(world.codex.logs().len(), runs, "it was not tried");

    let kept = std::fs::read_to_string(&config).unwrap();
    assert_eq!(kept, "model = \"gpt-6-luna\"\n");
    assert!(!World::names_in(world.codex.home()).contains(&"local-models.json".to_owned()));
    world.host.stop(HostStopReason::Stop).await;
}

/// What `tool` of the server `named` answers the session of `run`.
async fn called(run: &Value, named: &str, tool: &str, arguments: Value) -> (bool, String) {
    let servers = run["mcpServers"].as_object().expect("its servers");
    let named = servers
        .iter()
        .find(|(key, _)| key.replace('_', "-") == named);
    let server = named.expect("it has that server").1;
    let call = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    });
    let response = http_client()
        .post(server["url"].as_str().expect("its address"))
        .bearer_auth(server["bearer"].as_str().expect("its token"))
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(call.to_string())
        .send()
        .await
        .unwrap();
    let body = response.text().await.unwrap();
    let body = body
        .lines()
        .find_map(|line| {
            line.strip_prefix("data: ")
                .filter(|data| data.starts_with('{'))
        })
        .unwrap_or(&body);
    let answer: Value = serde_json::from_str(body).expect("an answer");
    let result = &answer["result"];
    let said = result["content"][0]["text"].as_str().expect("what it says");
    (result["isError"] == true, said.to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_does_with_the_models_what_the_page_does_and_the_user_is_told() {
    let mut world = World::start().await;
    let id = world.with_a_model().await;
    let model = format!("local/{id}");
    world.track(&world.dirs.folder("a project"));
    let mut window = TestClient::connect(&world.endpoint, &["terminal", "desktop"]).await;
    window
        .subscribe_quietly(CALLS, AgentDesktopCalls::NAME)
        .await;
    // Messages are handled in order: the subscription is in once this is
    // answered.
    window.request::<SessionList>(&()).await.unwrap();
    world.launch("pi", &model).await.expect("it starts");
    let listens = |log: &Value| log["listening"] == true;
    let run = run_of("it listens", || world.pi.logs(), listens).await;
    let asked = async |arguments: Value| {
        called(&run, "floti-desktop", "desktop_local_models", arguments).await
    };

    let (failed, listed) = asked(json!({})).await;
    assert!(
        !failed && listed.contains(&format!("{model}: One")),
        "{listed}"
    );

    let options = json!({ "setOptions": { "id": model, "contextSize": 8192 } });
    assert!(!asked(options.clone()).await.0);
    let set = world
        .told("its options are set", |state| {
            let model = state.models.first();
            model.is_some_and(|model| model.options.is_some())
        })
        .await;
    let options_now = set.models[0].options.clone().unwrap();
    assert_eq!(options_now.context_size, Some(8192));
    let (_, again) = asked(options).await;
    assert!(again.contains("so already"), "{again}");
    let writes = json!({ "setOptions": { "id": id, "extra": ["--log-file", "x"] } });
    let (refused, why) = asked(writes).await;
    assert!(refused && why.contains("--log-file"), "{why}");

    let more = world.dirs.folder("more models");
    let path = more.to_string_lossy().into_owned();
    assert!(!asked(json!({ "addFolder": path })).await.0);
    let (_, listed) = asked(json!({})).await;
    assert!(listed.contains("more models"), "{listed}");
    assert!(!asked(json!({ "removeFolder": path })).await.0);
    let (_, listed) = asked(json!({})).await;
    assert!(!listed.contains("more models"), "{listed}");
    let (_, unloaded) = asked(json!({ "unload": "One" })).await;
    assert!(unloaded.contains("is not loaded"), "{unloaded}");

    let mut told = Vec::new();
    while told.len() < 3 {
        let message = window.next(PATIENCE).await.expect("what was done");
        if let Message::Event(event) = message
            && event.subscription == CALLS
        {
            let call: AgentDesktopToolCall = from_payload(&event.payload).unwrap();
            told.push(from_payload::<Value>(&call.arguments).unwrap());
        }
    }
    assert_eq!(told[0]["did"], "localModelsChanged");
    assert_eq!(told[0]["what"], "Changed the options of One");
    assert_eq!(
        told[0]["undo"],
        json!({ "do": "options", "id": id, "options": null })
    );
    assert_eq!(told[1]["undo"]["do"], "removeFolder");
    assert_eq!(told[2]["undo"]["do"], "addFolder");

    // A child runs on one by the name the list gave.
    let (_, agents) = called(&run, "floti-agents", "agents_available", json!({})).await;
    assert!(agents.contains(&format!("{model}: One")), "{agents}");
    let start = json!({ "task": "hello", "backend": "pi", "model": model });
    let (failed, started) = called(&run, "floti-agents", "agents_start", start).await;
    assert!(!failed, "{started}");
    let child = eventually("the child", || {
        let logs = world.pi.logs();
        (logs.len() == 2).then(|| logs[1].clone())
    })
    .await;
    assert_eq!(after(&child, "--model"), Some(model.as_str()));
    world.host.stop(HostStopReason::Stop).await;
}
