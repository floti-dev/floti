//! Whether voice typing is on and how it stands: off, on its way, ready or
//! failed. It follows the `speech` setting: turned on, it downloads what is
//! not here; turned off, it stops that and ends the engine.

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channel::Later;
use floti_protocol::channels::speech::{SpeechPart, SpeechStanding, SpeechState};
use tokio::sync::oneshot;

use super::download::{Ended, Files, Means};
use super::engine::{Engines, Program, Running};
use super::pieces::Piece;
use super::talks::Talks;
use crate::platform::downloads;
use crate::session::ClientId;
use crate::update::network::{Https, Resume, Stop};

/// Where the pieces are, in the data folder.
pub const SPEECH_FOLDER: &str = "speech";

/// What a computer voice typing does not run on says.
const UNAVAILABLE: &str = "Voice typing is not available on this computer.";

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
    /// A download has the files: the next one, and deleting them, wait for it.
    working: bool,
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

impl Speech {
    /// Off, telling every change to `tell`. Call it from inside a Tokio
    /// runtime.
    pub fn new(pieces: Option<Vec<Piece>>, data: &Path, tell: Tell) -> Self {
        let networks: Networks =
            Box::new(|| Https::new().map(|network| Box::new(network) as Box<dyn Resume>));
        Self::with(pieces, data, tell, networks, &PAUSES)
    }

    fn with(
        pieces: Option<Vec<Piece>>,
        data: &Path,
        tell: Tell,
        networks: Networks,
        pauses: &'static [Duration],
    ) -> Self {
        let folder = data.join(SPEECH_FOLDER);
        let program = pieces.iter().flatten().find(|piece| piece.program);
        let engines: Arc<dyn Engines> = match program {
            Some(piece) => Arc::new(Program {
                program: folder.join(&piece.name),
            }),
            None => Arc::new(NoEngine),
        };
        let files = Files::new(folder);
        let here = pieces.as_deref().map_or(0, |pieces| files.here(pieces));
        let standing = if pieces.is_some() {
            SpeechStanding::Off
        } else {
            SpeechStanding::Unavailable
        };
        Self(Arc::new(Inner {
            pieces,
            files,
            talks: Talks::new(engines),
            networks,
            pauses,
            now: Mutex::new(Now {
                on: false,
                standing,
                here,
                working: false,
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
            self.0.begin(&mut now);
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
        let _ = speech.talks.end().blocking_recv();
        let mut now = speech.wait_while(|now| now.working && !now.on);
        if now.on {
            return Ok(());
        }
        let removed = speech.files.remove();
        now.here = speech.files.here(pieces);
        speech.told(&now);
        removed.map_err(|err| format!("What was downloaded could not be deleted: {err}."))
    }

    /// Whether somebody can talk now, or why not.
    fn ready(&self) -> Result<(), String> {
        match &lock(&self.0.now).standing {
            SpeechStanding::Ready => Ok(()),
            SpeechStanding::Unavailable => Err(UNAVAILABLE.to_owned()),
            SpeechStanding::Off => Err("Voice typing is off.".to_owned()),
            SpeechStanding::Downloading => {
                Err("Voice typing is still being downloaded.".to_owned())
            }
            SpeechStanding::Failed { why } => Err(why.clone()),
        }
    }

    /// Begins a text of `client`'s.
    pub fn start(&self, client: ClientId) -> Result<Later<u64>, String> {
        self.ready()?;
        Ok(self.0.talks.start(client))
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
        if now.on == on {
            return;
        }
        now.on = on;
        self.changed.notify_all();
        if on {
            self.begin(&mut now);
        } else if self.pieces.is_some() {
            now.stop.ask();
            now.standing = SpeechStanding::Off;
            self.told(&now);
            // Whoever needs it gone waits for that itself.
            let _: oneshot::Receiver<()> = self.talks.end();
        }
    }

    /// Ready, when everything is here; else the rest is downloaded, on a
    /// thread of its own.
    fn begin(self: &Arc<Self>, now: &mut Now) {
        let Some(pieces) = &self.pieces else {
            return;
        };
        now.here = self.files.here(pieces);
        if self.files.are_whole(pieces) {
            now.standing = SpeechStanding::Ready;
        } else {
            now.standing = SpeechStanding::Downloading;
            now.stop = Arc::default();
            let speech = Arc::clone(self);
            let stop = Arc::clone(&now.stop);
            std::thread::spawn(move || speech.download(&stop));
        }
        self.told(now);
    }

    fn download(&self, stop: &Stop) {
        self.wait_while(|now| now.working).working = true;
        let pieces = self.pieces.as_deref().unwrap_or_default();
        let step = pieces.iter().map(|piece| piece.bytes).sum::<u64>() / STEPS;
        let ended = (self.networks)()
            .map_err(Ended::Failed)
            .and_then(|network| {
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
                            if !stop.is_asked() && here >= now.here + step {
                                now.here = here;
                                self.told(&now);
                            }
                        },
                    },
                )
            });
        let mut now = lock(&self.now);
        now.working = false;
        self.changed.notify_all();
        now.here = self.files.here(pieces);
        // Turned off, or on again since: how it stands is no longer this
        // download's to say.
        if stop.is_asked() {
            return self.told(&now);
        }
        now.standing = match ended {
            Ok(()) => SpeechStanding::Ready,
            Err(Ended::Stopped) => return,
            Err(Ended::Failed(why)) => {
                log_line!("floti host: voice typing was not downloaded: {why}");
                SpeechStanding::Failed { why }
            }
        };
        self.told(&now);
    }
}

#[cfg(test)]
mod tests;
