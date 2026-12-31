use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;

use floti_speech_engine::{FromEngine, ToEngine};
use tokio::sync::mpsc::{Receiver, Sender, channel};
use url::Url;

use super::*;
use crate::sha256::hex_digest;
use crate::speech::engine::Running;
use crate::testkit::{PATIENCE, TestDirs};
use crate::update::network::{FetchError, Resume};

const ENGINE: &[u8] = b"an engine";

/// A server that is asked for nothing until the test lets it answer, and
/// fails when the test says so.
struct Server {
    answers: Arc<Mutex<mpsc::Receiver<bool>>>,
    asked: Arc<AtomicU32>,
}

impl Resume for Server {
    fn get_from(
        &self,
        _url: &Url,
        from: u64,
        _limit: u64,
        stop: &Stop,
        sink: &mut dyn FnMut(u64, &[u8]) -> io::Result<()>,
    ) -> Result<(), FetchError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let start = usize::try_from(from).unwrap();
        if start == 0 {
            sink(0, &ENGINE[..4]).map_err(FetchError::Sink)?;
        }
        let answers = lock(&self.answers);
        loop {
            if stop.is_asked_within(Duration::from_millis(1)) {
                return Err(FetchError::Failed("stopped".into()));
            }
            match answers.try_recv() {
                Ok(true) => return sink(4, &ENGINE[4..]).map_err(FetchError::Sink),
                Ok(false) => return Err(FetchError::Failed("no way there".into())),
                Err(_) => {}
            }
        }
    }
}

/// An engine as a test plays it. It exits when the test drops it, whatever it
/// was told.
struct Played {
    say: Sender<FromEngine>,
    _heard: Receiver<ToEngine>,
}

/// Hands each engine that is started to the test.
struct Stage(Mutex<mpsc::Sender<Played>>);

impl Engines for Stage {
    fn start(&self) -> Running {
        let (to, heard) = channel(100);
        let (say, said) = channel(100);
        let played = Played { say, _heard: heard };
        let _ = lock(&self.0).send(played);
        Running::new(to, said, || {})
    }
}

/// The one file the tests download.
fn engine_piece() -> Piece {
    Piece {
        name: "engine".into(),
        url: Url::parse("https://example.com/engine").unwrap(),
        bytes: ENGINE.len() as u64,
        sha256: hex_digest(ENGINE),
        program: true,
    }
}

struct World {
    engines: mpsc::Receiver<Played>,
    speech: Speech,
    told: mpsc::Receiver<SpeechPart>,
    answer: mpsc::Sender<bool>,
    asked: Arc<AtomicU32>,
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        Self::over(TestDirs::new())
    }

    fn over(dirs: TestDirs) -> Self {
        let (tell, told) = mpsc::channel();
        let (answer, answers) = mpsc::channel();
        let answers = Arc::new(Mutex::new(answers));
        let asked = Arc::new(AtomicU32::new(0));
        let asking = Arc::clone(&asked);
        let (started, engines) = mpsc::channel();
        let speech = Speech::with(
            Some(vec![engine_piece()]),
            &dirs.data,
            Box::new(move |state| {
                let _ = tell.send(state.clone());
            }),
            Box::new(move || {
                Ok(Box::new(Server {
                    answers: Arc::clone(&answers),
                    asked: Arc::clone(&asking),
                }))
            }),
            &[],
            Arc::new(Stage(Mutex::new(started))),
        );
        Self {
            engines,
            speech,
            told,
            answer,
            asked,
            dirs,
        }
    }

    /// One that is on and ready, and its following of the setting.
    fn ready() -> (Self, impl Fn(bool) + Send + Sync) {
        let world = Self::new();
        let turn = world.speech.follow();
        turn(true);
        world.answer.send(true).unwrap();
        world.told(|part| part.standing == SpeechStanding::Ready);
        (world, turn)
    }

    fn engine(&self) -> Played {
        self.engines.recv_timeout(PATIENCE).expect("one is started")
    }

    fn file(&self) -> std::path::PathBuf {
        self.dirs.data.join(SPEECH_FOLDER).join("engine")
    }

    /// The next state told that `wanted` accepts.
    fn told(&self, wanted: impl Fn(&SpeechPart) -> bool) -> SpeechPart {
        loop {
            let part = self.told.recv_timeout(PATIENCE).expect("it is told");
            if wanted(&part) {
                return part;
            }
        }
    }
}

fn failed(part: &SpeechPart) -> bool {
    matches!(part.standing, SpeechStanding::Failed { .. })
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_downloaded_until_it_is_turned_on_and_then_once() {
    let world = World::new();
    let off = world.speech.state();
    assert_eq!(off.standing, SpeechStanding::Off);
    assert_eq!((off.bytes, off.here), (9, 0), "the size is said before");
    assert!(
        world
            .speech
            .start(ClientId(1), SoundEncoding::Pcm16, None)
            .is_err()
    );
    let turn = world.speech.follow();
    turn(false);
    assert_eq!(world.asked.load(Ordering::SeqCst), 0);
    assert!(!world.dirs.data.join(SPEECH_FOLDER).exists());

    turn(true);
    world.told(|part| part.standing == SpeechStanding::Downloading && part.here == 4);
    assert!(
        world
            .speech
            .start(ClientId(1), SoundEncoding::Pcm16, None)
            .is_err()
    );
    // Any other setting is written: it is told again that it is on.
    turn(true);
    world.answer.send(true).unwrap();
    let ready = world.told(|part| part.standing == SpeechStanding::Ready);
    assert_eq!(ready.here, 9);
    assert_eq!(world.asked.load(Ordering::SeqCst), 1);

    // Off and on again, and in the next host, it is there.
    turn(false);
    let off = world.told(|part| part.standing == SpeechStanding::Off);
    assert_eq!(off.here, 9);
    turn(true);
    world.told(|part| part.standing == SpeechStanding::Ready);
    let World { speech, dirs, .. } = world;
    drop(speech);
    let next = World::over(dirs);
    next.speech.follow()(true);
    next.told(|part| part.standing == SpeechStanding::Ready);
    assert_eq!(next.asked.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_failed_goes_on_when_it_is_asked_for_again_and_not_by_itself() {
    let world = World::new();
    let turn = world.speech.follow();
    turn(true);
    world.answer.send(false).unwrap();
    // The try after the one that brought something fails too, and ends it.
    world.answer.send(false).unwrap();
    let part = world.told(failed);
    assert_eq!(part.here, 4);
    let asked = world.asked.load(Ordering::SeqCst);
    turn(true);
    assert_eq!(world.asked.load(Ordering::SeqCst), asked);
    world.speech.again();
    world.answer.send(true).unwrap();
    world.told(|part| part.standing == SpeechStanding::Ready);
}

#[tokio::test(flavor = "multi_thread")]
async fn turned_off_a_download_stops_and_what_came_can_be_deleted() {
    let world = World::new();
    let turn = world.speech.follow();
    turn(true);
    world.told(|part| part.here == 4);
    // On, nothing is deleted.
    tokio::task::block_in_place(|| world.speech.remove()).unwrap();
    turn(false);
    let off = world.told(|part| part.standing == SpeechStanding::Off);
    assert_eq!(off.here, 4);
    tokio::task::block_in_place(|| world.speech.remove()).unwrap();
    world.told(|part| part.standing == SpeechStanding::Off && part.here == 0);
    let left = std::fs::read_dir(world.dirs.data.join(SPEECH_FOLDER)).unwrap();
    assert_eq!(left.count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn where_it_cannot_run_nothing_is_downloaded_and_what_is_there_can_be_deleted() {
    const WHY: &str = "This computer is too small.";
    // Downloaded before the computer counted as too small.
    let (world, turn) = World::ready();
    turn(false);
    let World { speech, dirs, .. } = world;
    drop(speech);
    let (tell, told) = mpsc::channel();
    let folder = dirs.data.join(SPEECH_FOLDER);
    let made = Made {
        pieces: Some(vec![engine_piece()]),
        unfit: Some(WHY),
        files: Files::new(folder.clone(), "voice typing"),
        networks: Box::new(|| unreachable!("nothing is downloaded")),
        pauses: &[],
        tell: Box::new(move |state| tell.send(state.clone()).unwrap()),
    };
    let stage = Arc::new(Stage(Mutex::new(mpsc::channel().0)));
    let speech = Speech::make(made, |_| Talks::new(stage, Box::new(|| {})));
    let part = speech.state();
    assert_eq!(part.standing, SpeechStanding::Unavailable);
    assert_eq!((part.bytes, part.here), (0, ENGINE.len() as u64));
    assert_eq!(part.note.as_deref(), Some(WHY));
    assert_eq!(speech.available().unwrap_err(), WHY);
    let turn = speech.follow();
    turn(true);
    speech.again();
    turn(false);
    assert_eq!(told.try_iter().count(), 0);

    tokio::task::block_in_place(|| speech.remove()).unwrap();
    let part = told.try_recv().expect("it is told");
    assert_eq!(part.standing, SpeechStanding::Unavailable);
    assert_eq!(part.here, 0);
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
}

#[test]
fn the_speech_model_is_reckoned_at_what_was_measured() {
    let published = speech_takes(671_607_391);
    assert!((1_400_000_000..=1_500_000_000).contains(&published));
}

#[tokio::test(flavor = "multi_thread")]
async fn where_there_is_no_engine_it_is_not_available_on_or_off() {
    let dirs = TestDirs::new();
    let (tell, told) = mpsc::channel();
    let speech = Speech::with(
        None,
        &dirs.data,
        Box::new(move |state| tell.send(state.clone()).unwrap()),
        Box::new(|| unreachable!("nothing is downloaded")),
        &[],
        Arc::new(Stage(Mutex::new(mpsc::channel().0))),
    );
    let turn = speech.follow();
    turn(true);
    speech.again();
    turn(false);
    assert_eq!(told.try_iter().count(), 0);
    assert_eq!(speech.state().standing, SpeechStanding::Unavailable);
    assert_eq!(
        speech.available().unwrap_err(),
        "Speech dictation is not available on this computer."
    );
    let refused = speech
        .start(ClientId(1), SoundEncoding::Pcm16, None)
        .map(|_| ());
    assert_eq!(
        refused.unwrap_err(),
        "Speech dictation is not available on this computer."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_cannot_load_has_the_damaged_file_downloaded_again_once() {
    let (world, _turn) = World::ready();
    let asked = world.asked.load(Ordering::SeqCst);
    // As long as the right one, so nothing shows until it is used.
    std::fs::write(world.file(), vec![b'x'; ENGINE.len()]).unwrap();
    let talks = world.speech.talks();
    let id = world
        .speech
        .start(ClientId(1), SoundEncoding::Pcm16, None)
        .unwrap()
        .await
        .unwrap();
    let engine = world.engine();
    let why = || FromEngine::Failed("The model could not be read.".into());
    engine.say.send(why()).await.unwrap();
    let failed = talks.finish(ClientId(1), id).await;
    assert_eq!(failed.unwrap_err(), "The model could not be read.");
    drop(engine);
    world.told(|part| part.standing == SpeechStanding::Downloading);
    assert!(
        world
            .speech
            .start(ClientId(1), SoundEncoding::Pcm16, None)
            .is_err()
    );
    world.answer.send(true).unwrap();
    world.told(|part| part.standing == SpeechStanding::Ready);
    assert_eq!(std::fs::read(world.file()).unwrap(), ENGINE);
    assert_eq!(world.asked.load(Ordering::SeqCst), asked + 1);

    // Another that cannot load finds nothing new to look for.
    let id = world
        .speech
        .start(ClientId(1), SoundEncoding::Pcm16, None)
        .unwrap()
        .await
        .unwrap();
    world.engine().say.send(why()).await.unwrap();
    talks.finish(ClientId(1), id).await.unwrap_err();
    talks.gone().await.unwrap();
    assert_eq!(world.speech.state().standing, SpeechStanding::Ready);
    assert_eq!(world.asked.load(Ordering::SeqCst), asked + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_waits_for_the_engine_to_exit_and_nobody_waits_for_the_deleting() {
    let (world, turn) = World::ready();
    let _begun = world
        .speech
        .start(ClientId(1), SoundEncoding::Pcm16, None)
        .unwrap()
        .await
        .unwrap();
    let engine = world.engine();
    turn(false);
    std::thread::scope(|threads| {
        let removing = threads.spawn(|| world.speech.remove());
        // The engine was told to end and has not: its file is still in use.
        let refused = world
            .speech
            .start(ClientId(2), SoundEncoding::Pcm16, None)
            .map(|_| ());
        assert_eq!(refused.unwrap_err(), "Speech dictation is off.");
        assert!(world.file().exists());
        assert!(!removing.is_finished());
        drop(engine);
        removing.join().unwrap().unwrap();
    });
    assert!(!world.file().exists());
    assert_eq!(world.speech.state().here, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_begins_to_talk_past_its_being_turned_off() {
    let (world, turn) = World::ready();
    for _ in 0..200 {
        let begun = std::thread::scope(|threads| {
            let begins =
                threads.spawn(|| world.speech.start(ClientId(1), SoundEncoding::Pcm16, None));
            turn(false);
            begins.join().unwrap()
        });
        // Begun before it was turned off, it is over with it, and says why.
        if let Ok(begun) = begun {
            let id = begun.await.unwrap();
            let talks = world.speech.talks();
            let over = talks.sound(ClientId(1), id, vec![1]).await;
            assert_eq!(over.unwrap_err(), TURNED_OFF);
        }
        turn(true);
        while world.engines.try_recv().is_ok() {}
    }
}
