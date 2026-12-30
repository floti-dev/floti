//! Whether a part of voice typing is on and how it stands: off, on its way,
//! ready or failed. There are two, [`Speech`] and
//! [`Cleaning`](super::cleanup::Cleaning). Each follows its setting: turned on,
//! it downloads what is not here; turned off, it stops that and ends the
//! engine. When an engine could not load the model it looks at the files, and
//! downloads again what is damaged.
//!
//! [`Inner::now`] is held for a moment only, never over work on the disk: a
//! connection waits for it when somebody begins to talk. Whoever works on the
//! files claims them with [`Now::working`] instead.

use std::io;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use super::download::{Ended, Files, Means};
use super::engine::{Engines, Program};
use super::pieces::Piece;
use super::samples::Recording;
use super::talks::{TURNED_OFF, Talks};
use crate::platform::downloads;
use crate::session::ClientId;
use crate::update::network::{Https, Resume, Stop};
use floti_protocol::channel::Later;
use floti_protocol::channels::speech::{SoundEncoding, SpeechPart, SpeechStanding};
use tokio::sync::oneshot;

/// Where the pieces are, in the data folder.
pub const SPEECH_FOLDER: &str = "speech";

/// What a computer a part does not run on says, where it knows no more.
fn unavailable<U: Uses>(now: &Now) -> String {
    let why = now.note.clone();
    why.unwrap_or_else(|| format!("{} is not available on this computer.", U::PART))
}

/// What whoever talked is told while the files are looked at.
const LOOKING: &str = "Speech dictation is checking its files. Try again in a moment.";

/// How long a download that gets nowhere waits before each further try.
pub const PAUSES: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(30),
];

/// How finely a download is told: in this many steps.
const STEPS: u64 = 200;

/// Makes the network, once there is something to download.
pub type Networks = Box<dyn Fn() -> Result<Box<dyn Resume>, String> + Send + Sync>;

pub type Tell = Box<dyn Fn(&SpeechPart) + Send + Sync>;

/// What uses the files once they are here, with an engine of its own.
pub trait Uses: Send + Sync + 'static {
    /// What the part is called, at the start of a sentence.
    const PART: &'static str;

    /// Ends the engine, telling whoever waits for it, or asks next, `why`.
    fn end(&self, why: &'static str);

    /// Answers once every engine that was ended has exited.
    fn gone(&self) -> oneshot::Receiver<()>;

    /// What keeps the engine from working at this moment, with the files here.
    fn hindrance(&self) -> Option<&'static str> {
        None
    }

    /// Gets the engine going for the first time, with the files here and before
    /// anybody is told so. Blocks, until it is ended or is ready as it can be.
    fn prepare(&self, _stop: &Stop) {}

    /// Deletes what the engine itself wrote in the folder of the files.
    fn forget(&self) -> io::Result<()> {
        Ok(())
    }
}

impl Uses for Talks {
    const PART: &'static str = "Speech dictation";

    fn end(&self, why: &'static str) {
        Talks::end(self, why);
    }

    fn gone(&self) -> oneshot::Receiver<()> {
        Talks::gone(self)
    }
}

/// A part of voice typing on this computer. Dropped, a download stops.
pub struct Part<U: Uses>(Arc<Inner<U>>);

/// Writing down what is said.
pub type Speech = Part<Talks>;

/// What a part is made of.
pub struct Made {
    /// What it needs, or `None` where there is none for this kind of computer.
    pub pieces: Option<Vec<Piece>>,
    /// Why this computer cannot run it though there are pieces for its kind.
    /// Nothing is downloaded then, and what is there can be removed.
    pub unfit: Option<&'static str>,
    /// Where they go.
    pub files: Files,
    pub networks: Networks,
    pub pauses: &'static [Duration],
    pub tell: Tell,
}

struct Inner<U> {
    /// `None` where there is none for this kind of computer.
    pieces: Option<Vec<Piece>>,
    files: Files,
    uses: U,
    networks: Networks,
    pauses: &'static [Duration],
    now: Mutex<Now>,
    /// Told when `on` or `working` of [`Now`] changes.
    changed: Condvar,
    /// Called with `now` held, so nothing older is told after something newer.
    tell: Tell,
}

struct Now {
    on: bool,
    standing: SpeechStanding,
    here: u64,
    /// Somebody works on the files, and whoever else wants to waits.
    working: bool,
    /// Every piece was in place when somebody last worked on them.
    whole: bool,
    /// The files were looked at since it was turned on, because an engine could
    /// not load the model. Another look would find nothing else.
    looked: bool,
    /// What there is to know beside all this ([`SpeechPart::note`]).
    note: Option<String>,
    /// The download under way, or the last.
    stop: Arc<Stop>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a part's engine has to say of itself, from wherever it is held.
pub struct Reports<U>(Weak<Inner<U>>);

impl<U: Uses> Reports<U> {
    /// It ended before it had loaded the model: the files are looked at.
    pub fn unloaded(&self) {
        if let Some(part) = self.0.upgrade() {
            part.look_at_files();
        }
    }

    /// What there is to know now ([`SpeechPart::note`]).
    pub fn note(&self, note: Option<&str>) {
        let Some(part) = self.0.upgrade() else {
            return;
        };
        let mut now = lock(&part.now);
        if now.on && now.note.as_deref() != note {
            now.note = note.map(str::to_owned);
            part.told(&now);
        }
    }
}

/// What a loaded language model of so many bytes takes, with room to work.
pub const fn takes(model: u64) -> u64 {
    model / 5 * 7
}

/// What a loaded speech model of so many bytes takes at most: 1.5 GB was
/// measured for the published one.
const fn speech_takes(model: u64) -> u64 {
    model / 9 * 20
}

/// The network a host downloads from.
pub fn https() -> Networks {
    Box::new(|| Https::new().map(|network| Box::new(network) as Box<dyn Resume>))
}

/// Finds the program among the pieces, and says where it is in `folder`.
/// Nothing starts it where there are none.
pub fn program_in(folder: &Path, pieces: Option<&[Piece]>) -> std::path::PathBuf {
    let program = pieces.into_iter().flatten().find(|piece| piece.program);
    program.map_or_else(|| folder.into(), |piece| folder.join(&piece.name))
}

impl Speech {
    /// Off, telling every change to `tell`. Call it from inside a Tokio
    /// runtime.
    pub fn new(pieces: Option<Vec<Piece>>, data: &Path, tell: Tell) -> Self {
        let folder = data.join(SPEECH_FOLDER);
        let engines = Program {
            program: program_in(&folder, pieces.as_deref()),
            given: vec![folder],
        };
        Self::with(pieces, data, tell, https(), &PAUSES, Arc::new(engines))
    }

    fn with(
        pieces: Option<Vec<Piece>>,
        data: &Path,
        tell: Tell,
        networks: Networks,
        pauses: &'static [Duration],
        engines: Arc<dyn Engines>,
    ) -> Self {
        let made = Made {
            pieces,
            files: Files::new(data.join(SPEECH_FOLDER)),
            networks,
            pauses,
            unfit: None,
            tell,
        };
        Self::make(made, |reports| {
            Talks::new(engines, Box::new(move || reports.unloaded()))
        })
    }

    /// Begins a text of `client`'s, whose sound comes in `encoding` and is
    /// copied to `recording`, if there is one.
    pub fn start(
        &self,
        client: ClientId,
        encoding: SoundEncoding,
        recording: Option<Recording>,
    ) -> Result<Later<u64>, String> {
        // Held until the talk is begun: whoever turns it off meanwhile ends
        // that talk too.
        let now = lock(&self.0.now);
        self.0.ready(&now)?;
        Ok(self.0.uses.start(client, encoding, recording))
    }

    /// How much memory its engine is still to take, whenever that is asked:
    /// none once the model is loaded.
    pub fn still_takes(&self) -> impl Fn() -> u64 + Send + Sync + use<> {
        let model = self.0.pieces.iter().flatten();
        let model = model
            .filter(|piece| !piece.program)
            .map(|piece| piece.bytes);
        let (all, loaded) = (speech_takes(model.sum()), self.0.uses.loaded());
        move || {
            if loaded.load(Ordering::Relaxed) {
                0
            } else {
                all
            }
        }
    }

    /// The texts begun with [`Self::start`].
    pub fn talks(&self) -> &Talks {
        &self.0.uses
    }
}

impl<U: Uses> Part<U> {
    /// Off, with what `uses` makes for it.
    pub fn make(made: Made, uses: impl FnOnce(Reports<U>) -> U) -> Self {
        let Made {
            pieces,
            files,
            networks,
            pauses,
            unfit,
            tell,
        } = made;
        let here = pieces.as_deref().map_or(0, |pieces| files.here(pieces));
        let whole = pieces.as_deref().is_some_and(|all| files.are_whole(all));
        let standing = if pieces.is_some() && unfit.is_none() {
            SpeechStanding::Off
        } else {
            SpeechStanding::Unavailable
        };
        Self(Arc::new_cyclic(|part| Inner {
            pieces,
            files,
            uses: uses(Reports(Weak::clone(part))),
            networks,
            pauses,
            now: Mutex::new(Now {
                on: false,
                standing,
                here,
                working: false,
                whole,
                looked: false,
                note: unfit.map(str::to_owned),
                stop: Arc::default(),
            }),
            changed: Condvar::new(),
            tell,
        }))
    }

    /// How it stands now. Every change after it is told.
    pub fn state(&self) -> SpeechPart {
        self.0.state(&lock(&self.0.now))
    }

    /// What follows the setting: turns it on or off, and does nothing where it
    /// is so already. It holds no more than a weak hold of this.
    pub fn follow(&self) -> impl Fn(bool) + Send + Sync + use<U> {
        let speech = Arc::downgrade(&self.0);
        move |on| {
            if let Some(speech) = speech.upgrade() {
                speech.turn(on);
            }
        }
    }

    /// Why it cannot be turned on here, if it cannot.
    pub fn available(&self) -> Result<(), String> {
        let now = lock(&self.0.now);
        match now.standing {
            SpeechStanding::Unavailable => Err(unavailable::<U>(&now)),
            _ => Ok(()),
        }
    }

    /// What `with` makes of what uses the files, while they are ready to be
    /// used: it is not turned off meanwhile.
    pub fn in_use<T>(&self, with: impl FnOnce(&U) -> T) -> Option<T> {
        let now = lock(&self.0.now);
        self.0.ready(&now).is_ok().then(|| with(&self.0.uses))
    }

    /// Goes on with a download that failed, if one did.
    pub fn again(&self) {
        let mut now = lock(&self.0.now);
        if now.on && matches!(now.standing, SpeechStanding::Failed { .. }) {
            self.0.download_in_its_own_time(&mut now, false);
        }
    }

    /// Deletes what was downloaded, unless it is on, or is turned on while this
    /// waits. Blocks until the engine and the download have let go of it.
    pub fn remove(&self) -> Result<(), String> {
        let speech = &self.0;
        let Some(pieces) = speech.pieces.as_deref() else {
            return Ok(());
        };
        if lock(&speech.now).on {
            return Ok(());
        }
        let _ = speech.uses.gone().blocking_recv();
        let mut now = speech.wait_while(|now| now.working && !now.on);
        if now.on {
            return Ok(());
        }
        now.working = true;
        drop(now);
        let removed = speech
            .files
            .remove(pieces)
            .and_then(|()| speech.uses.forget());
        let now = speech.let_files_go(pieces);
        speech.told(&now);
        removed.map_err(|err| format!("What was downloaded could not be deleted: {err}."))
    }
}

impl<U: Uses> Drop for Part<U> {
    fn drop(&mut self) {
        lock(&self.0.now).stop.ask();
    }
}

impl<U: Uses> Inner<U> {
    fn state(&self, now: &Now) -> SpeechPart {
        // Nothing is to be downloaded where it cannot run.
        let pieces = match now.standing {
            SpeechStanding::Unavailable => None,
            _ => self.pieces.as_deref(),
        };
        SpeechPart {
            standing: now.standing.clone(),
            bytes: pieces.into_iter().flatten().map(|piece| piece.bytes).sum(),
            here: now.here,
            note: now.note.clone(),
        }
    }

    /// Whether it can be used now, or why not.
    fn ready(&self, now: &Now) -> Result<(), String> {
        let part = U::PART;
        match &now.standing {
            SpeechStanding::Ready => Ok(()),
            SpeechStanding::Unavailable => Err(unavailable::<U>(now)),
            SpeechStanding::Off => Err(format!("{part} is off.")),
            SpeechStanding::Downloading => Err(format!("{part} is still being downloaded.")),
            SpeechStanding::Failed { why } => Err(why.clone()),
        }
    }

    /// [`Self::now`], once `wait` is not so any more.
    fn wait_while(&self, mut wait: impl FnMut(&Now) -> bool) -> MutexGuard<'_, Now> {
        self.changed
            .wait_while(lock(&self.now), |now| wait(now))
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn told(&self, now: &Now) {
        (self.tell)(&self.state(now));
    }

    fn turn(self: &Arc<Self>, on: bool) {
        let mut now = lock(&self.now);
        if now.on == on || now.standing == SpeechStanding::Unavailable {
            return;
        }
        now.on = on;
        now.looked = false;
        self.changed.notify_all();
        if !on {
            now.stop.ask();
            now.standing = SpeechStanding::Off;
            now.note = None;
            self.uses.end(TURNED_OFF);
            self.told(&now);
        } else if now.whole && !now.working {
            now.standing = SpeechStanding::Ready;
            now.note = self.uses.hindrance().map(str::to_owned);
            self.told(&now);
        } else {
            self.download_in_its_own_time(&mut now, false);
        }
    }

    /// Looks at the files because an engine could not load the model, once
    /// until it is turned off and on again.
    fn look_at_files(self: &Arc<Self>) {
        let mut now = lock(&self.now);
        if now.standing != SpeechStanding::Ready || now.looked {
            return;
        }
        now.looked = true;
        // Whoever began to talk since has an engine that would hold the files.
        self.uses.end(LOOKING);
        self.download_in_its_own_time(&mut now, true);
    }

    /// Downloads what is not here, on a thread of its own, which with `check`
    /// first looks whether what is here is damaged.
    fn download_in_its_own_time(self: &Arc<Self>, now: &mut Now, check: bool) {
        now.standing = SpeechStanding::Downloading;
        now.stop = Arc::default();
        self.told(now);
        let speech = Arc::clone(self);
        let stop = Arc::clone(&now.stop);
        std::thread::spawn(move || speech.download(&stop, check));
    }

    /// Sees how the files are after work on them, and lets the next one at them.
    fn let_files_go(&self, pieces: &[Piece]) -> MutexGuard<'_, Now> {
        let here = self.files.here(pieces);
        let whole = self.files.are_whole(pieces);
        let mut now = lock(&self.now);
        now.here = here;
        now.whole = whole;
        now.working = false;
        self.changed.notify_all();
        now
    }

    fn download(&self, stop: &Stop, check: bool) {
        // An engine that is still ending holds its files.
        let _ = self.uses.gone().blocking_recv();
        self.wait_while(|now| now.working).working = true;
        let pieces = self.pieces.as_deref().unwrap_or_default();
        let checked = if check {
            self.files.check(pieces, stop)
        } else {
            Ok(())
        };
        let ended = checked.and_then(|()| self.complete(pieces, stop));
        if let Err(Ended::Failed(why)) = &ended {
            log_line!("floti host: {} was not downloaded: {why}", U::PART);
        }
        if ended.is_ok() {
            lock(&self.now).here = self.files.here(pieces);
            self.uses.prepare(stop);
        }

        let mut now = self.let_files_go(pieces);
        // Turned off, or on again since: how it stands is no longer this
        // download's to say.
        if !stop.is_asked() {
            now.standing = match ended {
                Ok(()) => SpeechStanding::Ready,
                Err(Ended::Stopped) => return,
                Err(Ended::Failed(why)) => SpeechStanding::Failed { why },
            };
        }
        self.told(&now);
    }

    fn complete(&self, pieces: &[Piece], stop: &Stop) -> Result<(), Ended> {
        if self.files.are_whole(pieces) {
            return Ok(());
        }
        let step = pieces.iter().map(|piece| piece.bytes).sum::<u64>() / STEPS;
        let network = (self.networks)().map_err(Ended::Failed)?;
        self.files.complete(
            pieces,
            &mut Means {
                network: network.as_ref(),
                disk: &downloads::Native,
                stop,
                again: &mut |tries| {
                    let pause = self.pauses.get(tries as usize - 1);
                    pause.is_some_and(|pause| !stop.is_asked_within(*pause))
                },
                came: &mut |here| {
                    let mut now = lock(&self.now);
                    // Fewer than before when a damaged file comes again.
                    if !stop.is_asked() && here.abs_diff(now.here) >= step {
                        now.here = here;
                        self.told(&now);
                    }
                },
            },
        )
    }
}

#[cfg(test)]
mod tests;
