use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::mpsc::{
    Receiver, Sender, UnboundedReceiver, UnboundedSender, channel, unbounded_channel,
};

use super::*;
use crate::speech::samples::{SAMPLES_FOLDER, Samples};
use crate::testkit::TestDirs;

const ME: ClientId = ClientId(1);
const YOU: ClientId = ClientId(2);

/// An engine as a test plays it.
struct Played {
    heard: Receiver<ToEngine>,
    say: Sender<FromEngine>,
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
        self.say
            .try_send(FromEngine::Text(text.to_owned()))
            .unwrap();
    }

    fn is_loaded(&self) {
        self.say
            .try_send(FromEngine::Loaded("0.2.0".into()))
            .unwrap();
    }

    fn was_ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst) > 0
    }

    /// One text of `client` said and written down, which leaves it with nothing
    /// to do.
    async fn writes_down(&mut self, talks: &Talks, client: ClientId) {
        let id = talks.start(client, SoundEncoding::Pcm16, None);
        let id = id.await.unwrap();
        talks.sound(client, id, vec![1]).await.unwrap();
        let text = talks.finish(client, id);
        self.hears_text(&[1]).await;
        self.says("hello");
        text.await.unwrap();
    }
}

/// The frames an engine that does not read has waiting.
const QUEUE: usize = 2;

/// Hands each engine that is started to the test.
struct Stage(Mutex<UnboundedSender<Played>>, Packers);

/// Hands each laying out of the models to the test: what it says how it went
/// on, and how often it was ended.
type Packers = Mutex<UnboundedSender<(oneshot::Sender<Result<(), String>>, Arc<AtomicUsize>)>>;

impl Engines for Stage {
    fn pack(&self) -> Packing {
        let (tell, done) = oneshot::channel();
        let ended = Arc::new(AtomicUsize::new(0));
        let ending = Arc::clone(&ended);
        let _ = self.1.lock().unwrap().send((tell, ended));
        Packing::new(done, move || {
            ending.fetch_add(1, Ordering::SeqCst);
        })
    }

    fn start(&self) -> Running {
        let (to, heard) = channel(QUEUE);
        let (say, said) = channel(QUEUE);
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
    let (talks, engines, _) = counting();
    (talks, engines)
}

/// Also how many engines ended before they had loaded.
fn counting() -> (Talks, UnboundedReceiver<Played>, Arc<AtomicUsize>) {
    let (started, engines) = unbounded_channel();
    let unloaded = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&unloaded);
    let talks = Talks::new(
        Arc::new(Stage(
            Mutex::new(started),
            Mutex::new(unbounded_channel().0),
        )),
        Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    );
    (talks, engines, unloaded)
}

/// Everything asked before this has been done.
async fn settled(talks: &Talks) {
    let _ = talks.sound(ClientId(99), 0, Vec::new()).await;
}

#[tokio::test(start_paused = true)]
async fn sound_goes_to_the_engine_as_it_comes_and_the_text_comes_back() {
    let (talks, mut engines) = world();
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    // Started as somebody begins to talk, before there is any sound.
    let mut engine = engines.recv().await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    talks.sound(ME, id, vec![1]).await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![1]));
    talks.sound(ME, id, vec![2]).await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![2]));
    let text = talks.finish(ME, id);
    assert_eq!(engine.hears().await, ToEngine::Finish);
    engine.is_loaded();
    engine.says("hello");
    assert_eq!(text.await.unwrap().text, "hello");
    assert_eq!(talks.finish(ME, id).await.unwrap_err(), UNKNOWN);

    // The next goes to the same engine.
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(ME, id, vec![3]).await.unwrap();
    let text = talks.finish(ME, id);
    engine.hears_text(&[3]).await;
    let no = FromEngine::Failed("No.".into());
    engine.say.try_send(no).unwrap();
    assert_eq!(text.await.unwrap_err(), "No.");
    assert!(engines.try_recv().is_err(), "one engine did it all");
}

#[tokio::test(start_paused = true)]
async fn two_that_talk_at_once_are_written_down_one_after_the_other() {
    let (talks, mut engines) = world();
    let mine = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let yours = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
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
    assert_eq!(my_text.await.unwrap().text, "mine");
    assert_eq!(your_text.await.unwrap().text, "yours");
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_ends_takes_only_the_text_it_was_at() {
    let (talks, mut engines) = world();
    let mine = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let yours = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(YOU, yours, vec![2]).await.unwrap();
    let your_text = talks.finish(YOU, yours);
    let first = engines.recv().await.unwrap();
    first.is_loaded();
    drop(first);
    // The other's goes to the next engine, whole.
    let mut second = engines.recv().await.unwrap();
    second.hears_text(&[2]).await;
    second.says("yours");
    assert_eq!(your_text.await.unwrap().text, "yours");
    // Mine says so at the next thing asked of it.
    assert_eq!(talks.sound(ME, mine, vec![1]).await.unwrap_err(), STOPPED);
    assert_eq!(talks.finish(ME, mine).await.unwrap_err(), STOPPED);

    let again = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let text = talks.finish(ME, again);
    drop(second);
    assert_eq!(text.await.unwrap_err(), STOPPED);
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_cannot_load_is_over_for_everybody_who_waits() {
    let (talks, mut engines, unloaded) = counting();
    let mine = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let my_text = talks.finish(ME, mine);
    let yours = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(YOU, yours, vec![2]).await.unwrap();
    let first = engines.recv().await.unwrap();
    let why = "The model could not be read.";
    first.say.try_send(FromEngine::Failed(why.into())).unwrap();
    // It has not exited yet, and nothing more goes to it.
    assert_eq!(my_text.await.unwrap_err(), why);
    assert_eq!(talks.sound(YOU, yours, vec![3]).await.unwrap_err(), why);
    assert_eq!(talks.finish(YOU, yours).await.unwrap_err(), why);
    assert!(first.was_ended());
    assert_eq!(unloaded.load(Ordering::SeqCst), 1);

    let again = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(YOU, again, vec![4]).await.unwrap();
    let text = talks.finish(YOU, again);
    let mut second = engines.recv().await.unwrap();
    second.hears_text(&[4]).await;
    second.is_loaded();
    second.says("yours");
    assert_eq!(text.await.unwrap().text, "yours");

    // One that ends without a word before it has loaded is such a one too.
    let last = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    talks.end(TURNED_OFF);
    assert_eq!(talks.finish(ME, last).await.unwrap_err(), TURNED_OFF);
    let last = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let text = talks.finish(ME, last);
    drop(engines.recv().await.unwrap());
    assert_eq!(text.await.unwrap_err(), STOPPED);
    assert_eq!(unloaded.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn an_end_of_everything_keeps_the_reason_for_whoever_still_talks() {
    let (talks, mut engines) = world();
    let mine = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let yours = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
    let your_text = talks.finish(YOU, yours);
    let first = engines.recv().await.unwrap();
    let why = "The model could not be read.";
    first.say.try_send(FromEngine::Failed(why.into())).unwrap();
    // Yours is answered once the failure was taken in, so the end comes after.
    assert_eq!(your_text.await.unwrap_err(), why);
    talks.end(TURNED_OFF);
    assert_eq!(talks.sound(ME, mine, vec![1]).await.unwrap_err(), why);
    assert_eq!(talks.finish(ME, mine).await.unwrap_err(), why);
    assert_eq!(talks.finish(ME, mine).await.unwrap_err(), UNKNOWN);

    // One nothing was wrong with is told why it was ended.
    let mine = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(ME, mine, vec![1]).await.unwrap();
    let second = engines.recv().await.unwrap();
    talks.end(TURNED_OFF);
    assert_eq!(
        talks.sound(ME, mine, vec![2]).await.unwrap_err(),
        TURNED_OFF
    );
    assert!(second.was_ended());
    drop((first, second));
    talks.gone().await.unwrap();
    assert!(engines.try_recv().is_err(), "a lost text starts no engine");

    // It goes as any other does: with its client's next one, or in time.
    let next = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    assert_eq!(talks.finish(ME, mine).await.unwrap_err(), UNKNOWN);
    talks.end(TURNED_OFF);
    tokio::time::sleep(UNFINISHED + Duration::from_secs(1)).await;
    assert_eq!(talks.finish(ME, next).await.unwrap_err(), UNKNOWN);
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_reads_nothing_is_given_no_more_and_then_ended() {
    let (talks, mut engines) = world();
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    engine.is_loaded();
    for sound in 1..=5 {
        talks.sound(ME, id, vec![sound]).await.unwrap();
    }
    assert_eq!(engine.heard.len(), QUEUE, "the rest waits in the text");
    // It reads on, and gets the rest in its order, which is one piece by now.
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![1]));
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![2, 3, 4, 5]));

    // Texts thrown away leave nothing behind for one that does not read.
    for _ in 0..10 {
        let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
        talks.sound(ME, id, vec![9]).await.unwrap();
        talks.cancel(ME, id);
    }
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(ME, id, vec![6]).await.unwrap();
    assert_eq!(engine.heard.len(), QUEUE);
    assert!(!engine.was_ended());
    tokio::time::sleep(HUNG_AFTER + Duration::from_secs(1)).await;
    settled(&talks).await;
    assert!(engine.was_ended());
    // It never came to this text, which goes whole to the next engine.
    let mut next = engines.recv().await.unwrap();
    next.is_loaded();
    let text = talks.finish(ME, id);
    next.hears_text(&[6]).await;
    next.says("six");
    assert_eq!(text.await.unwrap().text, "six");

    // The text that one was at fails.
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    for sound in 1..=5 {
        talks.sound(ME, id, vec![sound]).await.unwrap();
    }
    let text = talks.finish(ME, id);
    assert_eq!(text.await.unwrap_err(), HUNG);
    assert!(next.was_ended());
}

#[tokio::test(start_paused = true)]
async fn an_engine_ends_once_nobody_talked_for_a_while() {
    let (talks, mut engines) = world();
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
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

    talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    engines
        .recv()
        .await
        .expect("the next one to talk has another");
}

#[tokio::test(start_paused = true)]
async fn a_text_goes_with_its_client_and_with_the_next_one_begun() {
    let (talks, mut engines) = world();
    let first = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    let second = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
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
    let yours = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(YOU, yours, vec![3]).await.unwrap();
    let your_text = talks.finish(YOU, yours);
    settled(&talks).await;
    engine.says("nobody's");
    engine.hears_text(&[3]).await;
    engine.says("yours");
    assert_eq!(your_text.await.unwrap().text, "yours");
}

#[tokio::test(start_paused = true)]
async fn sound_that_comes_smaller_is_given_to_the_engine_as_samples() {
    let (talks, mut engines) = world();
    let id = talks
        .start(ME, SoundEncoding::ImaAdpcm, None)
        .await
        .unwrap();
    let mut engine = engines.recv().await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    // Two samples from 256, at the smallest step.
    talks.sound(ME, id, vec![0, 1, 0, 0, 0]).await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![0, 1, 0, 1]));
    let refused = talks.sound(ME, id, vec![0, 1]).await;
    assert_eq!(refused.unwrap_err(), NOT_READ);
    // One with no samples in it is nothing to the engine.
    talks.sound(ME, id, vec![0, 1, 0, 0]).await.unwrap();
    talks.sound(ME, id, vec![0, 2, 0, 0, 0]).await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![0, 2, 0, 2]));
    // What counts is how large it is for the engine.
    let too_big = vec![0; SPEECH_PIECE_MAX / 4 + 5];
    let refused = talks.sound(ME, id, too_big).await;
    assert_eq!(refused.unwrap_err(), PIECE_TOO_BIG);
}

#[tokio::test(start_paused = true)]
async fn a_text_holds_ten_minutes_and_one_that_is_never_finished_goes() {
    let (talks, mut engines) = world();
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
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
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let engine = engines.recv().await.unwrap();
    assert_eq!(talks.finish(ME, id).await.unwrap_err(), HUNG);
    assert!(engine.was_ended());
}

#[tokio::test(start_paused = true)]
async fn one_client_has_only_so_many_waiting() {
    let (talks, _engines) = world();
    let mut waiting = Vec::new();
    for _ in 0..WAITING_MAX {
        let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
        waiting.push(talks.finish(ME, id));
    }
    assert_eq!(
        talks
            .start(ME, SoundEncoding::Pcm16, None)
            .await
            .unwrap_err(),
        TOO_MANY
    );
    talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn turned_off_it_fails_every_text_and_waits_for_the_engine_to_exit() {
    let (talks, mut engines) = world();
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let text = talks.finish(ME, id);
    let engine = engines.recv().await.unwrap();
    talks.end(TURNED_OFF);
    assert_eq!(text.await.unwrap_err(), TURNED_OFF);
    settled(&talks).await;
    assert!(engine.was_ended());
    // Ended again, it is still the first one that is waited for.
    talks.end(TURNED_OFF);
    let mut gone = talks.gone();
    settled(&talks).await;
    assert!(gone.try_recv().is_err(), "it has not exited yet");
    drop(engine);
    gone.await.unwrap();
    // With none running there is nothing to wait for.
    talks.gone().await.unwrap();
}

/// Something that has all the sound of a text copied to it.
fn recording(encoding: SoundEncoding) -> Option<Recording> {
    let dirs = TestDirs::new();
    std::fs::create_dir(dirs.data.join(SAMPLES_FOLDER)).unwrap();
    Samples::new(&dirs.data, None).recording(encoding)
}

#[tokio::test(start_paused = true)]
async fn a_text_begun_with_a_recording_gives_it_back_with_its_sound_as_the_engine_got_it() {
    let (talks, mut engines) = world();
    let encoding = SoundEncoding::ImaAdpcm;
    let id = talks.start(ME, encoding, recording(encoding));
    let id = id.await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    // Two samples from 256, at the smallest step, and what is no sound.
    talks.sound(ME, id, vec![0, 1, 0, 0, 0]).await.unwrap();
    talks.sound(ME, id, vec![0, 1]).await.unwrap_err();
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![0, 1, 0, 1]));
    talks.sound(ME, id, vec![0, 2, 0, 0, 0]).await.unwrap();
    let text = talks.finish(ME, id);
    assert_eq!(engine.hears().await, ToEngine::Sound(vec![0, 2, 0, 2]));
    assert_eq!(engine.hears().await, ToEngine::Finish);
    engine.says("hello");
    let said = text.await.unwrap();
    assert_eq!(said.text, "hello");
    assert_eq!(
        format!("{said:?}"),
        "Said(5 bytes, Some(Recording(8 bytes)))"
    );

    // One begun without has none.
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(ME, id, vec![3]).await.unwrap();
    let text = talks.finish(ME, id);
    engine.hears_text(&[3]).await;
    engine.says("hello");
    assert!(text.await.unwrap().recording.is_none());
}

fn tags(count: usize) -> Option<Vec<Tag>> {
    Some(vec![Tag::default(); count])
}

#[tokio::test(start_paused = true)]
async fn the_words_of_a_text_are_marked_by_the_engine_that_wrote_it_down() {
    let (talks, mut engines) = world();
    assert!(talks.mark("nobody".into()).await.is_err(), "there is none");
    assert!(engines.try_recv().is_err(), "and none is started for it");

    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    engine.is_loaded();
    let text = talks.finish(ME, id);
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    assert_eq!(engine.hears().await, ToEngine::Finish);
    engine.says("hello");
    text.await.unwrap();

    // Another talks meanwhile, and two are marked in the order they came.
    let yours = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    let marking = async {
        let marked = tokio::join!(talks.mark("a b".into()), talks.mark("a b c".into()));
        (marked.0.unwrap().len(), marked.1.unwrap().len())
    };
    let answering = async {
        assert_eq!(engine.hears().await, ToEngine::Mark("a b".into()));
        assert_eq!(engine.hears().await, ToEngine::Mark("a b c".into()));
        engine.say.try_send(FromEngine::Tags(tags(2))).unwrap();
        engine.say.try_send(FromEngine::Tags(tags(3))).unwrap();
    };
    assert_eq!(tokio::join!(marking, answering).0, (2, 3));
    let your_text = talks.finish(YOU, yours);
    assert_eq!(engine.hears().await, ToEngine::Finish);
    engine.says("yours");
    assert_eq!(your_text.await.unwrap().text, "yours");

    let none = "the engine marked no words";
    let without = async {
        assert_eq!(engine.hears().await, ToEngine::Mark("a".into()));
        engine.say.try_send(FromEngine::Tags(None)).unwrap();
    };
    let (marked, ()) = tokio::join!(talks.mark("a".into()), without);
    assert_eq!(marked.unwrap_err(), none);
    let too_long = "a ".repeat(MOST_TEXT);
    assert_eq!(talks.mark(too_long).await.unwrap_err(), none);
    assert!(engine.heard.try_recv().is_err(), "it is not sent that");
}

#[tokio::test(start_paused = true)]
async fn nobody_waits_long_for_marks_and_late_ones_are_not_taken_for_the_next() {
    let (talks, mut engines) = world();
    talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    engine.is_loaded();
    // It is taken in before what is asked for next is.
    engine.say.reserve_many(QUEUE).await.unwrap();
    let asked = Instant::now();
    assert!(talks.mark("a".into()).await.is_err());
    assert_eq!(asked.elapsed(), MARKED_WITHIN);
    assert_eq!(engine.hears().await, ToEngine::Mark("a".into()));

    let answering = async {
        assert_eq!(engine.hears().await, ToEngine::Mark("a b".into()));
        engine.say.try_send(FromEngine::Tags(tags(1))).unwrap();
        engine.say.try_send(FromEngine::Tags(tags(2))).unwrap();
    };
    let (marked, ()) = tokio::join!(talks.mark("a b".into()), answering);
    assert_eq!(marked.unwrap().len(), 2);

    // One that ends leaves nobody waiting.
    let ending = async {
        assert_eq!(engine.hears().await, ToEngine::Mark("a".into()));
        drop(engine);
    };
    let asked = Instant::now();
    assert!(tokio::join!(talks.mark("a".into()), ending).0.is_err());
    assert!(asked.elapsed() < MARKED_WITHIN);
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_says_no_version_is_never_asked_for_marks() {
    let (talks, mut engines) = world();
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let mut engine = engines.recv().await.unwrap();
    engine
        .say
        .try_send(FromEngine::Loaded(String::new()))
        .unwrap();
    let text = talks.finish(ME, id);
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    assert_eq!(engine.hears().await, ToEngine::Finish);
    engine.says("hello");
    text.await.unwrap();
    assert!(talks.mark("a b".into()).await.is_err());
    assert!(engine.heard.try_recv().is_err(), "it is sent nothing");
}

#[tokio::test(start_paused = true)]
async fn the_engines_change_once_nobody_talks_and_whoever_begins_then_waits() {
    let (talks, mut engines) = world();
    let id = talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    let mut first = engines.recv().await.unwrap();
    let mut paused = talks.pause();
    settled(&talks).await;
    assert!(paused.try_recv().is_err(), "somebody talks");
    talks.sound(ME, id, vec![1]).await.unwrap();
    let text = talks.finish(ME, id);
    first.hears_text(&[1]).await;
    first.says("mine");
    assert_eq!(text.await.unwrap().text, "mine");
    settled(&talks).await;
    assert!(first.was_ended());
    assert!(paused.try_recv().is_err(), "it has not exited yet");
    drop(first);
    paused.await.unwrap();

    // Who talks now notices nothing but that it takes longer.
    let id = talks.start(YOU, SoundEncoding::Pcm16, None).await.unwrap();
    talks.sound(YOU, id, vec![2]).await.unwrap();
    let text = talks.finish(YOU, id);
    settled(&talks).await;
    assert!(engines.try_recv().is_err(), "none runs while it changes");
    let (started, mut others) = unbounded_channel();
    let (packer, _) = unbounded_channel();
    let stage = Stage(Mutex::new(started), Mutex::new(packer));
    talks.resume(Some(Arc::new(stage)));
    let mut second = others.recv().await.unwrap();
    second.hears_text(&[2]).await;
    second.says("yours");
    assert_eq!(text.await.unwrap().text, "yours");
}

#[tokio::test(start_paused = true)]
async fn the_models_are_laid_out_while_nobody_talks_and_it_is_begun_again_after() {
    let (started, mut engines) = unbounded_channel();
    let (packer, mut packers) = unbounded_channel();
    let stage = Stage(Mutex::new(started), Mutex::new(packer));
    let talks = Talks::new(Arc::new(stage), Box::new(|| {}));
    // With nobody having talked there is nothing to wait for.
    let packed = talks.pack();
    let (tell, ended) = packers.recv().await.unwrap();

    talks.start(ME, SoundEncoding::Pcm16, None).await.unwrap();
    settled(&talks).await;
    assert_eq!(ended.load(Ordering::SeqCst), 1, "somebody talks");
    let mut gone = talks.gone();
    settled(&talks).await;
    assert!(gone.try_recv().is_err(), "it has not exited yet");
    drop(tell);
    gone.await.unwrap();

    let mut engine = engines.recv().await.unwrap();
    assert_eq!(engine.hears().await, ToEngine::Begin(Form::SPEECH));
    talks.left(ME);
    assert_eq!(engine.hears().await, ToEngine::Cancel);
    engine.writes_down(&talks, ME).await;
    let quiet = Instant::now();
    let (tell, ended) = packers.recv().await.unwrap();
    assert!(quiet.elapsed() >= QUIET, "{:?}", quiet.elapsed());
    tell.send(Ok(())).unwrap();
    assert_eq!(packed.await.unwrap(), Ok(()));
    assert_eq!(ended.load(Ordering::SeqCst), 0);
    settled(&talks).await;
    assert!(packers.try_recv().is_err(), "it is done once");

    // Turned off it ends without an answer.
    let packed = talks.pack();
    let (_tell, ended) = packers.recv().await.unwrap();
    talks.end(TURNED_OFF);
    assert!(packed.await.is_err());
    settled(&talks).await;
    assert_eq!(ended.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_pause_ends_the_laying_out_and_two_are_never_at_work_at_once() {
    let (started, _engines) = unbounded_channel();
    let (packer, mut packers) = unbounded_channel();
    let stage = Stage(Mutex::new(started), Mutex::new(packer));
    let talks = Talks::new(Arc::new(stage), Box::new(|| {}));
    let packed = talks.pack();
    let (tell, ended) = packers.recv().await.unwrap();

    let mut paused = talks.pause();
    settled(&talks).await;
    assert_eq!(ended.load(Ordering::SeqCst), 1);
    assert!(paused.try_recv().is_err(), "it has not exited yet");
    talks.resume(None);
    settled(&talks).await;
    assert!(packers.try_recv().is_err(), "the last one still writes");

    drop(tell);
    let (tell, _) = packers.recv().await.unwrap();
    tell.send(Ok(())).unwrap();
    assert_eq!(packed.await.unwrap(), Ok(()));
}
