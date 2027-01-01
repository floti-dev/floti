//! Whether voice typing is on and how it stands: off, on its way, ready or
//! failed. It follows its setting: turned on, it downloads what is not here;
//! turned off, it stops that and ends the engine. When an engine could not load
//! the model it looks at the files, and downloads again what is damaged.
//!
//! Who has the files of the Floti before this one dictates with those until the
//! new are whole. Nobody notices the change: it waits until nobody talks, and
//! whoever begins to talk in that moment waits for it. Then what is no longer
//! of use goes, and the models are laid out for this computer, once.
//!
//! [`Inner::now`] is held for a moment only, never over work on the disk: a
//! connection waits for it when somebody begins to talk. Whoever works on the
//! files claims them with [`Now::working`] instead.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use super::earlier;
use super::engine::{Engines, Program};
use super::pieces::{Piece, SpeechFrom};
use super::samples::Recording;
use super::talks::{TURNED_OFF, Talks};
use crate::downloads::{Ended, Files, Means, Networks, PAUSES, STEPS, https};
use crate::platform::{downloads, held_files, links};
use crate::session::ClientId;
use crate::sha256::hex_digest;
use crate::update::network::Stop;
use floti_protocol::channel::Later;
use floti_protocol::channels::speech::{SoundEncoding, SpeechPart, SpeechStanding};

/// Where the pieces are, in the data folder.
pub const SPEECH_FOLDER: &str = "speech";

/// What the folders begin with that have the models laid out for this computer,
/// beside the pieces.
const PACKED: &str = "packed-";

const UNAVAILABLE: &str = "Speech dictation is not available on this computer.";

/// What whoever talked is told while the files are looked at.
const LOOKING: &str = "Speech dictation is checking its files. Try again in a moment.";

pub type Tell = Box<dyn Fn(&SpeechPart) + Send + Sync>;

/// Makes what starts an engine of these pieces.
type EnginesOf = Box<dyn Fn(&[Piece]) -> Arc<dyn Engines> + Send + Sync>;

/// Voice typing on this computer. Dropped, a download stops.
pub struct Speech(Arc<Inner>);

/// What it is made of.
struct Made {
    /// What it needs, or `None` where there is none for this kind of computer.
    pieces: Option<Vec<Piece>>,
    /// What the Floti before this one needed.
    earlier: Vec<Piece>,
    /// The data folder.
    data: PathBuf,
    engines: EnginesOf,
    networks: Networks,
    pauses: &'static [Duration],
    tell: Tell,
}

struct Inner {
    made: Made,
    files: Files,
    talks: Talks,
    now: Mutex<Now>,
    /// Told when `on` or `working` of [`Now`] changes.
    changed: Condvar,
}

/// The pieces that are all in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whole {
    Newest,
    Earlier,
}

struct Now {
    on: bool,
    standing: SpeechStanding,
    here: u64,
    /// Somebody works on the files, and whoever else wants to waits.
    working: bool,
    /// What there was to dictate with when somebody last looked.
    whole: Option<Whole>,
    /// The files were looked at since it was turned on, because an engine could
    /// not load the model. Another look would find nothing else.
    looked: bool,
    /// The models could not be laid out since the host started.
    unpacked: bool,
    /// What there is to know beside all this ([`SpeechPart::note`]).
    note: Option<String>,
    /// The work under way, or the last.
    stop: Arc<Stop>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the folder is called that has the models of these pieces laid out.
fn packed_name(pieces: &[Piece]) -> String {
    let hashes: Vec<&str> = pieces.iter().map(|piece| piece.sha256.as_str()).collect();
    let hash = hex_digest(hashes.join(" ").as_bytes());
    format!("{PACKED}{}", &hash[..12])
}

/// Whether a folder of this name was made for that, finished or not.
fn is_packed(name: &str) -> bool {
    name.strip_prefix(PACKED).is_some_and(|hash| {
        let hash = hash.strip_suffix(".new").unwrap_or(hash);
        hash.len() == 12 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

impl Speech {
    /// Off, telling every change to `tell`. Call it from inside a Tokio
    /// runtime.
    pub fn new(from: &SpeechFrom, data: &Path, tell: Tell) -> Self {
        let folder = data.join(SPEECH_FOLDER);
        let engines = move |pieces: &[Piece]| {
            let program = pieces.iter().find(|piece| piece.program);
            // Nothing starts it where there are none.
            let program = program.map_or_else(|| folder.clone(), |piece| folder.join(&piece.name));
            Arc::new(Program {
                program,
                model: folder.clone(),
                packed: folder.join(packed_name(pieces)),
            }) as Arc<dyn Engines>
        };
        Self::make(Made {
            pieces: from.pieces(),
            earlier: from.earlier(),
            data: data.to_path_buf(),
            engines: Box::new(engines),
            networks: https(),
            pauses: &PAUSES,
            tell,
        })
    }

    fn make(made: Made) -> Self {
        let files = Files::new(made.data.join(SPEECH_FOLDER), "voice typing");
        let pieces = made.pieces.as_deref();
        let here = pieces.map_or(0, |pieces| files.here(pieces));
        let whole = whole(&files, &made);
        let standing = match pieces {
            Some(_) => SpeechStanding::Off,
            None => SpeechStanding::Unavailable,
        };
        let engines = (made.engines)(match whole {
            Some(Whole::Earlier) => &made.earlier,
            _ => pieces.unwrap_or_default(),
        });
        Self(Arc::new_cyclic(|speech: &Weak<Inner>| {
            let speech = Weak::clone(speech);
            let unloaded = move || {
                if let Some(speech) = speech.upgrade() {
                    speech.look_at_files();
                }
            };
            Inner {
                made,
                files,
                talks: Talks::new(engines, Box::new(unloaded)),
                now: Mutex::new(Now {
                    on: false,
                    standing,
                    here,
                    working: false,
                    whole,
                    looked: false,
                    unpacked: false,
                    note: None,
                    stop: Arc::default(),
                }),
                changed: Condvar::new(),
            }
        }))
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
        match &now.standing {
            SpeechStanding::Ready => Ok(self.0.talks.start(client, encoding, recording)),
            SpeechStanding::Unavailable => Err(UNAVAILABLE.to_owned()),
            SpeechStanding::Off => Err("Speech dictation is off.".to_owned()),
            SpeechStanding::Downloading => {
                Err("Speech dictation is still being downloaded.".to_owned())
            }
            SpeechStanding::Failed { why } => Err(why.clone()),
        }
    }

    /// The texts begun with [`Self::start`].
    pub fn talks(&self) -> &Talks {
        &self.0.talks
    }

    /// How it stands now. Every change after it is told.
    pub fn state(&self) -> SpeechPart {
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
        match lock(&self.0.now).standing {
            SpeechStanding::Unavailable => Err(UNAVAILABLE.to_owned()),
            _ => Ok(()),
        }
    }

    /// Goes on with a download that failed, if one did.
    pub fn again(&self) {
        let mut now = lock(&self.0.now);
        let has_failed = matches!(now.standing, SpeechStanding::Failed { .. });
        if now.on && (has_failed || now.note.is_some()) {
            self.0.work_in_its_own_time(&mut now, false);
        }
    }

    /// Deletes what was downloaded, unless it is on, or is turned on while this
    /// waits. Blocks until the engine and the download have let go of it.
    pub fn remove(&self) -> Result<(), String> {
        let speech = &self.0;
        let Some(pieces) = speech.made.pieces.as_deref() else {
            return Ok(());
        };
        if lock(&speech.now).on {
            return Ok(());
        }
        let _ = speech.talks.gone().blocking_recv();
        if !speech.claim_while_off(None) {
            return Ok(());
        }
        let removed = speech
            .forget_packed(None)
            .and_then(|()| speech.files.remove(pieces))
            .and_then(|()| earlier::remove(&speech.made.data));
        speech.let_files_go();
        removed.map_err(|err| format!("What was downloaded could not be deleted: {err}."))
    }

    /// Deletes what an earlier Floti downloaded and this one does not use,
    /// while it is off: turned on, it does so once its own files are here.
    pub fn clear_earlier(&self) {
        let speech = Arc::clone(&self.0);
        std::thread::spawn(move || {
            let Some(pieces) = speech.made.pieces.as_deref() else {
                return;
            };
            if speech.claim_while_off(Some(Whole::Newest)) {
                speech.clear(pieces);
                speech.let_files_go();
            }
        });
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        lock(&self.0.now).stop.ask();
        self.0.talks.end(TURNED_OFF);
    }
}

/// What of `made` is all in place.
fn whole(files: &Files, made: &Made) -> Option<Whole> {
    let pieces = made.pieces.as_deref()?;
    if files.are_whole(pieces) {
        Some(Whole::Newest)
    } else if !made.earlier.is_empty() && files.are_whole(&made.earlier) {
        Some(Whole::Earlier)
    } else {
        None
    }
}

impl Inner {
    fn state(&self, now: &Now) -> SpeechPart {
        let pieces = self.made.pieces.iter().flatten();
        SpeechPart {
            standing: now.standing.clone(),
            bytes: pieces.map(|piece| piece.bytes).sum(),
            here: now.here,
            note: now.note.clone(),
        }
    }

    /// [`Self::now`], once `wait` is not so any more.
    fn wait_while(&self, mut wait: impl FnMut(&Now) -> bool) -> MutexGuard<'_, Now> {
        self.changed
            .wait_while(lock(&self.now), |now| wait(now))
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Claims the files for somebody who takes some away, all but those of
    /// `left`, unless it is on or is turned on meanwhile. Whoever turns it on
    /// from now on waits for that.
    fn claim_while_off(&self, left: Option<Whole>) -> bool {
        let mut now = self.wait_while(|now| now.working && !now.on);
        if now.on {
            return false;
        }
        now.working = true;
        now.whole = now.whole.filter(|whole| Some(*whole) == left);
        true
    }

    fn told(&self, now: &Now) {
        // With `now` held, so nothing older is told after something newer.
        (self.made.tell)(&self.state(now));
    }

    fn turn(self: &Arc<Self>, on: bool) {
        let mut now = lock(&self.now);
        if now.on == on || now.standing == SpeechStanding::Unavailable {
            return;
        }
        now.on = on;
        now.looked = false;
        self.changed.notify_all();
        if on {
            self.work_in_its_own_time(&mut now, false);
        } else {
            now.stop.ask();
            now.standing = SpeechStanding::Off;
            now.note = None;
            self.talks.end(TURNED_OFF);
            self.told(&now);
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
        self.work_in_its_own_time(&mut now, true);
    }

    /// Has the files as they are to be, on a thread of its own, which with
    /// `check` first looks whether what is here is damaged. Where there is
    /// something to dictate with it is ready meanwhile.
    fn work_in_its_own_time(self: &Arc<Self>, now: &mut Now, check: bool) {
        now.stop.ask();
        now.stop = Arc::default();
        now.note = None;
        now.standing = if now.whole.is_some() && !check {
            SpeechStanding::Ready
        } else {
            SpeechStanding::Downloading
        };
        self.told(now);
        let speech = Arc::clone(self);
        let stop = Arc::clone(&now.stop);
        std::thread::spawn(move || {
            if check {
                // An engine that is still ending holds its files.
                let _ = speech.talks.gone().blocking_recv();
            }
            speech.wait_while(|now| now.working).working = true;
            speech.work(&stop, check);
            speech.let_files_go();
        });
    }

    /// Sees how the files are after work on them, and lets the next one at them.
    fn let_files_go(&self) {
        let pieces = self.made.pieces.as_deref().unwrap_or_default();
        let (here, whole) = (self.files.here(pieces), whole(&self.files, &self.made));
        let mut now = lock(&self.now);
        now.whole = whole;
        now.working = false;
        self.changed.notify_all();
        if now.here != here {
            now.here = here;
            self.told(&now);
        }
    }

    /// Says how it stands with the files as they are, after something went
    /// wrong where there is a `why`.
    fn stands(&self, stop: &Stop, why: Option<String>) {
        let pieces = self.made.pieces.as_deref().unwrap_or_default();
        let (here, whole) = (self.files.here(pieces), whole(&self.files, &self.made));
        let mut now = lock(&self.now);
        now.here = here;
        now.whole = whole;
        // Turned off, or on again since: how it stands is no longer this
        // work's to say.
        if !stop.is_asked() {
            (now.standing, now.note) = match (whole, why) {
                (Some(_), why) => (SpeechStanding::Ready, why),
                (None, Some(why)) => (SpeechStanding::Failed { why }, None),
                (None, None) => (SpeechStanding::Downloading, None),
            };
        }
        self.told(&now);
    }

    fn work(&self, stop: &Stop, check: bool) {
        let pieces = self.made.pieces.as_deref().unwrap_or_default();
        let ended = self.bring(pieces, stop, check);
        if let Err(Ended::Failed(why)) = ended {
            log_line!("floti host: Speech dictation was not downloaded: {why}");
            self.stands(stop, Some(why));
            return;
        }
        if ended.is_ok() && !stop.is_asked() {
            self.clear(pieces);
            self.pack(pieces, stop);
        }
    }

    /// Has the newest pieces in place, and the engines made of them.
    fn bring(&self, pieces: &[Piece], stop: &Stop, check: bool) -> Result<(), Ended> {
        if stop.is_asked() {
            return Err(Ended::Stopped);
        }
        if check {
            // They are made of files that may be damaged, or are themselves.
            self.log_kept(self.forget_packed(None));
            self.files.check(pieces, stop)?;
            self.files.check(&self.made.earlier, stop)?;
        }
        let whole = whole(&self.files, &self.made);
        if check || lock(&self.now).whole != whole {
            self.stands(stop, None);
        }
        if whole == Some(Whole::Newest) {
            return Ok(());
        }
        self.fetch(pieces, stop)?;
        let paused = self.talks.pause().blocking_recv();
        if paused.is_err() || stop.is_asked() {
            self.talks.resume(None);
            return Err(Ended::Stopped);
        }
        self.log_kept(self.forget_packed(None));
        let put = self.files.put_in_place(pieces);
        let engines = put.is_ok().then(|| (self.made.engines)(pieces));
        self.talks.resume(engines);
        put?;
        self.stands(stop, None);
        Ok(())
    }

    fn fetch(&self, pieces: &[Piece], stop: &Stop) -> Result<(), Ended> {
        let step = pieces.iter().map(|piece| piece.bytes).sum::<u64>() / STEPS;
        let network = (self.made.networks)().map_err(Ended::Failed)?;
        self.files.fetch_all(
            pieces,
            &mut Means {
                network: network.as_ref(),
                disk: &downloads::Native,
                stop,
                again: &mut |tries| {
                    let pause = self.made.pauses.get(tries as usize - 1);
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

    /// Deletes what nothing uses beside the newest pieces.
    fn clear(&self, pieces: &[Piece]) {
        self.files.clear_old(pieces);
        self.log_kept(self.forget_packed(Some(&packed_name(pieces))));
        self.log_kept(earlier::remove(&self.made.data));
    }

    fn log_kept(&self, removed: io::Result<()>) {
        if let Err(err) = removed {
            log_line!("floti host: old files of voice typing could not be deleted: {err}");
        }
    }

    /// Deletes every folder that has the models laid out but `keep`. A link is
    /// unlinked and not followed.
    fn forget_packed(&self, keep: Option<&str>) -> io::Result<()> {
        let folder = self.files.folder();
        let entries = match std::fs::read_dir(folder) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        for entry in entries {
            let name = entry?.file_name();
            let is_old = |name: &str| is_packed(name) && Some(name) != keep;
            if let Some(name) = name.to_str().filter(|name| is_old(name)) {
                held_files::remove_tree(&links::Native, &folder.join(name))
                    .map_err(io::Error::other)?;
            }
        }
        Ok(())
    }

    /// Has the models laid out for this computer where they are not, which it
    /// does without if that fails.
    fn pack(&self, pieces: &[Piece], stop: &Stop) {
        if self.files.folder().join(packed_name(pieces)).is_dir() {
            return;
        }
        let packed = {
            // Whoever turns it off ends what was asked for before.
            let now = lock(&self.now);
            if stop.is_asked() || now.unpacked {
                return;
            }
            self.talks.pack()
        };
        if let Ok(Err(why)) = packed.blocking_recv() {
            lock(&self.now).unpacked = true;
            log_line!("floti host: the speech model was not laid out for this computer: {why}");
        }
    }
}

#[cfg(test)]
mod tests;
