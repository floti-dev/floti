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
//! nothing else: the others go to the next one.

use std::sync::Arc;
use std::time::Duration;

use floti_protocol::channel::Later;
use floti_protocol::channels::speech::{SPEECH_PIECE_MAX, SPEECH_SECONDS_MAX};
use floti_speech_engine::{Form, FromEngine, MOST_BYTES, ToEngine};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};

use super::engine::{Engines, Running};
use crate::session::ClientId;

/// How long an engine nobody talks to is kept.
pub const IDLE: Duration = Duration::from_secs(5 * 60);

/// The bytes a second of [`Form::SPEECH`] takes.
const BYTES_A_SECOND: usize = 2 * 16_000;

/// The most bytes of sound in one text.
const SOUND_MAX: usize = SPEECH_SECONDS_MAX as usize * BYTES_A_SECOND;

/// How long after it was begun a text nobody finished is thrown away: the most
/// sound there can be, and a minute.
const UNFINISHED: Duration = Duration::from_secs(SPEECH_SECONDS_MAX as u64 + 60);

/// How long an engine may take over the end of a text, loading included,
/// before it counts as hung, beside as long as the sound itself is.
const ANSWERS_WITHIN: Duration = Duration::from_secs(60);

/// The finished texts of one client that may wait at a time.
const WAITING_MAX: usize = 4;

const UNKNOWN: &str = "That recording is over.";
const THROWN_AWAY: &str = "That recording was thrown away.";
const TOO_LONG: &str = "That is ten minutes, the most one recording holds.";
const PIECE_TOO_BIG: &str = "That is more sound than fits in one piece.";
const TOO_MANY: &str = "The recordings before this one are still being written down.";
const TURNED_OFF: &str = "Voice typing was turned off.";
const STOPPED: &str = "Voice typing stopped working on that recording. Try again.";
const HUNG: &str = "Voice typing took too long over that recording. Try again.";

type Reply<T> = oneshot::Sender<Result<T, String>>;

enum Ask {
    Start(ClientId, Reply<u64>),
    Sound(ClientId, u64, Vec<u8>, Reply<()>),
    Finish(ClientId, u64, Reply<String>),
    Cancel(ClientId, u64),
    Left(ClientId),
    End(oneshot::Sender<()>),
}

/// Whoever talks to this computer. What is asked is done in the order it is
/// asked in, which is as soon as the method is called, whether or not its
/// answer is waited for.
#[derive(Clone)]
pub struct Talks(mpsc::UnboundedSender<Ask>);

impl Talks {
    /// Call it from inside a Tokio runtime.
    pub fn new(engines: Arc<dyn Engines>) -> Self {
        let (ask, asked) = mpsc::unbounded_channel();
        tokio::spawn(serve(Work::new(engines), asked));
        Self(ask)
    }

    fn ask<T: Send + 'static>(&self, ask: impl FnOnce(Reply<T>) -> Ask) -> Later<T> {
        let (reply, answer) = oneshot::channel();
        let _ = self.0.send(ask(reply));
        Box::pin(async move {
            answer
                .await
                .unwrap_or_else(|_| Err("The host is stopping.".to_owned()))
        })
    }

    /// Begins a text of `client`'s, and answers its id.
    pub fn start(&self, client: ClientId) -> Later<u64> {
        self.ask(|reply| Ask::Start(client, reply))
    }

    pub fn sound(&self, client: ClientId, id: u64, sound: Vec<u8>) -> Later<()> {
        self.ask(|reply| Ask::Sound(client, id, sound, reply))
    }

    /// Ends a text, and answers it as the model wrote it.
    pub fn finish(&self, client: ClientId, id: u64) -> Later<String> {
        self.ask(|reply| Ask::Finish(client, id, reply))
    }

    pub fn cancel(&self, client: ClientId, id: u64) {
        let _ = self.0.send(Ask::Cancel(client, id));
    }

    /// Throws away whatever `client` said.
    pub fn left(&self, client: ClientId) {
        let _ = self.0.send(Ask::Left(client));
    }

    /// Throws everything away and ends the engine; answers once it has exited.
    pub fn end(&self) -> oneshot::Receiver<()> {
        let (reply, ended) = oneshot::channel();
        let _ = self.0.send(Ask::End(reply));
        ended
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
            said = said(&mut work.engine) => work.said(said),
            () = sleep_until(next.unwrap_or_else(Instant::now)), if next.is_some() => work.late(),
        }
    }
}

async fn said(engine: &mut Option<Running>) -> Option<FromEngine> {
    match engine {
        Some(engine) => engine.said().await,
        None => std::future::pending().await,
    }
}

/// One text.
struct Talk {
    id: u64,
    client: ClientId,
    begun: Instant,
    /// The sound the engine has not been given yet.
    held: Vec<Vec<u8>>,
    /// How much came in all.
    bytes: usize,
    /// Who waits for the text, once it was all said.
    finish: Option<Reply<String>>,
    /// Why there will be no text: the engine ended with its sound.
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
    /// Why the engine is about to end, when it said.
    why: Option<String>,
    /// Since when the engine has had nothing to do.
    idle: Option<Instant>,
    /// In the order they were begun.
    talks: Vec<Talk>,
    last: u64,
}

impl Work {
    fn new(engines: Arc<dyn Engines>) -> Self {
        Self {
            engines,
            engine: None,
            at: At::Nothing,
            why: None,
            idle: None,
            talks: Vec::new(),
            last: 0,
        }
    }

    fn talk(&mut self, client: ClientId, id: u64) -> Option<&mut Talk> {
        self.talks
            .iter_mut()
            .find(|talk| talk.id == id && talk.client == client)
    }

    /// Takes a text out, and tells whoever waits for it `answer`.
    fn answer(&mut self, id: u64, answer: Result<String, String>) {
        if let Some(place) = self.talks.iter().position(|talk| talk.id == id)
            && let Some(finish) = self.talks.remove(place).finish
        {
            let _ = finish.send(answer);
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
            Ask::Start(client, reply) => {
                let _ = reply.send(self.start(client));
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
            Ask::End(ended) => {
                self.throw_away(|_| true, TURNED_OFF);
                self.at = At::Nothing;
                let engine = self.engine.take();
                tokio::spawn(async move {
                    if let Some(engine) = engine {
                        engine.ended().await;
                    }
                    let _ = ended.send(());
                });
            }
        }
    }

    fn start(&mut self, client: ClientId) -> Result<u64, String> {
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
            begun: Instant::now(),
            held: Vec::new(),
            bytes: 0,
            finish: None,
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
        if sound.len() > SPEECH_PIECE_MAX {
            return Err(PIECE_TOO_BIG.to_owned());
        }
        if talk.bytes + sound.len() > SOUND_MAX {
            return Err(TOO_LONG.to_owned());
        }
        talk.bytes += sound.len();
        talk.held.push(sound);
        Ok(())
    }

    /// Gives the engine what it can be given, and starts one when somebody
    /// talks and there is none.
    fn go_on(&mut self) {
        // A text that was thrown away while the engine heard it.
        if let At::Hearing(id) = self.at
            && !self.talks.iter().any(|talk| talk.id == id)
        {
            self.send(ToEngine::Cancel);
            self.at = At::Nothing;
        }
        if let At::Nothing = self.at {
            // One that was said whole goes before one that is still spoken.
            let wanted = |talk: &&Talk| talk.lost.is_none();
            let next = self
                .talks
                .iter()
                .filter(wanted)
                .find(|talk| talk.finish.is_some())
                .or_else(|| self.talks.iter().find(wanted))
                .map(|talk| talk.id);
            if let Some(id) = next {
                if self.engine.is_none() {
                    self.why = None;
                    self.engine = Some(self.engines.start());
                }
                self.send(ToEngine::Begin(Form::SPEECH));
                self.at = At::Hearing(id);
            }
        }
        if let At::Hearing(id) = self.at
            && let Some(engine) = &self.engine
            && let Some(talk) = self.talks.iter_mut().find(|talk| talk.id == id)
        {
            for sound in talk.held.drain(..) {
                engine.send(ToEngine::Sound(sound));
            }
            if talk.finish.is_some() {
                engine.send(ToEngine::Finish);
                let sound = Duration::from_secs((talk.bytes / BYTES_A_SECOND) as u64);
                self.at = At::Finishing(id, Instant::now() + ANSWERS_WITHIN + sound);
            }
        }
        self.idle = match (&self.engine, self.at) {
            (Some(_), At::Nothing) => self.idle.or_else(|| Some(Instant::now())),
            _ => None,
        };
    }

    fn send(&self, frame: ToEngine) {
        if let Some(engine) = &self.engine {
            engine.send(frame);
        }
    }

    fn said(&mut self, said: Option<FromEngine>) {
        match (said, self.at) {
            (Some(FromEngine::Text(text)), At::Finishing(id, _)) => {
                self.at = At::Nothing;
                self.answer(id, Ok(text));
            }
            (Some(FromEngine::Failed(why)), At::Finishing(id, _)) => {
                self.at = At::Nothing;
                self.answer(id, Err(why));
            }
            (Some(FromEngine::Failed(why)), _) => self.why = Some(why),
            (Some(FromEngine::Loaded | FromEngine::Text(_)), _) => {}
            (None, _) => {
                let why = self.why.take().unwrap_or_else(|| STOPPED.to_owned());
                self.lose(&why);
            }
        }
    }

    /// The engine is gone, and the text it was at with it.
    fn lose(&mut self, why: &str) {
        self.engine = None;
        match std::mem::replace(&mut self.at, At::Nothing) {
            At::Nothing => {}
            At::Hearing(id) => {
                if let Some(talk) = self.talks.iter_mut().find(|talk| talk.id == id) {
                    talk.lost = Some(why.to_owned());
                    talk.held = Vec::new();
                }
            }
            At::Finishing(id, _) => self.answer(id, Err(why.to_owned())),
        }
    }

    /// When [`Self::late`] has something to do.
    fn next_deadline(&self) -> Option<Instant> {
        let answer = match self.at {
            At::Finishing(_, by) => Some(by),
            _ => None,
        };
        let idle = self.idle.map(|since| since + IDLE);
        let unfinished = self
            .talks
            .iter()
            .filter(|talk| talk.finish.is_none())
            .map(|talk| talk.begun + UNFINISHED);
        unfinished.chain(answer).chain(idle).min()
    }

    fn late(&mut self) {
        let now = Instant::now();
        if self.idle.is_some_and(|since| now >= since + IDLE) {
            self.engine = None;
        }
        if let At::Finishing(_, by) = self.at
            && now >= by
        {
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
