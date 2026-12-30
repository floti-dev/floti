use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::*;

const ME: ClientId = ClientId(1);
const YOU: ClientId = ClientId(2);

/// An engine as a test plays it.
struct Played {
    heard: UnboundedReceiver<ToEngine>,
    say: UnboundedSender<FromEngine>,
    ended: Arc<AtomicUsize>,
}

impl Played {
    async fn hears(&mut self) -> ToEngine {
        self.heard.recv().await.expect("it is still sent to")
    }

    /// It hears one text whole, whose sound is `sound`.
    async fn hears_text(&mut self, sound: &[u8]) {
        assert_eq!(self.hears().await, ToEngine::Begin(Form::SPEECH));
        assert_eq!(self.hears().await, ToEngine::Sound(sound.to_vec()));
        assert_eq!(self.hears().await, ToEngine::Finish);
    }

    fn says(&self, text: &str) {
        self.say.send(FromEngine::Text(text.to_owned())).unwrap();
    }

    fn was_ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst) > 0
    }
}

/// Hands each engine that is started to the test.
struct Stage(Mutex<UnboundedSender<Played>>);

impl Engines for Stage {
    fn start(&self) -> Running {
        let (to, heard) = unbounded_channel();
        let (say, said) = unbounded_channel();
        let ended = Arc::new(AtomicUsize::new(0));
        let ending = Arc::clone(&ended);
        let played = Played { heard, say, ended };
        self.0.lock().unwrap().send(played).unwrap();
        Running::new(to, said, move || {
            ending.fetch_add(1, Ordering::SeqCst);
        })
    }
}

fn world() -> (Talks, UnboundedReceiver<Played>) {
    let (started, engines) = unbounded_channel();
    (Talks::new(Arc::new(Stage(Mutex::new(started)))), engines)
}

/// Everything asked before this has been done.
async fn settled(talks: &Talks) {
    let _ = talks.sound(ClientId(99), 0, Vec::new()).await;
}

#[tokio::test(start_paused = true)]
async fn sound_goes_to_the_engine_as_it_comes_and_the_text_comes_back() {
    let (talks, mut engines) = world();
    let id = talks.start(ME).await.unwrap();
    // Started as somebody begins to talk, before there is any sound.
    let mut engine = engines.recv().await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    talks.sound(ME, id, vec![1]).await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![1]));
    talks.sound(ME, id, vec![2]).await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![2]));
    let text = talks.finish(ME, id);
    assert_eq!(engine.hears().await, ToEngine::Finish);
    engine.say.send(FromEngine::Loaded).unwrap();
    engine.says("hello");
    assert_eq!(text.await.unwrap(), "hello");
    assert_eq!(talks.finish(ME, id).await.unwrap_err(), UNKNOWN);

    // The next goes to the same engine.
    let id = talks.start(ME).await.unwrap();
    talks.sound(ME, id, vec![3]).await.unwrap();
    let text = talks.finish(ME, id);
    engine.hears_text(&[3]).await;
    engine.say.send(FromEngine::Failed("No.".into())).unwrap();
    assert_eq!(text.await.unwrap_err(), "No.");
    assert!(engines.try_recv().is_err(), "one engine did it all");
}

#[tokio::test(start_paused = true)]
async fn two_that_talk_at_once_are_written_down_one_after_the_other() {
    let (talks, mut engines) = world();
    let mine = talks.start(ME).await.unwrap();
    let yours = talks.start(YOU).await.unwrap();
    assert_ne!(mine, yours);
    talks.sound(YOU, yours, vec![2]).await.unwrap();
    talks.sound(ME, mine, vec![1]).await.unwrap();
    assert_eq!(
        talks.sound(YOU, mine, vec![9]).await.unwrap_err(),
        UNKNOWN,
        "a text is its own client's"
    );
    let your_text = talks.finish(YOU, yours);
    let my_text = talks.finish(ME, mine);
    let mut engine = engines.recv().await.unwrap();
    engine.hears_text(&[1]).await;
    engine.says("mine");
    engine.hears_text(&[2]).await;
    engine.says("yours");
    assert_eq!(my_text.await.unwrap(), "mine");
    assert_eq!(your_text.await.unwrap(), "yours");
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_ends_takes_only_the_text_it_was_at() {
    let (talks, mut engines) = world();
    let mine = talks.start(ME).await.unwrap();
    let yours = talks.start(YOU).await.unwrap();
    talks.sound(YOU, yours, vec![2]).await.unwrap();
    let your_text = talks.finish(YOU, yours);
    let first = engines.recv().await.unwrap();
    drop(first);
    // The other's goes to the next engine, whole.
    let mut second = engines.recv().await.unwrap();
    second.hears_text(&[2]).await;
    second.says("yours");
    assert_eq!(your_text.await.unwrap(), "yours");
    // Mine says so at the next thing asked of it.
    assert_eq!(talks.sound(ME, mine, vec![1]).await.unwrap_err(), STOPPED);
    assert_eq!(talks.finish(ME, mine).await.unwrap_err(), STOPPED);

    // Why it ended is said, when it said why.
    let again = talks.start(ME).await.unwrap();
    let text = talks.finish(ME, again);
    drop(second);
    assert_eq!(text.await.unwrap_err(), STOPPED);
    let again = talks.start(ME).await.unwrap();
    let third = engines.recv().await.unwrap();
    let why = "The model could not be read.";
    third.say.send(FromEngine::Failed(why.into())).unwrap();
    settled(&talks).await;
    drop(third);
    assert_eq!(talks.finish(ME, again).await.unwrap_err(), why);
}

#[tokio::test(start_paused = true)]
async fn an_engine_ends_once_nobody_talked_for_a_while() {
    let (talks, mut engines) = world();
    let id = talks.start(ME).await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    // Somebody who talks keeps it, however long.
    tokio::time::sleep(IDLE + Duration::from_secs(1)).await;
    settled(&talks).await;
    assert!(!engine.was_ended());
    talks.cancel(ME, id);
    settled(&talks).await;
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    assert_eq!(engine.hears().await, ToEngine::Cancel);

    tokio::time::sleep(IDLE - Duration::from_secs(1)).await;
    settled(&talks).await;
    assert!(!engine.was_ended());
    tokio::time::sleep(Duration::from_secs(2)).await;
    settled(&talks).await;
    assert!(engine.was_ended());

    talks.start(ME).await.unwrap();
    engines
        .recv()
        .await
        .expect("the next one to talk has another");
}

#[tokio::test(start_paused = true)]
async fn a_text_goes_with_its_client_and_with_the_next_one_begun() {
    let (talks, mut engines) = world();
    let first = talks.start(ME).await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    let second = talks.start(ME).await.unwrap();
    assert_eq!(talks.finish(ME, first).await.unwrap_err(), UNKNOWN);
    talks.sound(ME, second, vec![2]).await.unwrap();
    let text = talks.finish(ME, second);
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    assert_eq!(engine.hears().await, ToEngine::Cancel);
    engine.hears_text(&[2]).await;

    // Its client goes while the engine is at the end of it: what the engine
    // answers is nobody's, and is not taken for the next one's.
    talks.left(ME);
    assert_eq!(text.await.unwrap_err(), THROWN_AWAY);
    let yours = talks.start(YOU).await.unwrap();
    talks.sound(YOU, yours, vec![3]).await.unwrap();
    let your_text = talks.finish(YOU, yours);
    settled(&talks).await;
    engine.says("nobody's");
    engine.hears_text(&[3]).await;
    engine.says("yours");
    assert_eq!(your_text.await.unwrap(), "yours");
}

#[tokio::test(start_paused = true)]
async fn a_text_holds_ten_minutes_and_one_that_is_never_finished_goes() {
    let (talks, mut engines) = world();
    let id = talks.start(ME).await.unwrap();
    let _engine = engines.recv().await.unwrap();
    let too_big = vec![0; SPEECH_PIECE_MAX + 1];
    let refused = talks.sound(ME, id, too_big).await;
    assert_eq!(refused.unwrap_err(), PIECE_TOO_BIG);
    let mut left = SOUND_MAX;
    while left > 0 {
        let piece = left.min(SPEECH_PIECE_MAX);
        talks.sound(ME, id, vec![0; piece]).await.unwrap();
        left -= piece;
    }
    assert_eq!(talks.sound(ME, id, vec![0]).await.unwrap_err(), TOO_LONG);

    tokio::time::sleep(UNFINISHED + Duration::from_secs(1)).await;
    assert_eq!(talks.finish(ME, id).await.unwrap_err(), UNKNOWN);
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_never_answers_is_ended_and_the_text_fails() {
    let (talks, mut engines) = world();
    let id = talks.start(ME).await.unwrap();
    let engine = engines.recv().await.unwrap();
    assert_eq!(talks.finish(ME, id).await.unwrap_err(), HUNG);
    assert!(engine.was_ended());
}

#[tokio::test(start_paused = true)]
async fn one_client_has_only_so_many_waiting() {
    let (talks, _engines) = world();
    let mut waiting = Vec::new();
    for _ in 0..WAITING_MAX {
        let id = talks.start(ME).await.unwrap();
        waiting.push(talks.finish(ME, id));
    }
    assert_eq!(talks.start(ME).await.unwrap_err(), TOO_MANY);
    talks.start(YOU).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn turned_off_it_fails_every_text_and_waits_for_the_engine_to_exit() {
    let (talks, mut engines) = world();
    let id = talks.start(ME).await.unwrap();
    let text = talks.finish(ME, id);
    let engine = engines.recv().await.unwrap();
    let mut ended = talks.end();
    assert_eq!(text.await.unwrap_err(), TURNED_OFF);
    settled(&talks).await;
    assert!(engine.was_ended());
    assert!(ended.try_recv().is_err(), "it has not exited yet");
    drop(engine);
    ended.await.unwrap();
    // With none running there is nothing to wait for.
    talks.end().await.unwrap();
}
