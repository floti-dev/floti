//! llama.cpp's server run for sessions, over the listener they reach it
//! through: `floti-fake-llama` stands for it, which has no model. And the
//! servers of the user's own, which are only asked.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use floti_host::agent_tools::{AgentToolsListener, DirectAccess, DirectRoute, GrantId, GrantScope};
use floti_host::downloads::Piece;
use floti_host::local_models::program::ProgramFrom;
use floti_host::local_models::server::Patience;
use floti_host::local_models::server::router::free_port;
use floti_host::local_models::service::{LocalModels, Works};
use floti_host::local_models::{Given, LocalModelsFrom};
use floti_host::sha256::hex_digest;
use floti_host::testkit::{
    FakeModelServer, PATIENCE, TestDirs, eventually, gguf_model, http_client,
};
use floti_host::update::network::{FetchError, Resume, Stop};
use floti_protocol::channels::local_models::{
    LocalModelOptions, LocalModelProgramStanding, LocalModelStanding, LocalModelsState,
};
use floti_protocol::channels::sessions::SessionDoing;
use floti_protocol::channels::workspace::HostSettings;
use serde_json::{Value, json};
use tokio::sync::watch;

const CHAT: &str = "/v1/chat/completions";
const RESPONSES: &str = "/v1/responses";

struct World {
    models: Arc<LocalModels>,
    listener: AgentToolsListener,
    /// The last state told, and a count that moves whenever anything did.
    told: watch::Receiver<Option<LocalModelsState>>,
    stirred: watch::Receiver<u64>,
    /// The ports llama.cpp was given.
    ports: Arc<Mutex<Vec<u16>>>,
    dirs: TestDirs,
}

/// A session, as far as the models go.
struct Session {
    grant: GrantId,
    access: DirectAccess,
}

impl World {
    /// Models One and Two, and the fake as a llama.cpp of the user's own.
    fn new() -> Self {
        Self::changed(|_, _| ())
    }

    /// With the fake as the user's own, and `change` made to what it is run by.
    fn changed(change: impl FnOnce(&TestDirs, &mut Works)) -> Self {
        let fake = PathBuf::from(env!("CARGO_BIN_EXE_floti-fake-llama"));
        let program = ProgramFrom::Given {
            own: Some(fake),
            archives: None,
        };
        Self::with(program, change)
    }

    fn with(program: ProgramFrom, change: impl FnOnce(&TestDirs, &mut Works)) -> Self {
        let dirs = TestDirs::new();
        let folder = dirs.folder("my models");
        for name in ["One", "Two"] {
            let file = folder.join(format!("{}.gguf", name.to_lowercase()));
            std::fs::write(file, gguf_model(name, 15)).expect("write a model");
        }
        let settings = HostSettings {
            local_model_folders: vec![folder.to_string_lossy().into_owned()],
            ..floti_host::workspace::settings::defaults()
        };
        let (tell, told) = watch::channel(None);
        let (stir, stirred) = watch::channel(0);
        let mut works = Works {
            networks: Box::new(|| Err("There is no network.".to_owned())),
            env: env_with(&[]),
            ..Works::of_the_host(Box::new(move || stir.send_modify(|count| *count += 1)))
        };
        change(&dirs, &mut works);
        let ports = Arc::<Mutex<Vec<u16>>>::default();
        let (given, find) = (Arc::clone(&ports), works.ports);
        works.ports = Arc::new(move || {
            let port = find()?;
            given.lock().unwrap().push(port);
            Ok(port)
        });
        let models = Arc::new(LocalModels::new(
            LocalModelsFrom::Given(Box::new(Given {
                program,
                ..Given::default()
            })),
            None,
            &dirs.data,
            settings,
            works,
            Box::new(move |state| {
                tell.send_replace(Some(state.clone()));
            }),
        ));
        let route = Arc::clone(&models) as Arc<dyn DirectRoute>;
        Self {
            models,
            listener: AgentToolsListener::with_route(Vec::new(), None, Some(route)),
            told,
            stirred,
            ports,
            dirs,
        }
    }

    fn session(&self) -> Session {
        let scope = GrantScope {
            direct: true,
            ..GrantScope::default()
        };
        let grant = self.listener.grant_scoped(&[], scope).expect("it binds");
        let grant = grant.expect("a grant of the models alone");
        Session {
            grant: grant.id,
            access: grant.direct.expect("the way to them"),
        }
    }

    async fn look(&self) {
        let models = Arc::clone(&self.models);
        tokio::task::spawn_blocking(move || models.look())
            .await
            .expect("it looks");
    }

    /// Waits until llama.cpp, at the port it was given last, is gone.
    async fn has_ended(&self) {
        let port = *self.ports.lock().unwrap().last().expect("it was started");
        eventually("llama.cpp has ended", || {
            TcpStream::connect(("127.0.0.1", port)).err().map(|_| ())
        })
        .await;
    }

    /// The id of the model called `name`.
    fn id(&self, name: &str) -> String {
        let state = self.models.state();
        let model = state.models.iter().find(|model| model.name == name);
        model.expect("the model is listed").id.clone()
    }

    /// Has the fake do what `told` says with the model called `name`.
    fn run_with(&self, name: &str, told: &Value) {
        let options = LocalModelOptions {
            extra: Some(vec!["--chat-template-kwargs".to_owned(), told.to_string()]),
            ..LocalModelOptions::default()
        };
        self.models
            .set_options(&self.id(name), Some(options))
            .expect("the options are taken");
    }

    /// A file the fake waits for, and its name as a word.
    fn gate(&self, name: &str) -> (PathBuf, String) {
        let file = self.dirs.root().join(name);
        let word = file.to_string_lossy().into_owned();
        (file, word)
    }

    /// Waits until `wanted` finds what it looks for in the state.
    async fn told<T>(&mut self, what: &str, wanted: impl Fn(&LocalModelsState) -> Option<T>) -> T {
        let mut found = None;
        let waits = self.told.wait_for(|state| {
            found = state.as_ref().and_then(&wanted);
            found.is_some()
        });
        let waited = tokio::time::timeout(PATIENCE, waits).await;
        assert!(waited.is_ok(), "{what} was not told");
        drop(waited);
        found.expect("it was found")
    }

    /// Waits until `session` waits for this, this far.
    async fn does(&mut self, session: &Session, wanted: (SessionDoing, Option<u8>)) {
        let (models, grant) = (Arc::clone(&self.models), session.grant);
        let waits = self
            .stirred
            .wait_for(|_| models.doing(grant).as_ref() == Some(&wanted));
        let waited = tokio::time::timeout(PATIENCE, waits).await.is_ok();
        assert!(
            waited,
            "it does {:?} and not {wanted:?}",
            self.models.doing(grant)
        );
    }
}

/// This process's variables with `more`, and with options for llama.cpp of the
/// user's own, which Floti's never are.
fn env_with(more: &[(&str, &Path)]) -> floti_host::plugins::services::Inherited {
    let theirs = [("LLAMA_ARG_HOST", "0.0.0.0"), ("LLAMA_API_KEY", "theirs")];
    let theirs = theirs.map(|(name, value)| (name.into(), value.into()));
    let more = more.iter();
    let more: Vec<(std::ffi::OsString, std::ffi::OsString)> = more
        .map(|(name, value)| ((*name).into(), value.into()))
        .chain(theirs)
        .collect();
    Arc::new(move || std::env::vars_os().chain(more.clone()).collect())
}

fn open(gate: &PathBuf) {
    std::fs::write(gate, "").expect("open the gate");
}

/// An answer that streams, and what came of it.
struct Answer {
    response: reqwest::Response,
    text: String,
}

impl Answer {
    async fn until(&mut self, words: &str) {
        let reads = async {
            while !self.text.contains(words) {
                let piece = self.response.chunk().await.expect("it goes on");
                let piece = piece.unwrap_or_else(|| panic!("it ended: {}", self.text));
                self.text
                    .push_str(std::str::from_utf8(&piece).expect("text"));
            }
        };
        let read = tokio::time::timeout(PATIENCE, reads).await;
        assert!(read.is_ok(), "no {words:?} came: {}", self.text);
    }

    async fn all(mut self) -> String {
        let reads = async {
            while let Some(piece) = self.response.chunk().await.expect("it goes on") {
                self.text
                    .push_str(std::str::from_utf8(&piece).expect("text"));
            }
        };
        let read = tokio::time::timeout(PATIENCE, reads).await;
        assert!(read.is_ok(), "it did not end: {}", self.text);
        self.text
    }
}

impl Session {
    async fn post(&self, path: &str, body: &Value) -> reqwest::Response {
        let asks = http_client()
            .post(format!("{}{path}", self.access.url))
            .bearer_auth(&self.access.token)
            .body(body.to_string())
            .send();
        let answered = tokio::time::timeout(PATIENCE, asks).await;
        answered.expect("headers come").expect("it is answered")
    }

    async fn asks(&self, path: &str, model: &str) -> Answer {
        let body = json!({ "model": model, "stream": true, "messages": [], "input": [] });
        let response = self.post(path, &body).await;
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        Answer {
            response,
            text: String::new(),
        }
    }
}

/// The run of the fake that gave this answer.
fn run_of(answer: &str) -> &str {
    let (_, rest) = answer.split_once(" run ").expect("it says its run");
    rest.split(' ').next().expect("its name")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_request_starts_the_server_loads_the_model_and_streams_its_answer() {
    let mut world = World::new();
    let session = world.session();
    // Nobody has looked for models yet, as after a restart of the host.
    let list = http_client()
        .get(format!("{}/v1/models", session.access.url))
        .bearer_auth(&session.access.token)
        .send()
        .await
        .expect("it is answered");
    let list: Value = serde_json::from_slice(&list.bytes().await.unwrap()).unwrap();
    let ids: Vec<_> = list["data"].as_array().unwrap().iter().collect();
    let (one, two) = (world.id("One"), world.id("Two"));
    assert_eq!(ids.len(), 2);
    assert_eq!((&ids[0]["id"], &ids[1]["id"]), (&json!(one), &json!(two)));
    assert_eq!(
        (&ids[0]["name"], &ids[0]["context"]),
        (&json!("One"), &json!(32768))
    );
    // One who has it hears when it is another: here once the model is loaded.
    let version = list["version"].as_str().unwrap().to_owned();
    let changed = http_client()
        .get(format!("{}/v1/models/after/{version}", session.access.url))
        .bearer_auth(&session.access.token)
        .send();
    let changed = tokio::spawn(changed);

    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.contains(&format!("{one} load 1 ")), "{answer}");
    assert!(answer.contains("progress true"), "{answer}");
    assert!(answer.ends_with("data: [DONE]\n\n"), "{answer}");
    world
        .told("the model is loaded", |state| {
            let model = state.models.iter().find(|model| model.id == one)?;
            (model.standing == LocalModelStanding::Loaded).then_some(())
        })
        .await;

    let changed = changed.await.unwrap().expect("it is answered");
    let changed: Value = serde_json::from_slice(&changed.bytes().await.unwrap()).unwrap();
    assert_eq!(changed["data"][0]["context"], 24576);
    assert_ne!(changed["version"], version.as_str());

    // As Codex speaks, and an answer that is no stream.
    let answer = session.asks(RESPONSES, &one).await.all().await;
    assert!(answer.contains(&format!("{one} load 1 ")), "{answer}");
    assert!(answer.contains("response.completed"), "{answer}");
    let whole = session.post(CHAT, &json!({ "model": one })).await;
    assert_eq!(whole.status(), 200);
    assert!(whole.text().await.unwrap().contains("load 1 "));

    let refused = session.post(CHAT, &json!({ "model": "another" })).await;
    assert_eq!(refused.status(), 400);
    assert!(refused.text().await.unwrap().contains(
        "The local model another is not on this computer any more. Choose another with /model."
    ));
    let picture = json!({ "type": "image_url", "image_url": { "url": "https://example.com" } });
    let body = json!({ "model": one, "messages": [{ "role": "user", "content": [picture] }] });
    let refused = session.post(CHAT, &body).await;
    assert_eq!(refused.status(), 400);
    assert!(
        refused
            .text()
            .await
            .unwrap()
            .contains("in the request itself")
    );
    for path in ["/models?reload=1", "/health", "/v1/embeddings"] {
        assert_eq!(session.post(path, &json!({})).await.status(), 404, "{path}");
    }

    // The session can be at work with a tool: its next request loads it again.
    eventually("the unload", || world.models.unload(&one).ok()).await;
    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.contains("load 1 "), "another run of it: {answer}");
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sessions_with_two_models_take_turns_and_none_loses_its_model() {
    let mut world = World::new();
    world.look().await;
    let (one, two) = (world.id("One"), world.id("Two"));
    let (gate, word) = world.gate("answered");
    world.run_with("One", &json!({ "fake-answers-at": word }));
    let (first, second) = (world.session(), world.session());

    let mut answers = first.asks(CHAT, &one).await;
    answers.until("load 1 ").await;
    let waits = second.asks(CHAT, &two).await;
    let model = "Two".to_owned();
    let waiting = (SessionDoing::WaitingForModel { model }, None);
    world.does(&second, waiting.clone()).await;
    let busy = world.models.unload(&one).unwrap_err();
    assert!(busy.contains("using this model"), "{busy}");
    open(&gate);
    answers.until("[DONE]").await;

    // Its turn goes on over its next requests, with the model as it was.
    let again = first.asks(CHAT, &one).await.all().await;
    assert!(again.contains(&format!("{one} load 1 ")), "{again}");
    assert_eq!(world.models.doing(second.grant), Some(waiting));

    world.listener.revoke(first.grant);
    let answer = waits.all().await;
    assert!(answer.contains(&format!("{two} load 2 ")), "{answer}");
    assert_eq!(world.models.doing(second.grant), None);
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_told_how_far_its_model_is_loaded_and_its_message_read() {
    let mut world = World::new();
    world.look().await;
    let one = world.id("One");
    let (loaded, loads_at) = world.gate("loaded");
    let (read, reads_at) = world.gate("read");
    world.run_with(
        "One",
        &json!({ "fake-loads-at": loads_at, "fake-reads-at": reads_at }),
    );
    let session = world.session();
    // The answer has begun, though nothing of it is there.
    let mut answer = session.asks(RESPONSES, &one).await;
    let model = "One".to_owned();
    let loading = SessionDoing::LoadingModel { model };
    world.does(&session, (loading, Some(50))).await;
    let progress = world
        .told("how far the load is", |state| {
            let model = state.models.iter().find(|model| model.id == one)?;
            (model.standing == LocalModelStanding::Loading).then_some(model.progress)?
        })
        .await;
    assert_eq!(progress, 50);
    // What Codex counts as life comes while it loads.
    answer.until("response.in_progress").await;
    assert!(!answer.text.contains("prompt_progress"));

    open(&loaded);
    world
        .does(&session, (SessionDoing::ReadingMessage, Some(25)))
        .await;
    open(&read);
    answer.until("response.completed").await;
    assert_eq!(world.models.doing(session.grant), None);
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_is_said_in_the_answer_and_the_next_request_starts_anew() {
    let mut world = World::new();
    world.look().await;
    let one = world.id("One");
    let session = world.session();

    world.run_with("One", &json!({ "fake-load": "room" }));
    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.contains("One did not fit in memory."), "{answer}");
    let problem = world
        .told("why it failed", |state| state.models[0].problem.clone())
        .await;
    assert!(problem.contains("did not fit"), "{problem}");
    let whole = session.post(CHAT, &json!({ "model": one })).await;
    assert_eq!(whole.status(), 500);

    world.run_with("One", &json!({ "fake-load": "words" }));
    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.contains("refused the request."), "{}", answer.len());

    world.run_with("One", &json!({ "fake-dies": "loading" }));
    let answer = session.asks(RESPONSES, &one).await.all().await;
    assert!(answer.contains("response.failed"), "{answer}");
    assert!(answer.contains("invalid_prompt"), "{answer}");
    assert!(answer.contains("One could not be loaded."), "{answer}");

    world.run_with("One", &json!({ "fake-dies": "answering" }));
    let died = session.asks(CHAT, &one).await.all().await;
    assert!(died.contains("llama.cpp stopped while One"), "{died}");

    world.run_with("One", &json!({ "fake-cuts": "yes" }));
    let cut = session.asks(CHAT, &one).await.all().await;
    assert!(cut.contains("llama.cpp stopped while One"), "{cut}");
    assert_ne!(run_of(&died), run_of(&cut), "it was started again");

    world.run_with("One", &json!({}));
    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.ends_with("data: [DONE]\n\n"), "{answer}");
    world
        .told("nothing is wrong", |state| {
            state.models[0].problem.is_none().then_some(())
        })
        .await;
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preset_file_of_the_users_counts_from_the_next_load() {
    let world = World::new();
    let elsewhere = world.dirs.folder("elsewhere").join("three.gguf");
    std::fs::write(elsewhere, gguf_model("Three", 15)).expect("write a model");
    let file = world.dirs.root().join("models.ini");
    let no_room = r#"chat-template-kwargs = {"fake-load":"room"}"#;
    let first = format!("[one]\n{no_room}\n[three]\nmodel = elsewhere/three.gguf\n");
    std::fs::write(&file, first).expect("write the preset file");
    let folder = world.dirs.root().join("my models");
    world.models.follow(&HostSettings {
        local_model_folders: vec![folder.to_string_lossy().into_owned()],
        local_model_preset: Some(file.to_string_lossy().into_owned()),
        ..floti_host::workspace::settings::defaults()
    });
    world.look().await;
    let (one, three) = (world.id("One"), world.id("Three"));
    let session = world.session();

    // Its section's options, unless the user set one.
    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.contains("One did not fit in memory."), "{answer}");
    world.run_with("One", &json!({}));
    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.ends_with("data: [DONE]\n\n"), "{answer}");

    // One that only the file names.
    let loaded = session.asks(CHAT, &three).await.all().await;
    assert!(loaded.ends_with("data: [DONE]\n\n"), "{loaded}");

    let edited = format!("[three]\nmodel = elsewhere/three.gguf\n{no_room}\n");
    std::fs::write(&file, &edited).expect("edit the preset file");
    let still = session.asks(CHAT, &three).await.all().await;
    let load = |answer: &str| {
        let (_, rest) = answer.split_once(" load ").expect("it says its load");
        rest.split(' ').next().map(str::to_owned)
    };
    assert_eq!(run_of(&loaded), run_of(&still));
    assert_eq!(load(&loaded), load(&still), "it was not loaded again");
    // Neither does a file that names it no more, or is broken, take it away.
    for text in ["", "[three\n"] {
        std::fs::write(&file, text).expect("break the preset file");
        let still = session.asks(CHAT, &three).await.all().await;
        assert_eq!(run_of(&loaded), run_of(&still));
        assert_eq!(load(&loaded), load(&still), "it was not loaded again");
    }
    std::fs::write(&file, &edited).expect("mend the preset file");
    eventually("the unload", || world.models.unload(&three).ok()).await;
    let answer = session.asks(CHAT, &three).await.all().await;
    assert!(answer.contains("Three did not fit in memory."), "{answer}");

    let left = std::fs::read_to_string(&file).expect("read the preset file");
    assert_eq!(left, edited);
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_goes_once_the_last_session_that_used_it_has_ended() {
    let mut world = World::new();
    world.look().await;
    let one = world.id("One");
    let options = LocalModelOptions {
        keep_loaded_minutes: Some(0),
        ..LocalModelOptions::default()
    };
    world.models.set_options(&one, Some(options)).unwrap();
    let (first, second) = (world.session(), world.session());
    let answer = first.asks(CHAT, &one).await.all().await;
    second.asks(CHAT, &one).await.all().await;
    world.listener.revoke(first.grant);
    let still = second.asks(CHAT, &one).await.all().await;
    assert_eq!(run_of(&answer), run_of(&still));
    world
        .told("it is loaded", |state| {
            (state.models[0].standing == LocalModelStanding::Loaded).then_some(())
        })
        .await;
    world.listener.revoke(second.grant);
    world
        .told("it is gone", |state| {
            (state.models[0].standing == LocalModelStanding::Unloaded).then_some(())
        })
        .await;
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_waits_for_a_server_that_starts_slowly() {
    let gate = Arc::new(Mutex::new(PathBuf::new()));
    let file = Arc::clone(&gate);
    let mut world = World::changed(move |dirs, works| {
        let listens = dirs.root().join("listens");
        works.env = env_with(&[("FAKE_LLAMA_LISTENS_AT", &listens)]);
        *file.lock().unwrap() = listens;
    });
    world.look().await;
    let one = world.id("One");
    let session = world.session();
    let mut answer = session.asks(RESPONSES, &one).await;
    let model = "One".to_owned();
    let loading = SessionDoing::LoadingModel { model };
    world.does(&session, (loading, None)).await;
    // A sign that it goes on, with nothing to ask yet.
    answer.until("response.in_progress").await;
    assert_eq!(world.ports.lock().unwrap().len(), 1);
    open(&gate.lock().unwrap());
    answer.until("response.completed").await;
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_takes_the_port_first_gets_neither_the_key_nor_a_word() {
    let taken = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let heard = Arc::new(Mutex::new(String::new()));
    let hears = Arc::clone(&heard);
    // It says it is well, as llama.cpp would. It ends with the test's process.
    std::thread::spawn(move || {
        for mut stream in taken.incoming().flatten() {
            let mut said = [0; 4096];
            let read = stream.read(&mut said).unwrap_or(0);
            let said = String::from_utf8_lossy(&said[..read]);
            hears.lock().unwrap().push_str(&said);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        }
    });
    let world = World::changed(move |_, works| {
        let first = Mutex::new(Some(port));
        works.ports = Arc::new(move || match first.lock().unwrap().take() {
            Some(port) => Ok(port),
            None => free_port(),
        });
    });
    world.look().await;
    let session = world.session();
    let answer = session.asks(CHAT, &world.id("One")).await.all().await;
    assert!(answer.ends_with("data: [DONE]\n\n"), "{answer}");
    assert_eq!(world.ports.lock().unwrap().len(), 2, "it had another port");
    assert_eq!(*heard.lock().unwrap(), "", "nothing is asked there");
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_goes_away_while_a_model_loads_does_not_keep_it() {
    let mut world = World::changed(|_, works| works.patience.turn = Duration::ZERO);
    world.look().await;
    let one = world.id("One");
    let (_loads, word) = world.gate("never");
    let options = LocalModelOptions {
        keep_loaded_minutes: Some(0),
        extra: Some(vec![
            "--chat-template-kwargs".to_owned(),
            json!({ "fake-loads-at": word }).to_string(),
        ]),
        ..LocalModelOptions::default()
    };
    world.models.set_options(&one, Some(options)).unwrap();
    let session = world.session();
    let answer = session.asks(CHAT, &one).await;
    let model = "One".to_owned();
    let loading = SessionDoing::LoadingModel { model };
    world.does(&session, (loading, Some(50))).await;
    drop(answer);
    // The session is open still, and has asked nothing that was answered.
    world.has_ended().await;
    assert_eq!(world.models.doing(session.grant), None);
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_stands_still_is_given_up_and_its_server_ended() {
    for (gate, does) in [
        ("fake-loads-at", "loading"),
        ("fake-answers-at", "answering"),
    ] {
        let short = Duration::from_millis(100);
        let mut world = World::changed(move |_, works| {
            works.patience = if does == "loading" {
                Patience {
                    load: short,
                    ..Patience::default()
                }
            } else {
                Patience {
                    answer: short,
                    ..Patience::default()
                }
            };
        });
        world.look().await;
        let one = world.id("One");
        let (_never, word) = world.gate("never");
        world.run_with("One", &json!({ gate: word }));
        let session = world.session();
        let answer = session.asks(CHAT, &one).await.all().await;
        let why = format!("One stopped {does}, so Floti ended llama.cpp. Try again.");
        assert!(answer.contains(&why), "{answer}");
        world
            .told("why", |state| {
                (state.models[0].problem.as_ref() == Some(&why)).then_some(())
            })
            .await;
        world.has_ended().await;
        world.listener.stop().await;
    }
}

/// The fake as the publisher's builds come.
fn zipped_fake() -> Vec<u8> {
    let fake = std::fs::read(env!("CARGO_BIN_EXE_floti-fake-llama")).expect("read the fake");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let name = format!("llama-server{}", std::env::consts::EXE_SUFFIX);
    zip.start_file(name, stored).unwrap();
    zip.write_all(&fake).unwrap();
    zip.finish().unwrap().into_inner()
}

fn archive(name: &str, body: &[u8]) -> Piece {
    Piece {
        name: name.to_owned(),
        url: url::Url::parse(&format!("https://example.com/{name}")).unwrap(),
        bytes: body.len() as u64,
        sha256: hex_digest(body),
        program: false,
    }
}

/// A server with one file, which it holds back until it is let go.
struct Serves {
    body: Vec<u8>,
    go: Arc<Stop>,
}

impl Resume for Serves {
    fn get_from(
        &self,
        _url: &url::Url,
        from: u64,
        _limit: u64,
        stop: &Stop,
        sink: &mut dyn FnMut(u64, &[u8]) -> std::io::Result<()>,
    ) -> Result<(), FetchError> {
        let (from_at, half) = (usize::try_from(from).unwrap(), self.body.len() / 2);
        if from_at < half {
            sink(from, &self.body[from_at..half]).map_err(FetchError::Sink)?;
        }
        while !self.go.is_asked_within(Duration::from_millis(5)) {
            if stop.is_asked() {
                return Err(FetchError::Cut("it was stopped".to_owned()));
            }
        }
        let at = from_at.max(half);
        sink(at as u64, &self.body[at..]).map_err(FetchError::Sink)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn llama_cpp_is_downloaded_when_asked_for_run_and_deleted_again() {
    let body = zipped_fake();
    let archive = archive("llama-b1-bin-test.zip", &body);
    let program = ProgramFrom::Given {
        own: None,
        archives: Some(vec![archive]),
    };
    let (go, asked) = (Arc::<Stop>::default(), Arc::new(Mutex::new(0)));
    let (let_go, count) = (Arc::clone(&go), Arc::clone(&asked));
    let mut world = World::with(program, |_, works| {
        works.networks = Box::new(move || {
            *count.lock().unwrap() += 1;
            let (body, go) = (body.clone(), Arc::clone(&let_go));
            Ok(Box::new(Serves { body, go }))
        });
    });
    let standing = |wanted: LocalModelProgramStanding| {
        move |state: &LocalModelsState| {
            let program = &state.program;
            (program.standing == wanted && !state.looking).then_some(program.here)
        }
    };
    let blocking = |world: &World, does: fn(&LocalModels) -> Result<(), String>| {
        let models = Arc::clone(&world.models);
        async move {
            let done = tokio::task::spawn_blocking(move || does(&models)).await;
            done.expect("it is done")
        }
    };
    world.look().await;
    let missing = standing(LocalModelProgramStanding::Missing);
    assert_eq!(world.told("it is not here", missing).await, 0);
    let one = world.id("One");
    let session = world.session();
    let refused = session.post(CHAT, &json!({ "model": one })).await;
    assert!(refused.text().await.unwrap().contains("Download it"));
    assert_eq!(*asked.lock().unwrap(), 0, "nothing asks for it by itself");

    // Stopped half way, and gone on with.
    blocking(&world, LocalModels::download).await.unwrap();
    let half = |state: &LocalModelsState| {
        let program = &state.program;
        let downloads = program.standing == LocalModelProgramStanding::Downloading;
        (downloads && program.here == program.bytes / 2).then_some(())
    };
    world.told("half of it is here", half).await;
    blocking(&world, LocalModels::stop_download).await.unwrap();
    let missing = standing(LocalModelProgramStanding::Missing);
    assert!(world.told("it was stopped", missing).await > 0);
    go.ask();
    blocking(&world, LocalModels::download).await.unwrap();
    let ready = standing(LocalModelProgramStanding::Ready);
    world.told("it is here", ready).await;

    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.contains(&format!("{one} load 1 ")), "{answer}");
    let busy = blocking(&world, LocalModels::remove_program).await;
    assert!(busy.unwrap_err().contains("using llama.cpp"));
    world.listener.revoke(session.grant);
    // Its server is ended first, though the model is loaded still.
    blocking(&world, LocalModels::remove_program).await.unwrap();
    let missing = standing(LocalModelProgramStanding::Missing);
    assert_eq!(world.told("it is deleted", missing).await, 0);
    let folder = world.models.state().program.folder;
    let left = std::fs::read_dir(folder).map_or(0, Iterator::count);
    assert_eq!(left, 0, "nothing of it stays");
    world.listener.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_build_for_cuda_that_finds_no_card_gives_way_to_another() {
    let body = zipped_fake();
    let archives = ["llama-b1-bin-cuda-1.zip", "llama-b1-bin-vulkan.zip"];
    let program = ProgramFrom::Given {
        own: None,
        archives: Some(archives.map(|name| archive(name, &body)).to_vec()),
    };
    let go = Arc::<Stop>::default();
    go.ask();
    let mut world = World::with(program, |_, works| {
        works.networks = Box::new(move || {
            let (body, go) = (body.clone(), Arc::clone(&go));
            Ok(Box::new(Serves { body, go }))
        });
    });
    world.look().await;
    let models = Arc::clone(&world.models);
    let begun = tokio::task::spawn_blocking(move || models.download()).await;
    begun.expect("it is done").expect("it begins");
    world
        .told("one of them is here", |state| {
            (state.program.standing == LocalModelProgramStanding::Ready).then_some(())
        })
        .await;
    let folder = PathBuf::from(world.models.state().program.folder);
    let build = |archive: &str| folder.join(archive.trim_end_matches(".zip"));
    assert!(build(archives[1]).is_dir());
    // Deleted once the other stands in for it.
    eventually("the first build is gone", || {
        (!build(archives[0]).exists()).then_some(())
    })
    .await;
    let session = world.session();
    let one = world.id("One");
    let answer = session.asks(CHAT, &one).await.all().await;
    assert!(answer.contains("load 1 "), "{answer}");
    world.listener.stop().await;
}

/// A world whose user added `server`, with no llama.cpp in it.
async fn world_with(server: &FakeModelServer) -> World {
    let mut world = World::with(ProgramFrom::Nowhere, |_, _| ());
    world.models.follow(&HostSettings {
        local_model_servers: vec![server.address()],
        ..floti_host::workspace::settings::defaults()
    });
    world.look().await;
    world
        .told("the server's models are listed", |state| {
            state
                .models
                .iter()
                .any(|model| model.server.is_some())
                .then_some(())
        })
        .await;
    world
}

/// The last thing `server` was asked by a session, and its body.
fn last_asked(server: &FakeModelServer) -> (String, String) {
    let asked = server.asked().pop().expect("it was asked");
    assert!(asked.key.is_none());
    (asked.what, String::from_utf8(asked.body).expect("text"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_goes_to_the_users_server_word_for_word_but_for_the_models_name() {
    let ollama = FakeModelServer::ollama();
    let world = world_with(&ollama).await;
    let session = world.session();
    let id = world.id("writer");
    assert_eq!(id, format!("127.0.0.1:{}/writer:latest", ollama.port()));

    let answer = session.asks(CHAT, &id).await.all().await;
    assert!(answer.contains("writer:latest answers"), "{answer}");
    assert!(answer.ends_with("data: [DONE]\n\n"), "{answer}");
    let (what, body) = last_asked(&ollama);
    assert_eq!(what, "POST /v1/chat/completions");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({ "model": "writer:latest", "stream": true, "messages": [], "input": [] })
    );

    let answer = session.asks(RESPONSES, &id).await.all().await;
    assert!(answer.contains("response.completed"), "{answer}");
    assert_eq!(last_asked(&ollama).0, "POST /v1/responses");
    let whole = session.post(CHAT, &json!({ "model": id })).await;
    assert_eq!(whole.status(), 200);
    assert!(
        whole
            .text()
            .await
            .unwrap()
            .contains("writer:latest answers")
    );

    // It was asked what it has, and what a session asked: nothing that starts,
    // loads or sets anything there, and Floti started nothing here.
    assert_eq!(
        ollama.questions(),
        [
            "GET /",
            "GET /api/ps",
            "GET /api/tags",
            "GET /api/version",
            "GET /lmstudio-greeting",
            "GET /v1/models",
            "POST /api/show",
            "POST /v1/chat/completions",
            "POST /v1/responses",
        ]
    );
    assert!(world.ports.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_whose_server_fails_it_is_told_so_by_the_servers_name() {
    let mut ollama = FakeModelServer::ollama();
    let world = world_with(&ollama).await;
    let session = world.session();
    let id = world.id("writer");
    let error = |why: &str| json!({ "error": { "message": why, "type": "api_error" } });

    ollama.answer(
        "POST /v1/chat/completions",
        400,
        error("the prompt is too long"),
    );
    let answer = session.asks(CHAT, &id).await.all().await;
    assert!(answer.contains("the prompt is too long"), "{answer}");
    ollama.answer("POST /v1/chat/completions", 401, error("no key"));
    let answer = session.asks(CHAT, &id).await.all().await;
    assert!(answer.contains("Ollama wants a key"), "{answer}");
    ollama.answer("POST /v1/responses", 404, json!("404 page not found"));
    let answer = session.asks(RESPONSES, &id).await.all().await;
    assert!(
        answer.contains("Ollama does not have the Responses API"),
        "{answer}"
    );

    ollama.quit();
    let answer = session.asks(CHAT, &id).await.all().await;
    assert!(answer.contains("Ollama does not answer."), "{answer}");
    // It is back, with no look between.
    ollama.listen();
    ollama.answer(
        "POST /v1/chat/completions",
        200,
        json!({ "error": "it is odd" }),
    );
    let answer = session.asks(CHAT, &id).await.all().await;
    assert!(answer.contains("it is odd"), "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_a_server_breaks_off_is_said_to_be_that() {
    let other = FakeModelServer::other();
    let world = world_with(&other).await;
    let id = world.id("org/model");
    other.cut();
    let answer = world.session().asks(CHAT, &id).await.all().await;
    let name = format!("127.0.0.1:{}", other.port());
    assert!(
        answer.contains(&format!("{name} stopped before its answer was whole")),
        "{answer}"
    );
}
