//! Whether voice typing is on and how it stands: off, on its way, ready or
//! failed. It follows the `speech` setting: turned on, it downloads what is
//! not here; turned off, it stops that and ends the engine. When an engine
//! could not load the model it looks at the files, and downloads again what is
//! damaged.
//!
//! [`Inner::now`] is held for a moment only, never over work on the disk: a
//! connection waits for it when somebody begins to talk. Whoever works on the
//! files claims them with [`Now::working`] instead.

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use super::download::{Ended, Files, Means};
use super::engine::{Engines, Program, Running};
use super::pieces::Piece;
use super::talks::{TURNED_OFF, Talks};
use crate::platform::downloads;
use crate::session::ClientId;
use crate::update::network::{Https, Resume, Stop};
use floti_protocol::channel::Later;
use floti_protocol::channels::speech::{SoundEncoding, SpeechPart, SpeechStanding, SpeechState};

/// Where the pieces are, in the data folder.
pub const SPEECH_FOLDER: &str = "speech";

/// What a computer voice typing does not run on says.
const UNAVAILABLE: &str = "Speech dictation is not available on this computer.";

/// What whoever talked is told while the files are looked at.
const LOOKING: &str = "Speech dictation is checking its files. Try again in a moment.";

/// How long a download that gets nowhere waits before each further try.
const PAUSES: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(30),
];

/// How finely a download is told: in this many steps.
const STEPS: u64 = 200;

/// Makes the network, once there is something to download.
pub type Networks = Box<dyn Fn() -> Result<Box<dyn Resume>, String> + Send + Sync>;

type Tell = Box<dyn Fn(&SpeechState) + Send + Sync>;

/// Voice typing on this computer. Dropped, a download stops.
pub struct Speech(Arc<Inner>);

struct Inner {
    /// `None` where it does not run on this computer.
    pieces: Option<Vec<Piece>>,
    files: Files,
    talks: Talks,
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
    /// The download under way, or the last.
    stop: Arc<Stop>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What starts the engine where there is none to start.
struct NoEngine;

impl Engines for NoEngine {
    fn start(&self) -> Running {
        unreachable!("nobody talks where voice typing is not available")
    }
}

/// What looks at the files once an engine could not load the model.
fn unloaded(speech: Weak<Inner>) -> Box<dyn Fn() + Send> {
    Box::new(move || {
        if let Some(speech) = speech.upgrade() {
            speech.look_at_files();
        }
    })
}

impl Speech {
    /// Off, telling every change to `tell`. Call it from inside a Tokio
    /// runtime.
    pub fn new(pieces: Option<Vec<Piece>>, data: &Path, tell: Tell) -> Self {
        let networks: Networks =
            Box::new(|| Https::new().map(|network| Box::new(network) as Box<dyn Resume>));
        let program = pieces.iter().flatten().find(|piece| piece.program);
        let engines: Arc<dyn Engines> = match program {
            Some(piece) => Arc::new(Program {
                program: data.join(SPEECH_FOLDER).join(&piece.name),
            }),
            None => Arc::new(NoEngine),
        };
        Self::with(pieces, data, tell, networks, &PAUSES, engines)
    }

    fn with(
        pieces: Option<Vec<Piece>>,
        data: &Path,
        tell: Tell,
        networks: Networks,
        pauses: &'static [Duration],
        engines: Arc<dyn Engines>,
    ) -> Self {
        let files = Files::new(data.join(SPEECH_FOLDER));
        let here = pieces.as_deref().map_or(0, |pieces| files.here(pieces));
        let whole = pieces.as_deref().is_some_and(|all| files.are_whole(all));
        let standing = if pieces.is_some() {
            SpeechStanding::Off
        } else {
            SpeechStanding::Unavailable
        };
        Self(Arc::new_cyclic(|speech: &Weak<Inner>| Inner {
            pieces,
            files,
            talks: Talks::new(engines, unloaded(speech.clone())),
            networks,
            pauses,
            now: Mutex::new(Now {
                on: false,
                standing,
                here,
                working: false,
                whole,
                looked: false,
                stop: Arc::default(),
            }),
            changed: Condvar::new(),
            tell,
        }))
    }

    /// How it stands now. Every change after it is told.
    pub fn state(&self) -> SpeechState {
        self.0.state(&lock(&self.0.now))
    }

    /// What follows the setting: turns it on or off, and does nothing where it
    /// is so already. It holds no more than a weak hold of this.
    pub fn follow(&self) -> impl Fn(bool) + Send + Sync + use<> {
        let speech = Arc::downgrade(&self.0);
        move |on| {
            if let Some(speech) = speech.upgrade() {
                speech.turn(on);
            }
        }
    }

    /// Why it cannot be turned on here, if it cannot.
    pub fn available(&self) -> Result<(), String> {
        match self.0.pieces {
            Some(_) => Ok(()),
            None => Err(UNAVAILABLE.to_owned()),
        }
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
        let _ = speech.talks.gone().blocking_recv();
        let mut now = speech.wait_while(|now| now.working && !now.on);
        if now.on {
            return Ok(());
        }
        now.working = true;
        drop(now);
        let removed = speech.files.remove(pieces);
        let now = speech.let_files_go(pieces);
        speech.told(&now);
        removed.map_err(|err| format!("What was downloaded could not be deleted: {err}."))
    }

    /// Whether somebody can talk now, or why not.
    fn ready(now: &Now) -> Result<(), String> {
        match &now.standing {
            SpeechStanding::Ready => Ok(()),
            SpeechStanding::Unavailable => Err(UNAVAILABLE.to_owned()),
            SpeechStanding::Off => Err("Speech dictation is off.".to_owned()),
            SpeechStanding::Downloading => {
                Err("Speech dictation is still being downloaded.".to_owned())
            }
            SpeechStanding::Failed { why } => Err(why.clone()),
        }
    }

    /// Begins a text of `client`'s, whose sound comes in `encoding`.
    pub fn start(&self, client: ClientId, encoding: SoundEncoding) -> Result<Later<u64>, String> {
        // Held until the talk is begun: whoever turns it off meanwhile ends
        // that talk too.
        let now = lock(&self.0.now);
        Self::ready(&now)?;
        Ok(self.0.talks.start(client, encoding))
    }

    /// The texts begun with [`Self::start`].
    pub fn talks(&self) -> &Talks {
        &self.0.talks
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        lock(&self.0.now).stop.ask();
    }
}

impl Inner {
    fn state(&self, now: &Now) -> SpeechState {
        SpeechState {
            speech: SpeechPart {
                standing: now.standing.clone(),
                bytes: self.pieces.iter().flatten().map(|piece| piece.bytes).sum(),
                here: now.here,
                note: None,
            },
            cleanup: None,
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
        if now.on == on || self.pieces.is_none() {
            return;
        }
        now.on = on;
        now.looked = false;
        self.changed.notify_all();
        if !on {
            now.stop.ask();
            now.standing = SpeechStanding::Off;
            self.talks.end(TURNED_OFF);
            self.told(&now);
        } else if now.whole && !now.working {
            now.standing = SpeechStanding::Ready;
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
        self.talks.end(LOOKING);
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
        let _ = self.talks.gone().blocking_recv();
        self.wait_while(|now| now.working).working = true;
        let pieces = self.pieces.as_deref().unwrap_or_default();
        let checked = if check {
            self.files.check(pieces, stop)
        } else {
            Ok(())
        };
        let ended = checked.and_then(|()| self.complete(pieces, stop));
        if let Err(Ended::Failed(why)) = &ended {
            log_line!("floti host: voice typing was not downloaded: {why}");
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
