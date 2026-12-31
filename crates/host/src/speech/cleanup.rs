//! Cleaning up what was said, with a language model in a program of its own
//! (`crates/cleanup-engine`). What to ask it, and which answers to believe, is
//! `crates/speech-cleanup`'s to say.
//!
//! The engine is started when somebody begins to talk, so that it is ready when
//! they stop, and ended once there was no text for [`IDLE`]. It is at one text
//! at a time. The beginnings of the prompts take a slow computer a minute to
//! read, once, so that is done after the download and whenever the user's own
//! words change, which are in them. Whatever goes wrong, the words that were
//! said stand.

mod processor;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;
use std::{fmt, io};

use floti_cleanup_engine::{FromEngine, Request, ToEngine};
use floti_speech_cleanup::{Cleaned, Cleanup, Model, Prompt};
use floti_speech_text::OwnWord;
use tokio::runtime::Handle;
use tokio::sync::{Mutex, MutexGuard, oneshot, watch};
use tokio::time::{Instant, sleep_until, timeout};

use super::SpeechFrom;
use super::engine::{Engines, Frames, Next, Program, Running};
use super::pieces::Piece;
use super::service::{Made, Part, Reports, Speech, Tell, Uses, program_in, takes};
use super::talks::IDLE;
use crate::downloads::{Files, PAUSES, https};
use crate::platform::memory::{self, Memory as _};
use crate::platform::private_files::{self, PrivateFiles as _};
use crate::update::network::Stop;

/// Where the pieces are, in the data folder.
pub const CLEANUP_FOLDER: &str = "speech-cleanup";

/// Where the engine keeps the prompts it has read, in that folder.
const READ_FOLDER: &str = "read";

const SHORT_OF_MEMORY: &str =
    "This computer is short of memory, so what you say is not improved now.";

const TOO_SMALL: &str = "This computer doesn't have enough memory for Improved dictation.";

const NO_FOLDER: &str =
    "Improved dictation cannot use its folder, so what you say is not improved now.";

const PREPARING: &str = "Getting ready, which can take a minute.";

/// Why nothing came of a text.
const NOT_STARTED: &str = "it could not be started";
const TURNED_OFF: &str = "it was turned off";
const TOO_LATE: &str = "it took too long";

/// Cleaning this up takes both prompts.
const FIRST_TEXT: &str = "Open the first page, I mean the second, and wait.";

/// The slowest computer has read its prompts after so long.
const MOST_PREPARING: Duration = Duration::from_secs(5 * 60);

/// An engine that says nothing for so long, with something to do, is hung.
const HUNG_AFTER: Duration = Duration::from_secs(60);

/// How long a text of so many words may take.
fn limit(said: &str) -> Duration {
    let words = said.split_whitespace().count();
    Duration::from_secs(4 + words as u64 / 25)
}

/// Why a computer with `total` bytes of memory in all cannot run what needs
/// `needed` of them. One whose memory cannot be told is taken to have enough.
fn too_small(total: Option<u64>, needed: u64) -> Option<&'static str> {
    total
        .is_some_and(|total| total < needed)
        .then_some(TOO_SMALL)
}

/// The memory there is not enough of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Short {
    needed: u64,
    free: Option<u64>,
}

impl fmt::Display for Short {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let megabytes = |bytes: u64| bytes / 1_000_000;
        write!(
            to,
            "{} MB of memory are needed and ",
            megabytes(self.needed)
        )?;
        match self.free {
            Some(free) => write!(to, "{} MB are free", megabytes(free)),
            None => to.write_str("how much is free cannot be told"),
        }
    }
}

/// Whether so much more fits in the memory that is free. Where that cannot be
/// told it does not: a computer that is out of memory stops altogether.
fn fits(free: Option<u64>, needed: u64) -> Result<(), Short> {
    match free {
        Some(free) if free >= needed => Ok(()),
        _ => Err(Short { needed, free }),
    }
}

/// Whether the model fits in the memory that is free now.
type HasRoom = Box<dyn Fn() -> Result<(), Short> + Send + Sync>;

/// The cleanup engine's frames.
pub struct Asking;

impl Frames for Asking {
    type To = ToEngine;
    type From = FromEngine;
    const NAME: &'static str = "cleanup engine";

    fn write(frame: &ToEngine, to: &mut impl io::Write) -> io::Result<()> {
        frame.write(to)
    }

    fn read(from: &mut impl io::Read) -> io::Result<Option<FromEngine>> {
        FromEngine::read(from)
    }

    fn unstarted(err: &io::Error) -> FromEngine {
        FromEngine::NotLoaded(format!("it could not be started: {err}"))
    }
}

/// Cleaning up what was said, as a part that is turned on by itself.
pub type Cleaning = Part<Cleaner>;

impl Cleaning {
    /// Off, telling every change to `tell`, or `None` where there is no program
    /// for this kind of computer. Call it from inside a Tokio runtime.
    /// It cleans up what `speech` writes down, and `own` reads the user's own
    /// words.
    pub fn new(
        from: &SpeechFrom,
        data: &Path,
        speech: &Speech,
        own: Own,
        tell: Tell,
    ) -> Option<Self> {
        let pieces = from.cleanup_pieces()?;
        let folder = data.join(CLEANUP_FOLDER);
        let is_model = |piece: &&Piece| !piece.program;
        let model = pieces.iter().find(is_model)?.clone();
        let read = folder.join(READ_FOLDER);
        let engines = Program {
            program: program_in(&folder, Some(&pieces)),
            given: vec![folder.join(&model.name), read.clone()],
        };
        let needed = from.cleanup_memory_needed();
        let made = Made {
            pieces: Some(pieces),
            unfit: processor::lacks().or_else(|| too_small(memory::Native.total(), needed)),
            files: Files::new(folder, "voice typing"),
            networks: https(),
            pauses: &PAUSES,
            tell,
        };
        let speech_takes = speech.still_takes();
        let has_room = move || fits(memory::Native.free(), takes(model.bytes) + speech_takes());
        Some(Self::make(made, |reports| {
            Cleaner::new(Arc::new(engines), Box::new(has_room), own, read, reports)
        }))
    }

    /// It, while it is on and ready.
    pub fn ready(&self) -> Option<Ready> {
        self.in_use(|Cleaner(shared)| Ready {
            shared: Arc::clone(shared),
            count: *shared.ended.borrow(),
        })
    }
}

/// Reads the user's own words, which may be on the disk.
pub type Own = Box<dyn Fn() -> Vec<OwnWord> + Send + Sync>;

/// What cleans up a text.
pub struct Cleaner(Arc<Shared>);

/// It as it was found on and ready. Once it is turned off nothing more comes of
/// this, whatever waited meanwhile, and also when it is on again.
#[derive(Clone)]
pub struct Ready {
    shared: Arc<Shared>,
    /// The count of [`Shared::ended`] then.
    count: u64,
}

struct Shared {
    engines: Arc<dyn Engines<Asking>>,
    has_room: HasRoom,
    own: Own,
    /// What the engine writes of its own.
    read: PathBuf,
    reports: Reports<Cleaner>,
    /// How often it was ended from outside. An engine of an earlier count is
    /// to go, and a text begun then is not cleaned up.
    ended: watch::Sender<u64>,
    /// The engine there is. Whoever is at a text holds it.
    held: Mutex<Option<Held>>,
    runtime: Handle,
}

/// Whether it is logged that there is no room for the engine.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Refusal {
    Logged,
    Silent,
}

struct Held {
    engine: Running<Asking>,
    /// The count of [`Shared::ended`] it was started at.
    of: u64,
    loaded: bool,
    /// The beginnings it was told to keep.
    keeps: [String; 2],
    /// The last request's id.
    last: u32,
    /// Its last request has no answer yet.
    owes: bool,
    /// Since when it has said nothing, with something to do.
    silent: Option<Instant>,
    used: Instant,
}

impl Uses for Cleaner {
    const PART: &'static str = "Improved dictation";

    fn end(&self, _why: &'static str) {
        self.0.ended.send_modify(|count| *count += 1);
        let shared = Arc::clone(&self.0);
        self.0.runtime.spawn(async move {
            drop(shared.hold().await);
        });
    }

    fn gone(&self) -> oneshot::Receiver<()> {
        let (reply, gone) = oneshot::channel();
        let shared = Arc::clone(&self.0);
        self.0.runtime.spawn(async move {
            drop(shared.hold().await);
            let _ = reply.send(());
        });
        gone
    }

    fn hindrance(&self) -> Option<&'static str> {
        (self.0.has_room)().err().map(|_| SHORT_OF_MEMORY)
    }

    fn prepare(&self, stop: &Stop) {
        let shared = &self.0;
        // In this order: whoever turns it off asks `stop` before they end it.
        let count = *shared.ended.borrow();
        if stop.is_asked() {
            return;
        }
        let cleanup = Cleanup::new(&(shared.own)());
        let mut ended = shared.ended.subscribe();
        let work = async {
            let mut held = shared.hold().await;
            if shared.start(&mut held, count, &cleanup, Refusal::Logged) {
                shared.reports.note(Some(PREPARING));
                let mut asked = Asked {
                    shared,
                    held: &mut held,
                };
                cleanup.clean(FIRST_TEXT, &mut asked).await;
                shared.reports.note(None);
            }
        };
        shared.runtime.block_on(async {
            tokio::select! {
                biased;
                _ = ended.wait_for(|now| *now != count) => {}
                done = timeout(MOST_PREPARING, work) => if done.is_err() {
                    shared.reports.note(None);
                }
            }
        });
    }

    fn forget(&self) -> io::Result<()> {
        forget(&self.0.read)
    }
}

/// Whether the engine writes files of this name (its `src/read.rs`).
fn is_the_engines(name: &str) -> bool {
    let hash = name.strip_suffix(".read").and_then(|name| name.get(..17));
    let is_hash = |hash: &str| hash.ends_with('-') && u64::from_str_radix(&hash[..16], 16).is_ok();
    name == "being-written.part" || hash.is_some_and(is_hash)
}

/// Deletes what the engine wrote in `folder`, and it where nothing else is in
/// it. A link to another is left alone.
fn forget(folder: &Path) -> io::Result<()> {
    if !std::fs::symlink_metadata(folder).is_ok_and(|found| found.is_dir()) {
        return Ok(());
    }
    let mut is_empty = true;
    for file in std::fs::read_dir(folder)? {
        let file = file?;
        if file.file_name().to_str().is_some_and(is_the_engines) {
            std::fs::remove_file(file.path())?;
        } else {
            is_empty = false;
        }
    }
    if is_empty {
        std::fs::remove_dir(folder)?;
    }
    Ok(())
}

/// Has `folder` there for the engine to keep the prompts in, which have the
/// user's own words in them, so for this user alone. One that others can open
/// is made anew.
fn keep_private(folder: &Path) -> crate::Result<()> {
    let files = private_files::Native;
    files.private_folder(folder).or_else(|_| {
        forget(folder).map_err(|source| crate::Error::path("delete", folder, source))?;
        files.private_folder(folder)
    })
}

impl Cleaner {
    fn new(
        engines: Arc<dyn Engines<Asking>>,
        has_room: HasRoom,
        own: Own,
        read: PathBuf,
        reports: Reports<Self>,
    ) -> Self {
        Self(Arc::new(Shared {
            engines,
            has_room,
            own,
            read,
            reports,
            ended: watch::Sender::new(0),
            held: Mutex::new(None),
            runtime: Handle::current(),
        }))
    }
}

impl Ready {
    /// Somebody with these words of their own begins to talk, or has just changed
    /// them.
    pub fn wake(&self, own: Vec<OwnWord>) {
        let Self { shared, count } = self.clone();
        self.shared.runtime.spawn(async move {
            let mut held = shared.hold().await;
            // The text that follows says so where it has to do without.
            shared.start(&mut held, count, &Cleanup::new(&own), Refusal::Silent);
        });
    }

    /// What was meant with `said`, or why that cannot be told in time.
    pub async fn clean(&self, said: &str, own: &[OwnWord]) -> Result<Cleaned, &'static str> {
        let Self { shared, count } = self;
        let mut ended = shared.ended.subscribe();
        let cleanup = Cleanup::new(own);
        let work = async {
            let mut held = shared.hold().await;
            if !shared.start(&mut held, *count, &cleanup, Refusal::Logged) {
                return Err(NOT_STARTED);
            }
            let mut asked = Asked {
                shared,
                held: &mut held,
            };
            let cleaned = cleanup.clean(said, &mut asked).await;
            if let Some(held) = &mut *held {
                held.used = Instant::now();
            }
            Ok(cleaned)
        };
        tokio::select! {
            biased;
            _ = ended.wait_for(|now| now != count) => Err(TURNED_OFF),
            done = timeout(limit(said), work) => {
                if done.is_err() {
                    let shared = Arc::clone(shared);
                    self.shared.runtime.spawn(async move { shared.too_late().await });
                }
                done.unwrap_or(Err(TOO_LATE))
            }
        }
    }
}

impl Shared {
    /// The engine, once nobody else is at it. One that was to go has exited.
    async fn hold(&self) -> MutexGuard<'_, Option<Held>> {
        let mut held = self.held.lock().await;
        let count = *self.ended.borrow();
        if held.as_ref().is_some_and(|held| held.of != count) {
            Self::let_go(&mut held).await;
        }
        held
    }

    async fn let_go(held: &mut Option<Held>) {
        if let Some(held) = held.take() {
            held.engine.ended().await;
        }
    }

    /// Has an engine there, unless it was ended since `count` or does not fit.
    fn start(
        self: &Arc<Self>,
        held: &mut Option<Held>,
        count: u64,
        cleanup: &Cleanup,
        refusal: Refusal,
    ) -> bool {
        if *self.ended.borrow() != count {
            return false;
        }
        let now = Instant::now();
        let keeps = cleanup.begins().map(str::to_owned);
        if let Some(held) = held {
            held.used = now;
            if held.keeps != keeps {
                held.keep(keeps);
            }
            return true;
        }
        let has_room = (self.has_room)();
        self.reports
            .note(has_room.is_err().then_some(SHORT_OF_MEMORY));
        if let Err(short) = has_room {
            if refusal == Refusal::Logged {
                log_line!("floti host: what is said is not improved: {short}");
            }
            return false;
        }
        if let Err(err) = keep_private(&self.read) {
            log_line!("floti host: the cleanup engine was not started: {err}");
            self.reports.note(Some(NO_FOLDER));
            return false;
        }
        let started = held.insert(Held {
            engine: self.engines.start(),
            of: count,
            loaded: false,
            keeps: Default::default(),
            last: 0,
            owes: false,
            silent: Some(now),
            used: now,
        });
        started.keep(keeps);
        tokio::spawn(end_when_idle(Arc::downgrade(self), now + IDLE));
        true
    }

    /// A text took too long. Nobody wants the rest of it, and an engine that is
    /// hung is ended.
    async fn too_late(&self) {
        let mut held = self.hold().await;
        let hung = |held: &Held| {
            held.silent
                .is_some_and(|since| since.elapsed() >= HUNG_AFTER)
        };
        if held.as_ref().is_some_and(hung) {
            log_line!("floti host: the cleanup engine says nothing any more, and was ended");
            Self::let_go(&mut held).await;
        } else if let Some(held) = &mut *held {
            held.stop();
        }
    }
}

/// Ends the engine once there was no text for [`IDLE`].
async fn end_when_idle(shared: Weak<Shared>, mut due: Instant) {
    loop {
        sleep_until(due).await;
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let mut held = shared.hold().await;
        let Some(now) = &*held else {
            return;
        };
        due = now.used + IDLE;
        if due <= Instant::now() {
            Shared::let_go(&mut held).await;
            return;
        }
    }
}

impl Held {
    /// Has it read these beginnings ahead. One it does not take now is read
    /// with the first text.
    fn keep(&mut self, begins: [String; 2]) {
        for begins in &begins {
            let _ = self.engine.send(ToEngine::Keep(begins.clone()));
        }
        self.keeps = begins;
    }

    /// Nobody waits for its last request any more.
    fn stop(&mut self) {
        if self.owes && self.engine.send(ToEngine::Stop(self.last)).is_ok() {
            self.owes = false;
        }
    }
}

/// The engine, asked by whoever holds it.
struct Asked<'a> {
    shared: &'a Shared,
    held: &'a mut Option<Held>,
}

impl Asked<'_> {
    async fn ask(&mut self, prompt: Prompt<'_>) -> Option<String> {
        let held = self.held.as_mut()?;
        held.stop();
        held.last += 1;
        let id = held.last;
        let mut frame = Some(ToEngine::Write(Request {
            id,
            begins: prompt.begins.to_owned(),
            text: prompt.text.to_owned(),
            ends: prompt.ends.to_owned(),
            most: prompt.most,
            stops: Vec::new(),
        }));
        held.silent.get_or_insert_with(Instant::now);
        loop {
            if let Some(waits) = frame.take() {
                frame = held.engine.send(waits).err();
                held.owes = frame.is_none();
            }
            let said = match held.engine.next(frame.is_some()).await {
                Next::Room => continue,
                Next::Said(said) => said,
                Next::Exited => break,
            };
            held.silent = Some(Instant::now());
            match said {
                FromEngine::Loaded => held.loaded = true,
                FromEngine::NotLoaded(why) => {
                    log_line!("floti host: the cleanup engine could not be used: {why}");
                    break;
                }
                FromEngine::Text { id: of, text } if of == id => {
                    held.owes = false;
                    held.silent = None;
                    return Some(text);
                }
                FromEngine::Failed { id: of, why } if of == id => {
                    log_line!("floti host: a text was not cleaned up: {why}");
                    held.owes = false;
                    held.silent = None;
                    return None;
                }
                // What nobody waited for.
                FromEngine::Text { .. } | FromEngine::Failed { .. } => {}
            }
        }
        let was_loaded = held.loaded;
        Shared::let_go(self.held).await;
        if !was_loaded {
            self.shared.reports.unloaded();
        }
        None
    }
}

impl Model for Asked<'_> {
    async fn go_on(&mut self, prompt: Prompt<'_>) -> Option<String> {
        self.ask(prompt).await
    }
}

#[cfg(test)]
mod tests;
