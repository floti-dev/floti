use std::sync::Mutex as Shut;
use std::sync::atomic::{AtomicBool, Ordering};

use floti_protocol::channels::speech::{SpeechPart, SpeechStanding};
use tokio::sync::mpsc::{
    Receiver, Sender, UnboundedReceiver, UnboundedSender, channel, unbounded_channel,
};
use tokio::task::JoinHandle;

use super::*;
use crate::platform::links::{self, FolderLinks as _};
use crate::testkit::TestDirs;

const SAID: &str = "Open the the first page for me.";
const MEANT: &str = "Open the first page for me.";

/// An engine as a test plays it. It exits when the test drops it.
struct Played {
    heard: Receiver<ToEngine>,
    say: Sender<FromEngine>,
    ended: Arc<AtomicBool>,
}

impl Played {
    /// The id of the next prompt, past the beginnings it is to keep.
    async fn asked(&mut self) -> u32 {
        loop {
            match self.heard.recv().await.expect("it is still sent to") {
                ToEngine::Keep(_) => {}
                ToEngine::Write(request) => return request.id,
                stop @ ToEngine::Stop(_) => panic!("{stop:?}"),
            }
        }
    }

    async fn says(&self, frame: FromEngine) {
        self.say.send(frame).await.unwrap();
    }

    async fn answers(&mut self, text: &str) {
        let id = self.asked().await;
        let text = text.to_owned();
        self.says(FromEngine::Text { id, text }).await;
    }

    fn was_ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }
}

/// Hands each engine that is started to the test.
struct Stage(UnboundedSender<Played>);

impl Engines<Asking> for Stage {
    fn start(&self) -> Running<Asking> {
        let (to, heard) = channel(100);
        let (say, said) = channel(100);
        let ended = Arc::new(AtomicBool::new(false));
        let ending = Arc::clone(&ended);
        let _ = self.0.send(Played { heard, say, ended });
        Running::new(to, said, move || ending.store(true, Ordering::SeqCst))
    }
}

struct World {
    cleaning: Arc<Cleaning>,
    turn: Box<dyn Fn(bool)>,
    engines: UnboundedReceiver<Played>,
    has_room: Arc<AtomicBool>,
    told: Arc<Shut<Vec<SpeechPart>>>,
    dirs: TestDirs,
}

impl World {
    /// One that is on, and needs nothing downloaded.
    fn new() -> Self {
        Self::on_with(true)
    }

    /// The same, on a computer that has room for it or not.
    fn on_with(room_at_first: bool) -> Self {
        let dirs = TestDirs::new();
        let (started, engines) = unbounded_channel();
        let has_room = Arc::new(AtomicBool::new(room_at_first));
        let room = Arc::clone(&has_room);
        let told = Arc::new(Shut::new(Vec::new()));
        let tell = Arc::clone(&told);
        let folder = dirs.data.join(CLEANUP_FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        let read = folder.join(READ_FOLDER);
        let made = Made {
            pieces: Some(Vec::new()),
            files: Files::new(folder, "voice typing"),
            networks: Box::new(|| unreachable!("nothing is downloaded")),
            pauses: &[],
            unfit: None,
            tell: Box::new(move |part| tell.lock().unwrap().push(part.clone())),
        };
        let cleaning = Cleaning::make(made, |reports| {
            let has_room: HasRoom = Box::new(move || {
                let free = if room.load(Ordering::SeqCst) { 2 } else { 0 };
                fits(Some(free), 1)
            });
            Cleaner::new(
                Arc::new(Stage(started)),
                has_room,
                Box::new(Vec::new),
                read,
                reports,
            )
        });
        let turn = Box::new(cleaning.follow());
        turn(true);
        Self {
            cleaning: Arc::new(cleaning),
            turn,
            engines,
            has_room,
            told,
            dirs,
        }
    }

    fn cleaner(&self) -> Ready {
        self.cleaning.ready().expect("it is ready")
    }

    /// Where the engine keeps the prompts it has read.
    fn read(&self) -> PathBuf {
        self.dirs.data.join(CLEANUP_FOLDER).join(READ_FOLDER)
    }

    fn cleans(&self) -> JoinHandle<Result<Cleaned, &'static str>> {
        let cleaner = self.cleaner();
        tokio::spawn(async move { cleaner.clean(SAID, &[]).await })
    }

    /// The next engine, once it has loaded.
    async fn engine(&mut self) -> Played {
        let engine = self.engines.recv().await.expect("one is started");
        engine.says(FromEngine::Loaded).await;
        engine
    }
}

async fn text_of(cleaning: JoinHandle<Result<Cleaned, &'static str>>) -> Option<String> {
    cleaning.await.unwrap().ok().map(|cleaned| cleaned.text)
}

#[tokio::test(start_paused = true)]
async fn it_is_started_when_somebody_begins_to_talk_and_kept_for_the_next_text() {
    let mut world = World::new();
    world.cleaner().wake(Vec::new());
    let mut engine = world.engine().await;
    for _ in 0..2 {
        let kept = engine.heard.recv().await.unwrap();
        assert!(matches!(kept, ToEngine::Keep(_)), "{kept:?}");
    }
    for _ in 0..2 {
        let cleaning = world.cleans();
        engine.answers(MEANT).await;
        assert_eq!(text_of(cleaning).await.as_deref(), Some(MEANT));
    }
    assert!(world.engines.try_recv().is_err(), "one engine did it all");
    assert_eq!(world.cleaning.state().note, None);
}

#[tokio::test(start_paused = true)]
async fn it_goes_once_there_was_no_text_for_five_minutes_and_comes_again() {
    let mut world = World::new();
    world.cleaner().wake(Vec::new());
    let mut engine = world.engine().await;
    tokio::time::sleep(IDLE - Duration::from_secs(1)).await;
    let cleaning = world.cleans();
    engine.answers(MEANT).await;
    cleaning.await.unwrap().unwrap();
    tokio::time::sleep(IDLE - Duration::from_secs(1)).await;
    assert!(!engine.was_ended(), "a text begins the wait anew");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(engine.was_ended());
    drop(engine);

    let cleaning = world.cleans();
    world.engine().await.answers(MEANT).await;
    assert_eq!(text_of(cleaning).await.as_deref(), Some(MEANT));
}

#[tokio::test(start_paused = true)]
async fn a_computer_short_of_memory_starts_none_and_says_so_until_there_is_room() {
    let mut world = World::new();
    world.has_room.store(false, Ordering::SeqCst);
    assert_eq!(world.cleans().await.unwrap(), Err(NOT_STARTED));
    assert!(world.engines.try_recv().is_err());
    let part = world.cleaning.state();
    assert_eq!(part.note.as_deref(), Some(SHORT_OF_MEMORY));
    assert_eq!(part.standing, SpeechStanding::Ready);
    assert_eq!(world.told.lock().unwrap().last(), Some(&part));

    world.has_room.store(true, Ordering::SeqCst);
    let cleaning = world.cleans();
    world.engine().await.answers(MEANT).await;
    assert_eq!(text_of(cleaning).await.as_deref(), Some(MEANT));
    assert_eq!(world.cleaning.state().note, None);
}

#[tokio::test(start_paused = true)]
async fn turned_on_where_memory_is_short_it_says_so_before_anybody_talks() {
    let mut world = World::on_with(false);
    let part = world.cleaning.state();
    assert_eq!(part.standing, SpeechStanding::Ready);
    assert_eq!(part.note.as_deref(), Some(SHORT_OF_MEMORY));
    assert_eq!(*world.told.lock().unwrap(), [part]);
    assert!(world.engines.try_recv().is_err());

    // Turned on again with room, it says nothing.
    (world.turn)(false);
    world.has_room.store(true, Ordering::SeqCst);
    (world.turn)(true);
    assert_eq!(world.cleaning.state().note, None);
}

#[tokio::test(start_paused = true)]
async fn a_text_that_takes_too_long_is_given_up_and_the_next_is_not_kept_from() {
    let mut world = World::new();
    let begun = Instant::now();
    let cleaning = world.cleans();
    let mut engine = world.engine().await;
    let first = engine.asked().await;
    assert_eq!(cleaning.await.unwrap(), Err(TOO_LATE));
    assert_eq!(begun.elapsed().as_secs(), 4);
    assert_eq!(engine.heard.recv().await, Some(ToEngine::Stop(first)));

    let cleaning = world.cleans();
    let id = engine.asked().await;
    // What the engine still says of the first is not taken for the second.
    let late = "Something else.".to_owned();
    engine
        .says(FromEngine::Text {
            id: first,
            text: late,
        })
        .await;
    let text = MEANT.to_owned();
    engine.says(FromEngine::Text { id, text }).await;
    assert_eq!(text_of(cleaning).await.as_deref(), Some(MEANT));
    assert_eq!(limit(&"word ".repeat(50)), Duration::from_secs(6));
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_says_nothing_any_more_is_ended() {
    let mut world = World::new();
    let first = world.cleans();
    let engine = world.engine().await;
    first.await.unwrap().unwrap_err();
    let begun = Instant::now();
    while !engine.was_ended() {
        assert_eq!(text_of(world.cleans()).await, None);
        assert!(begun.elapsed() < HUNG_AFTER * 2, "it was never ended");
    }
    drop(engine);
    let cleaning = world.cleans();
    world.engine().await.answers(MEANT).await;
    assert_eq!(text_of(cleaning).await.as_deref(), Some(MEANT));
}

#[tokio::test(start_paused = true)]
async fn turned_off_nobody_waits_for_it_and_its_folder_is_let_go() {
    let mut world = World::new();
    let read = world.read();
    let begun = Instant::now();
    let cleaning = world.cleans();
    let mut engine = world.engine().await;
    engine.asked().await;
    std::fs::write(read.join("00f1e2d3c4b5a697-0.1.0.read"), "tokens").unwrap();
    (world.turn)(false);
    assert_eq!(text_of(cleaning).await, None);
    assert_eq!(begun.elapsed(), Duration::ZERO);
    assert!(world.cleaning.ready().is_none());

    // It waits for the engine, which holds its files.
    let part = Arc::clone(&world.cleaning);
    let removing = tokio::task::spawn_blocking(move || part.remove());
    while !engine.was_ended() {
        tokio::task::yield_now().await;
    }
    assert!(read.exists());
    drop(engine);
    removing.await.unwrap().unwrap();
    assert!(!read.exists());
}

#[tokio::test(start_paused = true)]
async fn whatever_waited_while_it_was_turned_off_starts_nothing() {
    let mut world = World::new();
    let waited = world.cleaner();
    (world.turn)(false);
    waited.wake(Vec::new());
    assert_eq!(waited.clean(SAID, &[]).await, Err(TURNED_OFF));
    tokio::time::sleep(IDLE).await;
    assert!(world.engines.try_recv().is_err());
    assert!(!world.read().exists());

    // Nor once it is on again, which is another time.
    (world.turn)(true);
    waited.wake(Vec::new());
    assert_eq!(waited.clean(SAID, &[]).await, Err(TURNED_OFF));
    tokio::time::sleep(IDLE).await;
    assert!(world.engines.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn the_folder_of_the_prompts_is_the_users_alone_and_never_a_link() {
    let mut world = World::new();
    let read = world.read();
    // One that others can open, from before.
    std::fs::create_dir(&read).unwrap();
    let old = read.join("00f1e2d3c4b5a697-0.1.0.read");
    std::fs::write(&old, "tokens").unwrap();
    world.cleaner().wake(Vec::new());
    drop(world.engine().await);
    assert!(private_files::Native.owner_only(&read).unwrap());
    assert!(!old.exists());

    let mut world = World::new();
    let elsewhere = world.dirs.folder("elsewhere");
    let theirs = elsewhere.join("00f1e2d3c4b5a697-0.1.0.read");
    std::fs::write(&theirs, "theirs").unwrap();
    links::Native
        .link_folder(&elsewhere, &world.read())
        .unwrap();
    assert_eq!(text_of(world.cleans()).await, None);
    assert!(world.engines.try_recv().is_err());
    assert_eq!(world.cleaning.state().note.as_deref(), Some(NO_FOLDER));
    forget(&world.read()).unwrap();
    assert!(theirs.exists());
}

#[test]
fn only_what_the_engine_wrote_is_deleted() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("read");
    let write = |name: &str| std::fs::write(folder.join(name), "").unwrap();
    write("00f1e2d3c4b5a697-0.1.0.read");
    write("being-written.part");
    write("somebody else's.read");
    forget(&folder).unwrap();
    let left = std::fs::read_dir(&folder).unwrap();
    let left: Vec<_> = left.map(|file| file.unwrap().file_name()).collect();
    assert_eq!(left, ["somebody else's.read"]);

    // One that cannot be deleted is said.
    std::fs::create_dir(folder.join("being-written.part")).unwrap();
    assert!(forget(&folder).is_err());
}

// It reads its prompts on a thread of its own, which a paused clock does not
// wait for.
#[tokio::test]
async fn it_has_read_its_prompts_before_it_says_that_it_is_ready() {
    let mut world = World::new();
    let cleaning = world.cleans();
    let engine = world.engines.recv().await.unwrap();
    let why = "The language model could not be loaded.".to_owned();
    engine.says(FromEngine::NotLoaded(why)).await;
    drop(engine);
    assert_eq!(text_of(cleaning).await.as_deref(), Some(SAID));
    // The files are looked at, as after a download.
    let mut engine = world.engine().await;
    let first = engine.asked().await;
    let part = world.cleaning.state();
    assert_eq!(part.standing, SpeechStanding::Downloading);
    assert_eq!(part.note.as_deref(), Some(PREPARING));
    let text = "none".to_owned();
    engine.says(FromEngine::Text { id: first, text }).await;
    engine.answers("Open the second page and wait.").await;
    while world.cleaning.state().standing != SpeechStanding::Ready {
        tokio::task::yield_now().await;
    }
    assert_eq!(world.cleaning.state().note, None);
}

#[tokio::test]
async fn turned_off_while_it_reads_its_prompts_it_goes_at_once() {
    let mut world = World::new();
    let cleaning = world.cleans();
    drop(world.engines.recv().await.unwrap());
    assert_eq!(text_of(cleaning).await.as_deref(), Some(SAID));
    let mut engine = world.engine().await;
    engine.asked().await;
    (world.turn)(false);
    while !engine.was_ended() {
        tokio::task::yield_now().await;
    }
    let part = world.cleaning.state();
    assert_eq!((part.standing, part.note), (SpeechStanding::Off, None));
}

#[tokio::test(start_paused = true)]
async fn words_that_change_are_read_at_once_by_the_engine_there_is() {
    let mut world = World::new();
    world.cleaner().wake(Vec::new());
    let mut engine = world.engine().await;
    for _ in 0..2 {
        engine.heard.recv().await.unwrap();
    }
    let own = OwnWord {
        word: "Runestone".into(),
        ..OwnWord::default()
    };
    world.cleaner().wake(vec![own]);
    let mut kept = Vec::new();
    for _ in 0..2 {
        match engine.heard.recv().await.unwrap() {
            ToEngine::Keep(begins) => kept.push(begins),
            other => panic!("{other:?}"),
        }
    }
    assert!(kept[1].contains("Runestone"));
}

#[tokio::test(start_paused = true)]
async fn one_that_dies_at_a_text_costs_that_text_alone() {
    let mut world = World::new();
    let cleaning = world.cleans();
    let mut engine = world.engine().await;
    engine.asked().await;
    drop(engine);
    assert_eq!(text_of(cleaning).await.as_deref(), Some(SAID));
    let cleaning = world.cleans();
    world.engine().await.answers(MEANT).await;
    assert_eq!(text_of(cleaning).await.as_deref(), Some(MEANT));
}

#[test]
fn the_model_fits_where_four_gigabytes_are_free() {
    let more = takes(2_841_481_184);
    assert!((3_900_000_000..4_100_000_000).contains(&more));
    assert!(fits(Some(more), more).is_ok());
    assert!(fits(Some(more - 1), more).is_err());
    assert!(fits(None, more).is_err(), "it cannot be told");
}

#[test]
fn a_refusal_is_told_with_what_is_needed_and_what_is_free() {
    let short = fits(Some(2_100_000_000), 5_470_000_000).unwrap_err();
    assert_eq!(
        short.to_string(),
        "5470 MB of memory are needed and 2100 MB are free"
    );
    assert_eq!(
        fits(None, 3_000_000).unwrap_err().to_string(),
        "3 MB of memory are needed and how much is free cannot be told"
    );
}

#[test]
fn a_computer_sold_with_8_gb_is_too_small_and_one_with_16_is_not() {
    let needed = SpeechFrom::Published.cleanup_memory_needed();
    assert_eq!(too_small(Some(8 << 30), needed), Some(TOO_SMALL));
    assert_eq!(too_small(Some(15_400_000_000), needed), None);
    assert_eq!(too_small(None, needed), None, "it cannot be told");
}
