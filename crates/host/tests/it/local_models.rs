//! Local models through a running host: what a client is told, and that the
//! settings reach it. What is found and what fits is `src/local_models`'s to
//! show.

use std::path::PathBuf;
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::local_models::LocalModelsFrom;
use floti_host::server::{HostConfig, HostRun};
use floti_host::testkit::{FakeAgent, RunningHost, TestClient, TestDirs, gguf_model};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::local_models::{
    LocalModelOptions, LocalModelSetOptionsRequest, LocalModelsLook, LocalModelsSetOptions,
    LocalModelsState,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};

const STATUS: u64 = 50;

struct World {
    client: TestClient,
    host: RunningHost,
    _agent: FakeAgent,
    folder: PathBuf,
    _dirs: TestDirs,
}

impl World {
    async fn start() -> Self {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let folder = dirs.folder("my models");
        let config = HostConfig {
            run: HostRun {
                local_models: LocalModelsFrom::Given(Box::default()),
                ..HostRun::default()
            },
            folders: dirs.folders(),
            endpoint: dirs.endpoint(),
            backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
            inherited_env: std::env::vars_os().collect(),
        };
        let endpoint = config.endpoint.clone();
        let host = RunningHost::start(config);
        Self {
            client: TestClient::connect(&endpoint, &[]).await,
            host,
            _agent: agent,
            folder,
            _dirs: dirs,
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
