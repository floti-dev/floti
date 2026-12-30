//! Voice typing through a running host: its pieces come from a server on
//! loopback, its engine is the fake in `testkit/fake_engine.rs`, which runs as
//! a program of its own and hears words where a real one hears sound.
//!
//! How a download goes on, and who waits for whom, is `src/speech`'s to show.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::server::{HostConfig, HostRun};
use floti_host::sha256::hex_digest;
use floti_host::speech::cleanup::CLEANUP_FOLDER;
use floti_host::speech::samples::SAMPLES_FOLDER;
use floti_host::speech::service::SPEECH_FOLDER;
use floti_host::speech::{Piece, SpeechFrom};
use floti_host::testkit::{FakeAgent, RunningHost, TestClient, TestDirs, eventually};
use floti_protocol::bytes::Bytes;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::panels::{PanelAddRequest, PanelOwner, PanelShows, PanelsAdd};
use floti_protocol::channels::sessions::{SessionStart, StartSessionRequest};
use floti_protocol::channels::speech::{
    SoundEncoding, SoundForm, SpeechCancel, SpeechFinish, SpeechPart, SpeechPartName, SpeechSound,
    SpeechSoundRequest, SpeechStanding, SpeechStart, SpeechStartRequest, SpeechState, SpeechText,
    SpeechTextRequest, SpeechTurnOff, SpeechTurnOffRequest, SpeechTurnOn, SpeechTurnOnRequest,
};
use floti_protocol::channels::workspace::{
    HostSettingsPatch, ReadSettings, SpeechWord, WriteSettings,
};
use url::Url;

use crate::common::{Served, Server};

const STATUS: u64 = 50;

/// A host with voice typing to download, and a client that follows it.
struct World {
    client: TestClient,
    host: RunningHost,
    server: Server,
    /// Each in place until the host that uses it has stopped.
    _agent: FakeAgent,
    dirs: TestDirs,
}

impl World {
    async fn start(model: &str) -> Self {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let server = Server::start();
        let engine = Path::new(env!("CARGO_BIN_EXE_floti-fake-engine"));
        let name = engine.file_name().unwrap().to_str().unwrap();
        // The cleanup has the same program, given its model in another way.
        let mut pieces = Vec::new();
        for (name, body, program) in [
            (name, std::fs::read(engine).unwrap(), true),
            ("model", model.as_bytes().to_vec(), false),
        ] {
            pieces.push(Piece {
                name: name.to_owned(),
                url: Url::parse(&server.url(&format!("/{name}"))).unwrap(),
                bytes: body.len() as u64,
                sha256: hex_digest(&body),
                program,
            });
            server.serve(&format!("/{name}"), Served::Body(body));
        }
        let config = HostConfig {
            run: HostRun {
                speech: SpeechFrom::Pieces(pieces.clone()),
                speech_cleanup: SpeechFrom::Pieces(pieces),
                ..HostRun::default()
            },
            folders: dirs.folders(),
            endpoint: dirs.endpoint(),
            backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
            inherited_env: std::env::vars_os().collect(),
        };
        let endpoint = config.endpoint.clone();
        let host = RunningHost::start(config);
        let client = TestClient::connect(&endpoint, &["terminal"]).await;
        Self {
            client,
            host,
            server,
            _agent: agent,
            dirs,
        }
    }

    /// With voice typing turned on, once it is ready.
    async fn ready(model: &str) -> Self {
        let mut world = Self::start(model).await;
        world.client.subscribe_on(STATUS, "speech:status").await;
        world.turn_on().await;
        world
            .stands(|part| part.standing == SpeechStanding::Ready)
            .await;
        world
    }

    async fn turn_on(&mut self) {
        self.turn_on_part(SpeechPartName::Speech).await;
    }

    async fn turn_on_part(&mut self, part: SpeechPartName) {
        self.client
            .request::<SpeechTurnOn>(&SpeechTurnOnRequest { part })
            .await
            .expect("it is turned on");
    }

    async fn turn_off(&mut self, remove: bool) {
        self.turn_off_part(SpeechPartName::Speech, remove).await;
    }

    async fn turn_off_part(&mut self, part: SpeechPartName, remove: bool) {
        self.client
            .request::<SpeechTurnOff>(&SpeechTurnOffRequest { part, remove })
            .await
            .expect("it is turned off");
    }

    async fn stands(&mut self, wanted: impl Fn(&SpeechPart) -> bool) -> SpeechPart {
        self.client
            .event_on(STATUS, "how voice typing stands", |state: &SpeechState| {
                wanted(&state.speech)
            })
            .await
            .speech
    }

    async fn cleanup_stands(&mut self, wanted: impl Fn(&SpeechPart) -> bool) -> SpeechPart {
        self.client
            .event_on(STATUS, "how the cleanup stands", |state: &SpeechState| {
                state.cleanup.as_ref().is_some_and(&wanted)
            })
            .await
            .cleanup
            .expect("there is one")
    }

    async fn begin(&mut self) -> Result<u64, String> {
        self.begin_as(SoundEncoding::Pcm16).await
    }

    async fn begin_as(&mut self, encoding: SoundEncoding) -> Result<u64, String> {
        let form = SoundForm {
            encoding,
            ..SoundForm::SPEECH
        };
        self.client
            .request::<SpeechStart>(&SpeechStartRequest { form })
            .await
            .map(|started| started.id)
            .map_err(|refused| refused.message)
    }

    /// Says `words`, in two pieces.
    async fn say(&mut self, words: &str) -> Result<SpeechText, String> {
        let (first, second) = words.as_bytes().split_at(words.len() / 2);
        self.say_pieces(SoundEncoding::Pcm16, &[first.into(), second.into()])
            .await
    }

    /// Says `words` as a phone sends its sound, which is a piece for every two
    /// letters here: the sample they are, and one code that changes nothing.
    async fn say_from_a_phone(&mut self, words: &str) -> Result<SpeechText, String> {
        let (letters, odd) = words.as_bytes().as_chunks::<2>();
        assert!(odd.is_empty(), "two letters are a sample");
        let pieces: Vec<Vec<u8>> = letters.iter().map(|[a, b]| vec![*a, *b, 0, 1, 0]).collect();
        self.say_pieces(SoundEncoding::ImaAdpcm, &pieces).await
    }

    async fn say_pieces(
        &mut self,
        encoding: SoundEncoding,
        pieces: &[Vec<u8>],
    ) -> Result<SpeechText, String> {
        let id = self.begin_as(encoding).await?;
        for piece in pieces {
            self.client
                .request::<SpeechSound>(&SpeechSoundRequest {
                    id,
                    sound: Bytes::from(piece.as_slice()),
                })
                .await
                .map_err(|refused| refused.message)?;
        }
        self.client
            .request::<SpeechFinish>(&SpeechTextRequest { id })
            .await
            .map_err(|refused| refused.message)
    }

    fn files(&self) -> Vec<PathBuf> {
        let mut files = files_under(&self.dirs.data.join(SPEECH_FOLDER));
        files.extend(files_under(&self.dirs.data.join(CLEANUP_FOLDER)));
        files
    }

    async fn stop(self) {
        let Self {
            client,
            host,
            server,
            _agent,
            dirs,
        } = self;
        drop(client);
        host.stop(HostStopReason::Stop).await;
        drop(server);
        drop(dirs);
    }
}

fn files_under(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            files.extend(files_under(&entry.path()));
        } else {
            files.push(entry.path());
        }
    }
    files
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_said_comes_back_as_the_user_would_have_typed_it_and_is_kept_nowhere() {
    let mut world = World::start("a model").await;
    let before = world
        .client
        .state_on(STATUS, "speech:status", "a state", |_: &SpeechState| true)
        .await;
    assert_eq!(before.speech.standing, SpeechStanding::Off);
    assert_eq!(before.speech.here, 0);
    assert!(before.speech.bytes > 7, "the size is said before");
    let cleanup = before.cleanup.expect("there is one for this computer");
    assert_eq!(cleanup.standing, SpeechStanding::Off);
    assert_eq!(world.begin().await.unwrap_err(), "Speech dictation is off.");
    assert!(world.files().is_empty(), "nothing is downloaded");

    world.turn_on().await;
    let ready = world
        .stands(|part| part.standing == SpeechStanding::Ready)
        .await;
    assert_eq!(ready.here, ready.bytes);
    let settings = world.client.request::<ReadSettings>(&()).await.unwrap();
    assert!(settings.speech, "it is the setting that is on");

    // A session, a file open beside it and a word of the user's own.
    let session = world
        .client
        .request::<SessionStart>(&StartSessionRequest {
            cwd: world.dirs.folder("Longship").to_string_lossy().into_owned(),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .expect("the session starts");
    world
        .client
        .request::<PanelsAdd>(&PanelAddRequest {
            owner: PanelOwner::Session {
                session: session.thread.expect("its lasting id"),
            },
            shows: PanelShows::File {
                path: world
                    .dirs
                    .folder("Longship")
                    .join("Runestone")
                    .to_string_lossy()
                    .into_owned(),
            },
            maker: None,
            kept: false,
            replaces: None,
        })
        .await
        .expect("the panel is added");
    world
        .client
        .request::<WriteSettings>(&HostSettingsPatch {
            speech_words: Some(vec![SpeechWord {
                word: "Trackr".into(),
                heard: vec!["tracker".into()],
                what: None,
            }]),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the words are kept");

    let said = "um the xylophone in longship and runestone goes to tracker";
    let text = world.say(said).await.unwrap();
    assert_eq!(text.heard, text.text, "nothing cleaned it up");
    for name in ["Longship", "Runestone", "Trackr"] {
        assert!(text.text.contains(name), "{}", text.text);
    }
    assert!(!text.text.starts_with("um"), "{}", text.text);
    assert_eq!(world.say("").await.unwrap().text, "");

    assert!(!world.dirs.data.join(SAMPLES_FOLDER).exists());
    for file in files_under(world.dirs.root()) {
        // One the host holds locked cannot be read here, and holds no text.
        let Ok(kept) = std::fs::read(&file) else {
            continue;
        };
        let found = kept.windows(9).any(|bytes| bytes == b"xylophone");
        assert!(!found, "what was said is in {}", file.display());
    }
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_crashes_fails_that_text_and_the_next_has_another() {
    let mut world = World::ready("a model").await;
    let failed = world.say("crash").await.unwrap_err();
    assert!(failed.contains("Try again"), "{failed}");
    assert_eq!(world.say("hello").await.unwrap().heard, "hello");

    let id = world.begin().await.unwrap();
    let request = SpeechTextRequest { id };
    world
        .client
        .request::<SpeechCancel>(&request)
        .await
        .unwrap();
    let over = world.client.request::<SpeechFinish>(&request).await;
    assert_eq!(over.unwrap_err().message, "That recording is over.");
    let other = SoundForm {
        rate: 48_000,
        ..SoundForm::SPEECH
    };
    let refused = world
        .client
        .request::<SpeechStart>(&SpeechStartRequest { form: other })
        .await;
    assert!(refused.is_err());
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_cannot_be_loaded_says_why() {
    let mut world = World::ready("broken").await;
    assert_eq!(
        world.say("hello").await.unwrap_err(),
        "The model could not be read."
    );
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn turned_off_it_keeps_the_model_unless_it_is_to_go_too() {
    let mut world = World::ready("a model").await;
    // With the engine running, which holds its own file on Windows.
    world.say("hello").await.unwrap();
    world.turn_off(false).await;
    let off = world
        .stands(|part| part.standing == SpeechStanding::Off)
        .await;
    assert_eq!(off.here, off.bytes);
    assert_eq!(world.begin().await.unwrap_err(), "Speech dictation is off.");

    world.turn_on().await;
    world
        .stands(|part| part.standing == SpeechStanding::Ready)
        .await;
    world.say("hello").await.unwrap();
    world.turn_off(true).await;
    world.stands(|part| part.here == 0).await;
    assert_eq!(world.files(), Vec::<PathBuf>::new());
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cleaned_up_a_text_has_the_last_word_of_the_model_and_the_heard_one_beside_it() {
    let mut world = World::ready("a model").await;
    world.turn_on_part(SpeechPartName::Cleanup).await;
    let is_ready = |part: &SpeechPart| part.standing == SpeechStanding::Ready;
    world.cleanup_stands(is_ready).await;
    let own = SpeechWord {
        word: "Trackr".into(),
        heard: vec!["tracker".into()],
        what: Some("keeps tasks and epics".into()),
    };
    world
        .client
        .request::<WriteSettings>(&HostSettingsPatch {
            speech_words: Some(vec![own]),
            ..HostSettingsPatch::default()
        })
        .await
        .expect("the words are kept");

    let text = world.say("we basically keep the epic in tracker").await;
    let text = text.unwrap();
    assert_eq!(text.heard, "we basically keep the epic in Trackr");
    assert_eq!(text.text, "we keep the epic in Trackr");
    let text = world.say("basically a tracker").await.unwrap();
    assert_eq!(text.text, text.heard, "three words are too few");

    world.turn_off_part(SpeechPartName::Cleanup, false).await;
    let is_off = |part: &SpeechPart| part.standing == SpeechStanding::Off;
    world.cleanup_stands(is_off).await;
    let text = world.say("we basically keep it as it is").await.unwrap();
    assert_eq!(text.text, text.heard);

    // It goes with what it works on.
    world.turn_on_part(SpeechPartName::Cleanup).await;
    world.cleanup_stands(is_ready).await;
    world.turn_off(true).await;
    let settings = world.client.request::<ReadSettings>(&()).await.unwrap();
    assert!(!settings.speech && !settings.speech_cleanup);
    assert_eq!(world.files(), Vec::<PathBuf>::new());
    let part = SpeechPartName::Cleanup;
    let alone = world
        .client
        .request::<SpeechTurnOn>(&SpeechTurnOnRequest { part })
        .await;
    assert!(alone.unwrap_err().message.contains("Speech dictation"));
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn with_the_folder_for_it_there_a_dictation_is_kept_as_a_sample() {
    let mut world = World::ready("a model").await;
    world.turn_on_part(SpeechPartName::Cleanup).await;
    world
        .cleanup_stands(|part| part.standing == SpeechStanding::Ready)
        .await;
    let folder = world.dirs.data.join(SAMPLES_FOLDER);
    std::fs::create_dir(&folder).unwrap();

    world.say("").await.unwrap();
    let id = world.begin().await.unwrap();
    let request = SpeechTextRequest { id };
    let cancelled = world.client.request::<SpeechCancel>(&request).await;
    cancelled.unwrap();
    let said = "um we basically keep the epic open";
    let from_a_phone = "um we basically open a second page";
    world.say(said).await.unwrap();
    world.say_from_a_phone(from_a_phone).await.unwrap();

    let kept = eventually("both are kept", || {
        let files = files_under(&folder);
        let is_told = |file: &&PathBuf| file.extension().is_some_and(|kind| kind == "json");
        (files.iter().filter(is_told).count() == 2).then_some(files)
    })
    .await;
    assert_eq!(
        kept.len(),
        4,
        "the empty and the cancelled one left nothing"
    );
    for (said, heard, text, encoding) in [
        (
            said,
            "we basically keep the epic open",
            "we keep the epic open",
            "pcm16",
        ),
        (
            from_a_phone,
            "we basically open a second page",
            "we open a second page",
            "imaAdpcm",
        ),
    ] {
        let (sound, told) = kept
            .iter()
            .filter(|file| file.extension().is_some_and(|kind| kind == "json"))
            .map(|file| {
                let told = std::fs::read(file).unwrap();
                let told: serde_json::Value = serde_json::from_slice(&told).unwrap();
                (file.with_extension("wav"), told)
            })
            .find(|(_, told)| told["encoding"] == encoding)
            .expect("one in each encoding");
        assert_eq!(told["said"], said);
        assert_eq!(told["heard"], heard);
        assert_eq!(told["text"], text);
        assert_eq!(told["improved"]["asked"], true);
        assert_eq!(&std::fs::read(sound).unwrap()[44..], said.as_bytes());
    }
    world.stop().await;
}
