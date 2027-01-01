use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;

use floti_speech_engine::{FromEngine, ToEngine};
use tokio::sync::mpsc::{Receiver, Sender, channel};
use tokio::sync::oneshot;
use url::Url;

use super::*;
use crate::downloads::RECORD;
use crate::sha256::hex_digest;
use crate::speech::engine::{Packing, Running};
use crate::testkit::{PATIENCE, TestDirs};
use crate::update::network::{FetchError, Resume};

const ENGINE: &[u8] = b"an engine";
const EARLIER: &[u8] = b"an older engine";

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
    /// The pieces it is made of.
    of: Vec<String>,
    heard: Receiver<ToEngine>,
}

/// Lays the models out as a test plays it.
type Packer = oneshot::Sender<Result<(), String>>;

/// Hands each engine that is started to the test, with the names of its pieces,
/// and each laying out of them.
struct Stage {
    of: Vec<String>,
    started: Mutex<mpsc::Sender<Played>>,
    packing: Mutex<mpsc::Sender<Packer>>,
}

impl Engines for Stage {
    fn pack(&self) -> Packing {
        let (tell, done) = oneshot::channel();
        let (end, ended) = oneshot::channel::<()>();
        let (handed, told) = oneshot::channel();
        // Ended, it exits without a word.
        tokio::spawn(async move {
            tokio::select! {
                how = told => if let Ok(how) = how {
                    let _ = tell.send(how);
                },
                _ = ended => {}
            }
        });
        let _ = lock(&self.packing).send(handed);
        Packing::new(done, move || drop(end))
    }

    fn start(&self) -> Running {
        let (to, heard) = channel(100);
        let (say, said) = channel(100);
        let played = Played {
            say,
            of: self.of.clone(),
            heard,
        };
        let _ = lock(&self.started).send(played);
        Running::new(to, said, || {})
    }
}

/// Where the Floti before had its cleanup's files.
const CLEANUP: &str = "speech-cleanup";

/// One of them.
const CLEANUP_MODEL: &str = "gemma-4-E2B-it-Q4_0.gguf";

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

/// That file as the Floti before had it.
fn earlier_piece() -> Piece {
    Piece {
        name: "earlier engine".into(),
        sha256: hex_digest(EARLIER),
        bytes: EARLIER.len() as u64,
        ..engine_piece()
    }
}

/// Where the newest pieces are.
fn newest(dirs: &TestDirs) -> PathBuf {
    sets::folder(&dirs.data.join(SPEECH_FOLDER), &[engine_piece()])
}

/// Puts `file` in `folder`, with a record that names it alone.
fn put(folder: &Path, file: &str, body: &[u8], hash: &str) {
    std::fs::write(folder.join(file), body).unwrap();
    let record = serde_json::json!({ file: hash }).to_string();
    std::fs::write(folder.join(RECORD), record).unwrap();
}

/// Dropped, waits until nobody works on the files, which would else be written
/// again after the test's folder is gone.
struct Rest(Arc<Inner>);

impl Drop for Rest {
    fn drop(&mut self) {
        let now = lock(&self.0.now);
        let waited = self
            .0
            .changed
            .wait_timeout_while(now, PATIENCE, |now| now.working);
        let is_late = waited.unwrap_or_else(PoisonError::into_inner).1.timed_out();
        assert!(
            !is_late || std::thread::panicking(),
            "somebody still works on the files"
        );
    }
}

/// Its fields go in this order: what the work waits for, then the work, and the
/// folder last.
struct World {
    engines: mpsc::Receiver<Played>,
    packers: mpsc::Receiver<Packer>,
    speech: Speech,
    told: mpsc::Receiver<SpeechPart>,
    answer: mpsc::Sender<bool>,
    asked: Arc<AtomicU32>,
    _rest: Rest,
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
        let (packing, packers) = mpsc::channel();
        let (started, packing) = (Mutex::new(started), Mutex::new(packing));
        let speech = Speech::make(Made {
            pieces: Some(vec![engine_piece()]),
            earlier: vec![earlier_piece()],
            data: dirs.data.clone(),
            engines: Box::new(move |_, pieces| {
                Arc::new(Stage {
                    of: pieces.iter().map(|piece| piece.name.clone()).collect(),
                    started: Mutex::new(lock(&started).clone()),
                    packing: Mutex::new(lock(&packing).clone()),
                })
            }),
            networks: Box::new(move || {
                Ok(Box::new(Server {
                    answers: Arc::clone(&answers),
                    asked: Arc::clone(&asking),
                }))
            }),
            pauses: &[],
            tell: Box::new(move |state| {
                let _ = tell.send(state.clone());
            }),
        });
        Self {
            _rest: Rest(Arc::clone(&speech.0)),
            engines,
            packers,
            speech,
            told,
            answer,
            asked,
            dirs,
        }
    }

    /// What the Floti before left: its speech files and its cleanup's.
    fn left_by_the_one_before() -> TestDirs {
        let dirs = TestDirs::new();
        for (folder, file, hash) in [
            (SPEECH_FOLDER, "earlier engine", hex_digest(EARLIER)),
            (CLEANUP, CLEANUP_MODEL, String::new()),
        ] {
            let folder = dirs.data.join(folder);
            std::fs::create_dir(&folder).unwrap();
            put(&folder, file, EARLIER, &hash);
        }
        dirs
    }

    fn updated() -> Self {
        Self::over(Self::left_by_the_one_before())
    }

    /// The names in the folder of the newest pieces.
    fn names(&self) -> Vec<String> {
        let mut names = sets::names(&newest(&self.dirs)).unwrap();
        names.sort();
        names
    }

    /// The speech files of the Floti before are all there.
    fn has_earlier(&self) -> bool {
        Files::new(self.dirs.data.join(SPEECH_FOLDER), "").are_whole(&[earlier_piece()])
    }

    /// Whoever works on the files is done.
    async fn at_rest(&self) {
        let at_rest = || (!lock(&self.speech.0.now).working).then_some(());
        crate::testkit::eventually("nobody works on the files", at_rest).await;
    }

    async fn begin(&self, client: ClientId) -> u64 {
        let begun = self.speech.start(client, SoundEncoding::Pcm16, None);
        begun.expect("it is ready").await.unwrap()
    }

    /// The next time the models are laid out.
    fn packer(&self) -> Packer {
        self.packers
            .recv_timeout(PATIENCE)
            .expect("they are laid out")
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
        newest(&self.dirs).join("engine")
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
    let left = sets::names(&world.dirs.data.join(SPEECH_FOLDER)).unwrap();
    assert_eq!(left, Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn where_there_is_no_engine_it_is_not_available_on_or_off() {
    let dirs = TestDirs::new();
    let (tell, told) = mpsc::channel();
    let speech = Speech::make(Made {
        pieces: None,
        earlier: Vec::new(),
        data: dirs.data.clone(),
        engines: Box::new(|_, _| {
            Arc::new(Stage {
                of: Vec::new(),
                started: Mutex::new(mpsc::channel().0),
                packing: Mutex::new(mpsc::channel().0),
            })
        }),
        networks: Box::new(|| unreachable!("nothing is downloaded")),
        pauses: &[],
        tell: Box::new(move |state| tell.send(state.clone()).unwrap()),
    });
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

#[tokio::test(flavor = "multi_thread")]
async fn who_had_it_on_dictates_with_the_old_files_until_the_new_are_whole() {
    let world = World::updated();
    world.speech.follow()(true);
    let part = world.told(|_| true);
    assert_eq!(part.standing, SpeechStanding::Ready);
    assert!(part.here < part.bytes, "the new ones are to come");
    let id = world.begin(ClientId(1)).await;
    let mut old = world.engine();
    assert_eq!(old.of, ["earlier engine"]);
    world.answer.send(true).unwrap();
    // All of it came, and the old stay while somebody talks.
    let whole = ENGINE.len() as u64;
    world.told(|part| part.here == whole && part.standing == SpeechStanding::Ready);
    assert!(world.has_earlier());
    let talks = world.speech.talks();
    let text = talks.finish(ClientId(1), id);
    // What it says before it is asked would be nobody's.
    while old.heard.recv().await.expect("it is still sent to") != ToEngine::Finish {}
    old.say.send(FromEngine::Text("old".into())).await.unwrap();
    assert_eq!(text.await.unwrap().text, "old");
    drop(old);

    // Once the new are in place the old go, the cleanup's last.
    let gone = || (!world.dirs.data.join(CLEANUP).exists()).then_some(());
    crate::testkit::eventually("the old are gone", gone).await;
    assert_eq!(world.names(), ["engine", RECORD]);
    let set = newest(&world.dirs);
    let left = sets::names(&world.dirs.data.join(SPEECH_FOLDER)).unwrap();
    assert_eq!(left, [set.file_name().unwrap().to_str().unwrap()]);
    world.begin(ClientId(1)).await;
    assert_eq!(world.engine().of, ["engine"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn new_files_that_do_not_come_are_told_and_it_goes_on_with_the_old() {
    let world = World::updated();
    world.speech.follow()(true);
    world.answer.send(false).unwrap();
    world.answer.send(false).unwrap();
    let part = world.told(|part| part.note.is_some());
    assert_eq!(part.standing, SpeechStanding::Ready);
    assert!(world.dirs.data.join(CLEANUP).exists());
    world.begin(ClientId(1)).await;
    drop(world.engine());

    world.speech.again();
    let part = world.told(|_| true);
    assert_eq!((part.standing, part.note), (SpeechStanding::Ready, None));
}

#[tokio::test(flavor = "multi_thread")]
async fn while_it_is_off_the_old_speech_files_stay_until_the_new_are_whole() {
    let world = World::updated();
    world.speech.clear_earlier();
    let gone = || (!world.dirs.data.join(CLEANUP).exists()).then_some(());
    crate::testkit::eventually("the cleanup's are gone", gone).await;
    world.at_rest().await;
    assert!(world.has_earlier(), "they were kept");
    world.speech.follow()(true);
    world.begin(ClientId(1)).await;
    assert_eq!(world.engine().of, ["earlier engine"]);

    let dirs = World::left_by_the_one_before();
    std::fs::create_dir(newest(&dirs)).unwrap();
    put(&newest(&dirs), "engine", ENGINE, &hex_digest(ENGINE));
    let world = World::over(dirs);
    world.speech.clear_earlier();
    let gone = || (!world.dirs.data.join(CLEANUP).exists()).then_some(());
    crate::testkit::eventually("all of the old are gone", gone).await;
    assert!(!world.has_earlier());
    world.speech.follow()(true);
    world.begin(ClientId(1)).await;
    assert_eq!(world.engine().of, ["engine"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_takes_the_old_files_too() {
    let world = World::updated();
    tokio::task::block_in_place(|| world.speech.remove()).unwrap();
    assert!(!world.has_earlier() && !world.dirs.data.join(CLEANUP).exists());
    world.speech.follow()(true);
    world.told(|part| part.standing == SpeechStanding::Downloading);
}

/// Wherever the change to new files was broken off, by the end of the host, a
/// full disk or a refused rename, the next start dictates with no network.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_files_that_was_broken_off_leaves_one_set_to_dictate_with() {
    let part = format!("engine.{}.part", &hex_digest(ENGINE)[..12]);
    let whole = hex_digest(ENGINE);
    let (old, new) = ("earlier engine", "engine");
    type Left<'a> = (&'a str, &'a dyn Fn(&Path), &'a [&'a str]);
    let steps: [Left; 7] = [
        ("there is no folder for them yet", &|_| {}, &[old]),
        (
            "some came",
            &|set| put(set, &part, &ENGINE[..4], &whole),
            &[old],
        ),
        (
            "all came, and are not in place",
            &|set| put(set, &part, ENGINE, &whole),
            // Put in place from the disk, they may be used at once.
            &[old, new],
        ),
        (
            "they are in place, and not written down",
            &|set| {
                put(set, &part, ENGINE, &whole);
                std::fs::rename(set.join(&part), set.join("engine")).unwrap();
            },
            &[old],
        ),
        (
            "they are whole, and the old still there",
            &|set| put(set, "engine", ENGINE, &whole),
            &[new],
        ),
        (
            "some of the old are gone",
            &|set| {
                put(set, "engine", ENGINE, &whole);
                std::fs::remove_file(set.parent().unwrap().join("earlier engine")).unwrap();
            },
            &[new],
        ),
        (
            "nothing can be written where they are to be",
            &|set| {
                std::fs::remove_dir(set).unwrap();
                std::fs::write(set, "").unwrap();
            },
            &[old],
        ),
    ];
    for (step, leave, usable) in steps {
        let dirs = World::left_by_the_one_before();
        std::fs::create_dir(newest(&dirs)).unwrap();
        leave(&newest(&dirs));
        let world = World::over(dirs);
        world.speech.follow()(true);
        world.begin(ClientId(1)).await;
        let of = world.engine().of;
        assert!(usable.contains(&of[0].as_str()), "{step}: {of:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_models_are_laid_out_once_for_each_set_of_pieces() {
    let (world, turn) = World::ready();
    let folder = newest(&world.dirs);
    let ours = Packed::new(&folder, &[engine_piece()]).another().unwrap();
    let packer = world.packer();
    // As the engine does, before it says so. Beside it is what fits nothing.
    let old = folder.join("packed-0123456789ab-1");
    std::fs::create_dir(&old).unwrap();
    std::fs::create_dir(&ours).unwrap();
    let ours = ours.file_name().unwrap().to_str().unwrap().to_owned();
    packer.send(Ok(())).unwrap();
    turn(false);
    turn(true);
    crate::testkit::eventually("the old one is gone", || (!old.exists()).then_some(())).await;
    world.at_rest().await;
    assert_eq!(
        world.names(),
        ["engine".to_owned(), ours, RECORD.to_owned()]
    );
    assert!(world.packers.try_recv().is_err());

    // Turned off for good, it goes with the rest.
    turn(false);
    tokio::task::block_in_place(|| world.speech.remove()).unwrap();
    assert_eq!(world.names(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn models_that_cannot_be_laid_out_are_left_as_they_are_until_the_next_start() {
    let (world, turn) = World::ready();
    world.packer().send(Err("no room".into())).unwrap();
    let failed = || lock(&world.speech.0.now).unpacked.then_some(());
    crate::testkit::eventually("the failure is taken in", failed).await;
    turn(false);
    tokio::task::block_in_place(|| world.speech.remove()).unwrap();
    world.answer.send(true).unwrap();
    turn(true);
    world.told(|part| part.standing == SpeechStanding::Ready);
    // While it is laid out somebody works on the files, so this would not end.
    world.at_rest().await;
    assert!(world.packers.try_recv().is_err(), "it is not tried again");
}
