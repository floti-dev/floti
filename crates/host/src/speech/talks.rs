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
//!
//! The same engine says of each word of a finished text what it is
//! ([`Talks::mark`]), where it is one that can and was there for the text.
//! Nobody waits long for that.
//!
//! Two things are done only while nobody talks: the files are changed
//! ([`Talks::pause`]), for which whoever begins to talk meanwhile waits without
//! noticing, and the models are laid out ([`Talks::pack`]), which is given up
//! and begun again later when somebody talks.

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use floti_protocol::channel::Later;
use floti_protocol::channels::speech::{SPEECH_PIECE_MAX, SPEECH_SECONDS_MAX, SoundEncoding};
use floti_speech_cleanup::Tag;
use floti_speech_engine::{Form, FromEngine, MOST_BYTES, MOST_TEXT, ToEngine};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until, timeout};

use super::adpcm;
use super::engine::{Engines, Next, Packing, Running};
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

/// How long the marks of a text are waited for.
const MARKED_WITHIN: Duration = Duration::from_secs(1);

/// How long nobody has talked before the models are laid out. Who just did
/// often goes on.
const QUIET: Duration = Duration::from_secs(30);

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
    Mark(String, Marked),
    Left(ClientId),
    End(&'static str),
    Gone(oneshot::Sender<()>),
    Pause(oneshot::Sender<()>),
    Resume(Option<Arc<dyn Engines>>),
    Pack(Packed),
    /// A program that was let go of has exited.
    Exited,
}

/// Whoever waits for the marks of a text. Dropped, there are none.
type Marked = oneshot::Sender<Option<Vec<Tag>>>;

/// Whoever waits for the models to be laid out. Dropped, it was ended.
type Packed = oneshot::Sender<Result<(), String>>;

/// Whoever talks to this computer. What is asked is done in the order it is
/// asked in, which is as soon as the method is called, whether or not its
/// answer is waited for.
#[derive(Clone)]
pub struct Talks {
    asks: mpsc::UnboundedSender<Ask>,
}

impl Talks {
    /// `unloaded` is told of an engine that ended before it had loaded its
    /// model. Call it from inside a Tokio runtime.
    pub fn new(engines: Arc<dyn Engines>, unloaded: Box<dyn Fn() + Send>) -> Self {
        let (ask, asked) = mpsc::unbounded_channel();
        let work = Work::new(engines, unloaded, ask.downgrade());
        tokio::spawn(serve(work, asked));
        Self { asks: ask }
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

    /// A tag for each word of `text`, or why there are none. It starts no
    /// engine: the one that wrote the text down is there.
    pub async fn mark(&self, text: String) -> Result<Vec<Tag>, &'static str> {
        let (reply, marked) = oneshot::channel();
        let _ = self.asks.send(Ask::Mark(text, reply));
        match timeout(MARKED_WITHIN, marked).await {
            Ok(Ok(Some(tags))) => Ok(tags),
            Ok(_) => Err("the engine marked no words"),
            Err(_) => Err("the engine took too long to mark its words"),
        }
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

    /// Answers once nobody talks and no engine runs. From then on none is
    /// started, and whoever begins to talk waits, until [`Self::resume`].
    pub fn pause(&self) -> oneshot::Receiver<()> {
        let (reply, paused) = oneshot::channel();
        let _ = self.asks.send(Ask::Pause(reply));
        paused
    }

    /// Goes on after [`Self::pause`], with other engines where there are some.
    pub fn resume(&self, engines: Option<Arc<dyn Engines>>) {
        let _ = self.asks.send(Ask::Resume(engines));
    }

    /// Has the models laid out for this computer while nobody talks, and
    /// answers how that went. [`Self::end`] ends it, and then there is no
    /// answer.
    pub fn pack(&self) -> oneshot::Receiver<Result<(), String>> {
        let (reply, packed) = oneshot::channel();
        let _ = self.asks.send(Ask::Pack(reply));
        packed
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
            how = packed(&mut work.packing) => work.packed(how),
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

async fn packed(packing: &mut Option<Pack>) -> Result<(), String> {
    match packing.as_mut().and_then(|pack| pack.running.as_mut()) {
        Some(running) => running.done().await,
        None => std::future::pending().await,
    }
}

/// Laying the models out.
struct Pack {
    reply: Packed,
    /// `None` while somebody talks, or has just now.
    running: Option<Packing>,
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
    loaded: bool,
    /// It is one that marks words.
    marks: bool,
    /// Who waits for the marks of a text, in the order they asked, also those
    /// who gave up: each has an answer coming.
    marked: VecDeque<Marked>,
    /// Since when something waits for the engine to read what it has.
    stuck: Option<Instant>,
    /// Since when the engine has had nothing to do.
    idle: Option<Instant>,
    /// In the order they were begun.
    talks: Vec<Talk>,
    last: u64,
    /// Told of an engine that ended before it had loaded.
    unloaded: Box<dyn Fn() + Send>,
    /// How many programs were let go of and have not exited, and who waits for
    /// there to be none.
    going: usize,
    gone: Vec<oneshot::Sender<()>>,
    /// Who waits for nobody to talk, to change the files.
    pausing: Option<oneshot::Sender<()>>,
    /// The files are being changed.
    paused: bool,
    packing: Option<Pack>,
    /// Somebody talked when this was last looked at.
    was_talking: bool,
    /// When somebody last stopped.
    talked: Option<Instant>,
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
            loaded: false,
            marks: false,
            marked: VecDeque::new(),
            stuck: None,
            idle: None,
            talks: Vec::new(),
            last: 0,
            unloaded,
            going: 0,
            gone: Vec::new(),
            pausing: None,
            paused: false,
            packing: None,
            was_talking: false,
            talked: None,
            own,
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
            Ask::Mark(text, reply) => self.mark(text, reply),
            Ask::End(why) => {
                self.fail_all(why);
                self.stop_packing();
                self.packing = None;
            }
            Ask::Pause(reply) => self.pausing = Some(reply),
            Ask::Resume(engines) => {
                self.pausing = None;
                self.paused = false;
                if let Some(engines) = engines {
                    self.engines = engines;
                }
            }
            Ask::Pack(reply) => {
                self.stop_packing();
                self.packing = Some(Pack {
                    reply,
                    running: None,
                });
            }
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
        self.loaded = false;
        self.marks = false;
        self.marked.clear();
        if let Some(engine) = self.engine.take() {
            self.goes(engine.ended());
        }
    }

    /// Waits for a program to exit.
    fn goes(&mut self, ended: impl Future<Output = ()> + Send + 'static) {
        self.going += 1;
        let own = self.own.clone();
        tokio::spawn(async move {
            ended.await;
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

    /// Asks for the marks of `text` where the engine there is gives some and
    /// reads what it is sent.
    fn mark(&mut self, text: String, reply: Marked) {
        if let Some(engine) = &self.engine
            && self.marks
            && text.len() <= MOST_TEXT
            && engine.send(ToEngine::Mark(text)).is_ok()
        {
            self.marked.push_back(reply);
            self.idle = None;
            self.talked = Some(Instant::now());
        }
    }

    /// Does what waits for nobody to talk, and gives it up when somebody does.
    fn while_nobody_talks(&mut self) {
        let is_talking = self.wanted().is_some();
        if is_talking {
            self.stop_packing();
        } else {
            if self.was_talking {
                self.talked = Some(Instant::now());
            }
            if let Some(reply) = self.pausing.take() {
                self.paused = true;
                self.stop_packing();
                self.let_go();
                self.gone.push(reply);
                self.tell_gone();
            }
            let is_due = self
                .packs_at()
                .is_some_and(|due| due.is_none_or(|due| due <= Instant::now()));
            if is_due && let Some(pack) = &mut self.packing {
                pack.running = Some(self.engines.pack());
            }
        }
        self.was_talking = is_talking;
    }

    /// When the models are to be laid out, if they are: at a time, or now.
    fn packs_at(&self) -> Option<Option<Instant>> {
        // One that is still ending has its files open.
        let may = self.wanted().is_none() && !self.paused && self.going == 0;
        let waits = |pack: &&Pack| may && pack.running.is_none();
        self.packing.as_ref().filter(waits)?;
        Some(self.talked.map(|since| since + QUIET))
    }

    /// Ends the program that lays the models out. It is started again once it
    /// can be.
    fn stop_packing(&mut self) {
        if let Some(running) = self.packing.as_mut().and_then(|pack| pack.running.take()) {
            self.goes(running.ended());
        }
    }

    fn packed(&mut self, how: Result<(), String>) {
        if let Some(pack) = self.packing.take() {
            let _ = pack.reply.send(how);
        }
    }

    /// Gives the engine what it can be given, and starts one when somebody
    /// talks and there is none.
    fn go_on(&mut self) {
        self.while_nobody_talks();
        if self.engine.is_none() && !self.paused && self.wanted().is_some() {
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
            Next::Said(FromEngine::Loaded(version)) => {
                self.loaded = true;
                // To one that says none a text to mark is a broken frame.
                self.marks = !version.is_empty();
            }
            Next::Said(FromEngine::Text(text)) => {
                self.loaded = true;
                if let At::Finishing(id, _) = self.at {
                    self.at = At::Nothing;
                    self.answer(id, Ok(text));
                }
            }
            Next::Said(FromEngine::Failed(why)) if !self.loaded => self.not_loaded(&why),
            Next::Said(FromEngine::Failed(why)) => {
                if let At::Finishing(id, _) = self.at {
                    self.at = At::Nothing;
                    self.answer(id, Err(why));
                }
            }
            Next::Said(FromEngine::Tags(tags)) => {
                if let Some(reply) = self.marked.pop_front() {
                    let _ = reply.send(tags);
                }
            }
            Next::Exited if !self.loaded => self.not_loaded(STOPPED),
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
        let pack = self.packs_at().flatten();
        unfinished
            .chain(answer)
            .chain(stuck)
            .chain(idle)
            .chain(pack)
            .min()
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
