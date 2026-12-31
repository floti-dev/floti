//! Local models through a running host: what a client is told, and that the
//! settings reach it. What is found and what fits is `src/local_models`'s to
//! show.

use std::path::PathBuf;
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::local_models::{Given, LocalModelsFrom, ProgramFrom};
use floti_host::server::{HostConfig, HostRun};
use floti_host::testkit::{
    FakeAgent, LOCAL_MODELS_FILE, OtherAgent, OtherAgentBackend, RunningHost, TestClient, TestDirs,
    eventually, gguf_model, http_client,
};
use floti_protocol::BackendId;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::local_models::{
    LocalModelOptions, LocalModelSetOptionsRequest, LocalModelsLook, LocalModelsSetOptions,
    LocalModelsState,
};
use floti_protocol::channels::sessions::{
    LaunchChoices, LaunchSessionRequest, SessionActivity, SessionActivityState, SessionDoing,
    SessionLaunch,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};

const STATUS: u64 = 50;
const ACTIVITY: u64 = 51;

struct World {
    client: TestClient,
    host: RunningHost,
    _agent: FakeAgent,
    other: OtherAgent,
    folder: PathBuf,
    dirs: TestDirs,
}

impl World {
    async fn start() -> Self {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let other = OtherAgent::new(&dirs);
        let folder = dirs.folder("my models");
        let given = Given {
            program: ProgramFrom::Given {
                own: Some(env!("CARGO_BIN_EXE_floti-fake-llama").into()),
                archives: None,
            },
            ..Given::default()
        };
        let config = HostConfig {
            run: HostRun {
                local_models: LocalModelsFrom::Given(Box::new(given)),
                ..HostRun::default()
            },
            folders: dirs.folders(),
            endpoint: dirs.endpoint(),
            backends: vec![
                Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>,
                Arc::new(other.backend()),
            ],
            inherited_env: std::env::vars_os().collect(),
        };
        let endpoint = config.endpoint.clone();
        let host = RunningHost::start(config);
        Self {
            client: TestClient::connect(&endpoint, &["terminal"]).await,
            host,
            _agent: agent,
            other,
            folder,
            dirs,
        }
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
    std::fs::write(world.folder.join("one.gguf"), gguf_model("One", 15)).unwrap();
    world
        .client
        .subscribe_on(STATUS, "localModels:status")
        .await;
    let patch = HostSettingsPatch {
        local_model_folders: Some(vec![world.folder.to_string_lossy().into_owned()]),
        ..HostSettingsPatch::default()
    };
    world.client.request::<WriteSettings>(&patch).await.unwrap();
    let state = world
        .told("the model is listed", |state| !state.models.is_empty())
        .await;
    let id = state.models[0].id.clone();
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
        .client
        .request::<SessionLaunch>(&LaunchSessionRequest {
            cwd: world
                .dirs
                .folder("a project")
                .to_string_lossy()
                .into_owned(),
            project_path: None,
            name: None,
            profile_id: None,
            permission_mode: None,
            resume: None,
            backend: Some(BackendId::new(OtherAgentBackend::ID)),
            agent: None,
            chosen: Some(LaunchChoices {
                model: Some(format!("local/{id}")),
                effort: None,
            }),
            cols: 80,
            rows: 24,
        })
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
