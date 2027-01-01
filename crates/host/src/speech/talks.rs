//! What is being said to this computer now, and the engine that writes it
//! down.
//!
//! One task holds it all. There is one engine at most, started when somebody
//! begins to talk and ended once nobody has for [`IDLE`]. It writes one text
//! down at a time, and gets that one's sound as it comes, so that it can work
//! while the person talks. A second person's waits here, in memory, until the
//! first is done.
//!
//! An engine that ends while it is at a text takes that text with it and
//! nothing else: the others go to the next one. One that ends before it has
//! loaded its model fails everybody who waits, as the next would do no better,
//! and that is told, for the files to be looked at.
//!
//! The engine is given no more than it reads: the rest of a text's sound waits
//! in the text, which holds ten minutes at most. A text that was begun with a
//! [`Recording`] has a copy of all its sound in that, and gives it back with
//! what was said.

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use floti_protocol::channel::Later;
use floti_protocol::channels::speech::{SPEECH_PIECE_MAX, SPEECH_SECONDS_MAX, SoundEncoding};
use floti_speech_engine::{Form, FromEngine, MOST_BYTES, ToEngine};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};

use super::adpcm;
use super::engine::{Engines, Next, Running};
use super::samples::Recording;
use crate::session::ClientId;

/// How long an engine nobody talks to is kept.
pub const IDLE: Duration = Duration::from_secs(5 * 60);

/// The bytes a second of [`Form::SPEECH`] takes.
const BYTES_A_SECOND: usize = 2 * 16_000;

/// Sound that waits for the engine is kept in pieces of this size where it
/// came in smaller ones, each of which would cost more to keep than it holds.
const HELD_PIECE: usize = BYTES_A_SECOND / 2;

/// The most bytes of sound in one text.
const SOUND_MAX: usize = SPEECH_SECONDS_MAX as usize * BYTES_A_SECOND;

/// How long after it was begun a text nobody finished is thrown away: the most
/// sound there can be, and a minute.
const UNFINISHED: Duration = Duration::from_secs(SPEECH_SECONDS_MAX as u64 + 60);

/// How long an engine may read nothing, with something waiting for it, before
/// it counts as hung; and how long it may take over the end of a text, loading
/// included, beside as long as the sound itself is.
const HUNG_AFTER: Duration = Duration::from_secs(60);

/// The finished texts of one client that may wait at a time.
const WAITING_MAX: usize = 4;

const UNKNOWN: &str = "That recording is over.";
const THROWN_AWAY: &str = "That recording was thrown away.";
const TOO_LONG: &str = "That is ten minutes, the most one recording holds.";
const PIECE_TOO_BIG: &str = "That is more sound than fits in one piece.";
const NOT_READ: &str = "That sound cannot be read.";
const TOO_MANY: &str = "The recordings before this one are still being written down.";
pub const TURNED_OFF: &str = "Speech dictation was turned off.";
const STOPPED: &str = "Speech dictation stopped working on that recording. Try again.";
const HUNG: &str = "Speech dictation took too long over that recording. Try again.";

/// A text as the model wrote it.
pub struct Said {
    pub text: String,
    /// Its sound, where it was begun with one of these.
    pub recording: Option<Recording>,
}

/// The text itself is never printed.
impl fmt::Debug for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Said({} bytes, {:?})", self.text.len(), self.recording)
    }
}

type Reply<T> = oneshot::Sender<Result<T, String>>;

enum Ask {
    Start(ClientId, SoundEncoding, Option<Recording>, Reply<u64>),
    Sound(ClientId, u64, Vec<u8>, Reply<()>),
    Finish(ClientId, u64, Reply<Said>),
    Cancel(ClientId, u64),
    Left(ClientId),
    End(&'static str),
    Gone(oneshot::Sender<()>),
    /// An engine that was let go of has exited.
    Exited,
}

/// Whoever talks to this computer. What is asked is done in the order it is
/// asked in, which is as soon as the method is called, whether or not its
/// answer is waited for.
#[derive(Clone)]
pub struct Talks {
    asks: mpsc::UnboundedSender<Ask>,
    /// The engine there is has loaded its model.
    loaded: Arc<AtomicBool>,
}

impl Talks {
    /// `unloaded` is told of an engine that ended before it had loaded its
    /// model. Call it from inside a Tokio runtime.
    pub fn new(engines: Arc<dyn Engines>, unloaded: Box<dyn Fn() + Send>) -> Self {
        let (ask, asked) = mpsc::unbounded_channel();
        let work = Work::new(engines, unloaded, ask.downgrade());
        let loaded = Arc::clone(&work.loaded);
        tokio::spawn(serve(work, asked));
        Self { asks: ask, loaded }
    }

    fn ask<T: Send + 'static>(&self, ask: impl FnOnce(Reply<T>) -> Ask) -> Later<T> {
        let (reply, answer) = oneshot::channel();
        let _ = self.asks.send(ask(reply));
        Box::pin(async move {
            answer
                .await
                .unwrap_or_else(|_| Err("The host is stopping.".to_owned()))
        })
    }

    /// Whether an engine has loaded its model, now and whenever it is read.
    pub fn loaded(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.loaded)
    }

    /// Begins a text of `client`'s, whose sound comes in `encoding`, and
    /// answers its id. All its sound is copied to `recording`, if there is one.
    pub fn start(
        &self,
        client: ClientId,
        encoding: SoundEncoding,
        recording: Option<Recording>,
    ) -> Later<u64> {
        self.ask(|reply| Ask::Start(client, encoding, recording, reply))
    }

    pub fn sound(&self, client: ClientId, id: u64, sound: Vec<u8>) -> Later<()> {
        self.ask(|reply| Ask::Sound(client, id, sound, reply))
    }

    /// Ends a text, and answers it as the model wrote it.
    pub fn finish(&self, client: ClientId, id: u64) -> Later<Said> {
        self.ask(|reply| Ask::Finish(client, id, reply))
    }

    pub fn cancel(&self, client: ClientId, id: u64) {
        let _ = self.asks.send(Ask::Cancel(client, id));
    }

    /// Throws away whatever `client` said.
    pub fn left(&self, client: ClientId) {
        let _ = self.asks.send(Ask::Left(client));
    }

    /// Ends the engine and every text, telling whoever waits `why`, or whoever
    /// still talks, at the next thing they ask of it.
    pub fn end(&self, why: &'static str) {
        let _ = self.asks.send(Ask::End(why));
    }

    /// Answers once every engine that was ended has exited.
    pub fn gone(&self) -> oneshot::Receiver<()> {
        let (reply, gone) = oneshot::channel();
        let _ = self.asks.send(Ask::Gone(reply));
        gone
    }
}

async fn serve(mut work: Work, mut asked: mpsc::UnboundedReceiver<Ask>) {
    loop {
        work.go_on();
        let next = work.next_deadline();
        tokio::select! {
            ask = asked.recv() => match ask {
                Some(ask) => work.asked(ask),
                None => return,
            },
            next = heard(&mut work.engine, work.stuck.is_some()) => work.heard(next),
            () = sleep_until(next.unwrap_or_else(Instant::now)), if next.is_some() => work.late(),
        }
    }
}

async fn heard(engine: &mut Option<Running>, waiting: bool) -> Next {
    match engine {
        Some(engine) => engine.next(waiting).await,
        None => std::future::pending().await,
    }
}

/// One text.
struct Talk {
    id: u64,
    client: ClientId,
    encoding: SoundEncoding,
    begun: Instant,
    /// The sound the engine has not been given yet, as it takes it.
    held: VecDeque<Vec<u8>>,
    /// How much came in all, as the engine takes it.
    bytes: usize,
    /// Who waits for the text, once it was all said.
    finish: Option<Reply<Said>>,
    /// Where all its sound is copied to, if it is.
    recording: Option<Recording>,
    /// Why there will be no text, for whoever still talks.
    lost: Option<String>,
}

/// What the engine is at.
#[derive(Clone, Copy)]
enum At {
    Nothing,
    /// It hears this text's sound.
    Hearing(u64),
    /// It was given all of this text, and owes an answer by then, whether or
    /// not anybody still wants it.
    Finishing(u64, Instant),
}

struct Work {
    engines: Arc<dyn Engines>,
    engine: Option<Running>,
    at: At,
    /// The engine has loaded its model.
    loaded: Arc<AtomicBool>,
    /// Since when something waits for the engine to read what it has.
    stuck: Option<Instant>,
    /// Since when the engine has had nothing to do.
    idle: Option<Instant>,
    /// In the order they were begun.
    talks: Vec<Talk>,
    last: u64,
    /// Told of an engine that ended before it had loaded.
    unloaded: Box<dyn Fn() + Send>,
    /// How many engines were let go of and have not exited, and who waits for
    /// there to be none.
    going: usize,
    gone: Vec<oneshot::Sender<()>>,
    /// Weak, so that this ends with the last [`Talks`].
    own: mpsc::WeakUnboundedSender<Ask>,
}

impl Work {
    fn new(
        engines: Arc<dyn Engines>,
        unloaded: Box<dyn Fn() + Send>,
        own: mpsc::WeakUnboundedSender<Ask>,
    ) -> Self {
        Self {
            engines,
            engine: None,
            at: At::Nothing,
            loaded: Arc::default(),
            stuck: None,
            idle: None,
            talks: Vec::new(),
            last: 0,
            unloaded,
            going: 0,
            gone: Vec::new(),
            own,
        }
    }

    fn has_loaded(&self) -> bool {
        self.loaded.load(Ordering::Relaxed)
    }

    fn talk(&mut self, client: ClientId, id: u64) -> Option<&mut Talk> {
        self.talks
            .iter_mut()
            .find(|talk| talk.id == id && talk.client == client)
    }

    /// Takes a text out, and tells whoever waits for it `answer`.
    fn answer(&mut self, id: u64, answer: Result<String, String>) {
        if let Some(place) = self.talks.iter().position(|talk| talk.id == id)
            && let Talk {
                finish: Some(finish),
                recording,
                ..
            } = self.talks.remove(place)
        {
            let _ = finish.send(answer.map(|text| Said { text, recording }));
        }
    }

    /// Throws away the texts `gone` names.
    fn throw_away(&mut self, gone: impl Fn(&Talk) -> bool, why: &str) {
        for talk in self.talks.extract_if(.., |talk| gone(talk)) {
            if let Some(finish) = talk.finish {
                let _ = finish.send(Err(why.to_owned()));
            }
        }
    }

    fn asked(&mut self, ask: Ask) {
        match ask {
            Ask::Start(client, encoding, recording, reply) => {
                let _ = reply.send(self.start(client, encoding, recording));
            }
            Ask::Sound(client, id, sound, reply) => {
                let _ = reply.send(self.sound(client, id, sound));
            }
            Ask::Finish(client, id, reply) => match self.talk(client, id) {
                Some(talk) if talk.finish.is_none() => {
                    talk.finish = Some(reply);
                    if let Some(why) = talk.lost.clone() {
                        self.answer(id, Err(why));
                    }
                }
                _ => {
                    let _ = reply.send(Err(UNKNOWN.to_owned()));
                }
            },
            Ask::Cancel(client, id) => {
                self.throw_away(|talk| talk.client == client && talk.id == id, THROWN_AWAY);
            }
            Ask::Left(client) => self.throw_away(|talk| talk.client == client, THROWN_AWAY),
            Ask::End(why) => self.fail_all(why),
            Ask::Gone(reply) => {
                self.gone.push(reply);
                self.tell_gone();
            }
            Ask::Exited => {
                self.going -= 1;
                self.tell_gone();
            }
        }
    }

    /// Ends the engine, if there is one, whatever it is at.
    fn let_go(&mut self) {
        self.at = At::Nothing;
        self.stuck = None;
        self.loaded.store(false, Ordering::Relaxed);
        let Some(engine) = self.engine.take() else {
            return;
        };
        self.going += 1;
        let own = self.own.clone();
        tokio::spawn(async move {
            engine.ended().await;
            if let Some(own) = own.upgrade() {
                let _ = own.send(Ask::Exited);
            }
        });
    }

    fn tell_gone(&mut self) {
        if self.going == 0 {
            for reply in self.gone.drain(..) {
                let _ = reply.send(());
            }
        }
    }

    fn start(
        &mut self,
        client: ClientId,
        encoding: SoundEncoding,
        recording: Option<Recording>,
    ) -> Result<u64, String> {
        self.throw_away(
            |talk| talk.client == client && talk.finish.is_none(),
            THROWN_AWAY,
        );
        let waiting = self.talks.iter().filter(|talk| talk.client == client);
        if waiting.count() >= WAITING_MAX {
            return Err(TOO_MANY.to_owned());
        }
        self.last += 1;
        self.talks.push(Talk {
            id: self.last,
            client,
            encoding,
            begun: Instant::now(),
            held: VecDeque::new(),
            bytes: 0,
            finish: None,
            recording,
            lost: None,
        });
        Ok(self.last)
    }

    fn sound(&mut self, client: ClientId, id: u64, sound: Vec<u8>) -> Result<(), String> {
        let talk = self
            .talk(client, id)
            .filter(|talk| talk.finish.is_none())
            .ok_or(UNKNOWN)?;
        if let Some(why) = &talk.lost {
            return Err(why.clone());
        }
        let is_too_big = |sound: &[u8]| sound.len() > SPEECH_PIECE_MAX;
        if is_too_big(&sound) {
            return Err(PIECE_TOO_BIG.to_owned());
        }
        let sound = match talk.encoding {
            SoundEncoding::Pcm16 => sound,
            SoundEncoding::ImaAdpcm => adpcm::to_pcm16(&sound).ok_or(NOT_READ)?,
        };
        if is_too_big(&sound) {
            return Err(PIECE_TOO_BIG.to_owned());
        }
        if talk.bytes + sound.len() > SOUND_MAX {
            return Err(TOO_LONG.to_owned());
        }
        talk.bytes += sound.len();
        if let Some(recording) = &mut talk.recording {
            recording.hears(&sound);
        }
        match talk.held.back_mut() {
            _ if sound.is_empty() => {}
            Some(last) if last.len() + sound.len() <= HELD_PIECE => last.extend(sound),
            _ => talk.held.push_back(sound),
        }
        Ok(())
    }

    /// Gives the engine what it can be given, and starts one when somebody
    /// talks and there is none.
    fn go_on(&mut self) {
        if self.engine.is_none() && self.wanted().is_some() {
            self.engine = Some(self.engines.start());
        }
        while let Some(engine) = &self.engine
            && let Some((frame, then)) = Self::next_frame(self.at, self.wanted(), &mut self.talks)
        {
            if let Err(frame) = engine.send(frame) {
                // It goes when there is room.
                if let (ToEngine::Sound(sound), At::Hearing(id)) = (frame, self.at)
                    && let Some(talk) = self.talks.iter_mut().find(|talk| talk.id == id)
                {
                    talk.held.push_front(sound);
                }
                self.stuck = self.stuck.or_else(|| Some(Instant::now()));
                self.idle = None;
                return;
            }
            self.stuck = None;
            self.at = then;
        }
        self.stuck = None;
        self.idle = match (&self.engine, self.at) {
            (Some(_), At::Nothing) => self.idle.or_else(|| Some(Instant::now())),
            _ => None,
        };
    }

    /// The text the engine is to hear next: one that was said whole goes before
    /// one that is still spoken.
    fn wanted(&self) -> Option<u64> {
        let mut wanted = self.talks.iter().filter(|talk| talk.lost.is_none());
        let first = wanted.clone().next();
        wanted
            .find(|talk| talk.finish.is_some())
            .or(first)
            .map(|talk| talk.id)
    }

    /// What an engine that is `at` this is to be sent next, and what it is at
    /// then. The sound is taken out of its text.
    fn next_frame(at: At, wanted: Option<u64>, talks: &mut [Talk]) -> Option<(ToEngine, At)> {
        match at {
            At::Nothing => wanted.map(|id| (ToEngine::Begin(Form::SPEECH), At::Hearing(id))),
            At::Hearing(id) => {
                let Some(talk) = talks.iter_mut().find(|talk| talk.id == id) else {
                    // It was thrown away while the engine heard it.
                    return Some((ToEngine::Cancel, At::Nothing));
                };
                if let Some(sound) = talk.held.pop_front() {
                    return Some((ToEngine::Sound(sound), at));
                }
                talk.finish.as_ref()?;
                let sound = Duration::from_secs((talk.bytes / BYTES_A_SECOND) as u64);
                let by = Instant::now() + HUNG_AFTER + sound;
                Some((ToEngine::Finish, At::Finishing(id, by)))
            }
            At::Finishing(..) => None,
        }
    }

    fn heard(&mut self, next: Next) {
        match next {
            // `go_on` makes use of it.
            Next::Room => {}
            Next::Said(FromEngine::Loaded(_)) => self.loaded.store(true, Ordering::Relaxed),
            Next::Said(FromEngine::Text(text)) => {
                self.loaded.store(true, Ordering::Relaxed);
                if let At::Finishing(id, _) = self.at {
                    self.at = At::Nothing;
                    self.answer(id, Ok(text));
                }
            }
            Next::Said(FromEngine::Failed(why)) if !self.has_loaded() => self.not_loaded(&why),
            Next::Said(FromEngine::Failed(why)) => {
                if let At::Finishing(id, _) = self.at {
                    self.at = At::Nothing;
                    self.answer(id, Err(why));
                }
            }
            // It is asked for none.
            Next::Said(FromEngine::Tags(_)) => {}
            Next::Exited if !self.has_loaded() => self.not_loaded(STOPPED),
            Next::Exited => self.lose(STOPPED),
        }
    }

    /// The engine is given up, and the text it was at with it.
    fn lose(&mut self, why: &str) {
        let at = self.at;
        self.let_go();
        if let At::Hearing(id) | At::Finishing(id, _) = at {
            self.fail(id, why);
        }
    }

    /// The engine could not load its model: that is the end of it for
    /// everybody who waits.
    fn not_loaded(&mut self, why: &str) {
        self.fail_all(why);
        (self.unloaded)();
    }

    /// Ends the engine, and every text with it.
    fn fail_all(&mut self, why: &str) {
        self.let_go();
        let all: Vec<u64> = self.talks.iter().map(|talk| talk.id).collect();
        for id in all {
            self.fail(id, why);
        }
    }

    /// There will be no text of this: whoever waits for it is told, or whoever
    /// still talks, at the next thing they ask of it.
    fn fail(&mut self, id: u64, why: &str) {
        let Some(talk) = self.talks.iter_mut().find(|talk| talk.id == id) else {
            return;
        };
        if talk.finish.is_some() {
            self.answer(id, Err(why.to_owned()));
        } else {
            talk.held.clear();
            talk.recording = None;
            talk.lost.get_or_insert_with(|| why.to_owned());
        }
    }

    /// When [`Self::late`] has something to do.
    fn next_deadline(&self) -> Option<Instant> {
        let answer = match self.at {
            At::Finishing(_, by) => Some(by),
            _ => None,
        };
        let stuck = self.stuck.map(|since| since + HUNG_AFTER);
        let idle = self.idle.map(|since| since + IDLE);
        let unfinished = self
            .talks
            .iter()
            .filter(|talk| talk.finish.is_none())
            .map(|talk| talk.begun + UNFINISHED);
        unfinished.chain(answer).chain(stuck).chain(idle).min()
    }

    fn late(&mut self) {
        let now = Instant::now();
        if self.idle.is_some_and(|since| now >= since + IDLE) {
            self.let_go();
            self.idle = None;
        }
        let unanswered = matches!(self.at, At::Finishing(_, by) if now >= by);
        if unanswered || self.stuck.is_some_and(|since| now >= since + HUNG_AFTER) {
            self.lose(HUNG);
        }
        self.throw_away(
            |talk| talk.finish.is_none() && now >= talk.begun + UNFINISHED,
            THROWN_AWAY,
        );
    }
}

/// Every piece a client may send fits in one frame.
const _: () = assert!(SPEECH_PIECE_MAX <= MOST_BYTES);

#[cfg(test)]
mod tests;
