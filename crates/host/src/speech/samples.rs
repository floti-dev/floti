//! Dictations kept as samples, for a user who wants to measure Speech dictation
//! on what they really say. This is the one place that keeps any of it.
//!
//! It is done only while there is a folder [`SAMPLES_FOLDER`] in the data
//! folder, which the user makes by hand. The host never makes it, deletes
//! nothing in it and sends nothing of it anywhere. Whether it is there is asked
//! once as a dictation begins: without it no sound is copied.
//!
//! A dictation leaves two files, the user's alone: its sound as the engine got
//! it, and then what became of it. So one with a `.json` is whole. Writing them
//! is started as the answer is handed back, on a thread of its own, and nobody
//! waits for it. So a dictation finished just as its client goes may still be
//! kept.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fmt, io};

use floti_protocol::channels::speech::SoundEncoding;
use floti_speech_engine::Form;
use floti_speech_text::OwnWord;
use serde::Serialize;
use tokio::task::JoinHandle;

use super::pieces::Piece;
use crate::agent_config::time::iso;
use crate::platform::private_files::{self, PrivateFiles};
use crate::session::ClientId;
use crate::version::FLOTI_VERSION;

/// The folder that has dictations kept, in the data folder.
pub const SAMPLES_FOLDER: &str = "speech-samples";

/// Once the folder holds this much nothing more is kept.
const MOST: u64 = 5_000_000_000;

/// The bytes of one sample of [`Form::SPEECH`].
const SAMPLE_BYTES: u32 = 2;

const BYTES_A_SECOND: u32 = Form::SPEECH.rate * SAMPLE_BYTES;

/// The sound of a dictation that is to be kept.
pub struct Recording {
    begun: SystemTime,
    encoding: SoundEncoding,
    /// As the engine gets it.
    sound: Vec<u8>,
}

impl Recording {
    pub(super) fn hears(&mut self, sound: &[u8]) {
        self.sound.extend_from_slice(sound);
    }
}

/// The sound itself is never printed.
impl fmt::Debug for Recording {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Recording({} bytes)", self.sound.len())
    }
}

/// What the cleanup did with a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Improved {
    /// Whether the engine was asked to mark its words.
    pub asked: bool,
    /// Why what came of that was turned down. Nothing is, so this is `None`; it
    /// is here for whoever reads samples of every Floti.
    pub turned_down: Option<&'static str>,
    /// Why there are no marks, where nothing came of asking or nobody was asked.
    pub left_alone: Option<&'static str>,
}

/// How long each part took.
#[derive(Debug, Clone, Copy)]
pub struct Took {
    /// The engine, from when all was said.
    pub speech: Duration,
    /// The rules, the user's own words and the names, with reading them.
    pub rules: Duration,
    pub cleanup: Duration,
}

/// A dictation that was answered. It has no `Debug`: it is what was said.
pub struct Sample {
    pub id: u64,
    pub recording: Recording,
    /// What the engine wrote.
    pub said: String,
    /// That after the rules, the user's own words and the names.
    pub heard: String,
    /// What was answered.
    pub text: String,
    pub improved: Improved,
    pub took: Took,
    pub words: Vec<OwnWord>,
    pub names: Vec<String>,
}

/// A sample's `.json`.
#[derive(Serialize)]
struct Told<'a> {
    version: u32,
    begun: &'a str,
    seconds: f64,
    encoding: SoundEncoding,
    said: &'a str,
    heard: &'a str,
    text: &'a str,
    improved: Improved,
    took: TookMs,
    words: Vec<Word<'a>>,
    names: &'a [String],
    versions: &'a Versions,
}

/// In milliseconds.
#[derive(Serialize)]
struct TookMs {
    speech: u128,
    rules: u128,
    cleanup: u128,
}

#[derive(Serialize)]
struct Word<'a> {
    word: &'a str,
    heard: &'a [String],
    what: Option<&'a str>,
}

impl<'a> From<&'a OwnWord> for Word<'a> {
    fn from(own: &'a OwnWord) -> Self {
        Self {
            word: &own.word,
            heard: &own.heard,
            what: own.what.as_deref(),
        }
    }
}

#[derive(Serialize)]
struct Versions {
    floti: &'static str,
    /// Where the engine and its model came from, which names their versions.
    speech: Vec<String>,
    /// The same for a cleanup with files of its own, which this has none of.
    cleanup: Vec<String>,
}

impl Sample {
    fn is_empty(&self) -> bool {
        self.recording.sound.is_empty() || self.said.trim().is_empty()
    }

    fn json(&self, begun: &str, versions: &Versions) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec_pretty(&Told {
            version: 1,
            begun,
            seconds: self.recording.sound.len() as f64 / f64::from(BYTES_A_SECOND),
            encoding: self.recording.encoding,
            said: &self.said,
            heard: &self.heard,
            text: &self.text,
            improved: self.improved,
            took: TookMs {
                speech: self.took.speech.as_millis(),
                rules: self.took.rules.as_millis(),
                cleanup: self.took.cleanup.as_millis(),
            },
            words: self.words.iter().map(Word::from).collect(),
            names: &self.names,
            versions,
        })
    }
}

/// `sound`, which is [`Form::SPEECH`], as a wav file.
fn wav(sound: &[u8]) -> Vec<u8> {
    // Half a sample at the end is none.
    let sound = &sound[..sound.len() / SAMPLE_BYTES as usize * SAMPLE_BYTES as usize];
    let bytes = u32::try_from(sound.len()).expect("ten minutes of sound at most");
    let mut file = Vec::with_capacity(44 + sound.len());
    file.extend(b"RIFF");
    file.extend((36 + bytes).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    // Samples as they are, not packed.
    file.extend(1_u16.to_le_bytes());
    file.extend(u16::from(Form::SPEECH.channels).to_le_bytes());
    file.extend(Form::SPEECH.rate.to_le_bytes());
    file.extend(BYTES_A_SECOND.to_le_bytes());
    file.extend((SAMPLE_BYTES as u16).to_le_bytes());
    file.extend((SAMPLE_BYTES as u16 * 8).to_le_bytes());
    file.extend(b"data");
    file.extend(bytes.to_le_bytes());
    file.extend(sound);
    file
}

/// How much the files in `folder` take.
pub(crate) fn size_of(folder: &Path) -> io::Result<u64> {
    let mut bytes = 0;
    for file in std::fs::read_dir(folder)? {
        // One that went meanwhile takes nothing.
        bytes += file?.metadata().map_or(0, |found| found.len());
    }
    Ok(bytes)
}

type SizeOf = Box<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;

/// Keeps dictations while the folder for them is there.
pub struct Samples {
    folder: PathBuf,
    versions: Versions,
    files: Box<dyn PrivateFiles + Send + Sync>,
    size_of: SizeOf,
    /// Whether it was logged that the folder is full. Held while files are
    /// written, so one dictation is written at a time.
    is_full: Mutex<bool>,
    /// The dictations with a [`Recording`] that nobody threw away, and whether
    /// each was finished. One can still be thrown away while its text is cleaned
    /// up.
    wanted: Mutex<HashMap<(ClientId, u64), bool>>,
}

/// A dictation that is being answered. However that ends, it is not looked for
/// any more once this is dropped.
pub struct Finishing {
    samples: Arc<Samples>,
    client: ClientId,
    id: u64,
}

impl Finishing {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Keeps it, unless it was thrown away meanwhile. Nobody waits for that.
    pub fn keep(self, sample: Sample) {
        let was_wanted = self.samples.wanted().remove(&(self.client, self.id));
        if was_wanted.is_some() {
            drop(self.samples.keep(sample));
        }
    }
}

impl Drop for Finishing {
    fn drop(&mut self) {
        self.samples.cancel(self.client, self.id);
    }
}

impl Samples {
    /// `speech` is what it is made of here.
    pub fn new(data: &Path, speech: Option<Vec<Piece>>) -> Self {
        let speech = speech.into_iter().flatten();
        Self {
            folder: data.join(SAMPLES_FOLDER),
            versions: Versions {
                floti: FLOTI_VERSION,
                speech: speech.map(|piece| piece.url.into()).collect(),
                cleanup: Vec::new(),
            },
            files: Box::new(private_files::Native),
            size_of: Box::new(size_of),
            is_full: Mutex::default(),
            wanted: Mutex::default(),
        }
    }

    /// What is to hold the sound of a dictation that begins now, or `None` where
    /// it is not to be kept.
    pub fn recording(&self, encoding: SoundEncoding) -> Option<Recording> {
        self.folder.is_dir().then(|| Recording {
            begun: SystemTime::now(),
            encoding,
            sound: Vec::new(),
        })
    }

    fn wanted(&self) -> MutexGuard<'_, HashMap<(ClientId, u64), bool>> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A dictation with a [`Recording`] has this id. Those `client` began before
    /// it and did not finish are thrown away.
    pub fn begun(&self, client: ClientId, id: u64) {
        let mut wanted = self.wanted();
        wanted.retain(|(whose, older), finished| *whose != client || *older > id || *finished);
        wanted.insert((client, id), false);
    }

    /// A dictation is finished. `None` for one that is not to be kept, or was
    /// finished before.
    pub fn finishing(self: &Arc<Self>, client: ClientId, id: u64) -> Option<Finishing> {
        let mut wanted = self.wanted();
        let finished = wanted.get_mut(&(client, id))?;
        let was_finished = std::mem::replace(finished, true);
        (!was_finished).then(|| Finishing {
            samples: Arc::clone(self),
            client,
            id,
        })
    }

    pub fn cancel(&self, client: ClientId, id: u64) {
        self.wanted().remove(&(client, id));
    }

    /// Whatever `client` said is not wanted any more.
    pub fn left(&self, client: ClientId) {
        self.wanted().retain(|(whose, _), _| *whose != client);
    }

    /// Writes `sample` down in its own time. Nobody needs to wait for it.
    fn keep(self: &Arc<Self>, sample: Sample) -> JoinHandle<()> {
        let samples = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            if let Some(line) = samples.write(&sample) {
                log_line!("floti host: {line}");
            }
        })
    }

    /// Writes `sample` down where there is something to it and the folder is
    /// still there, and answers what is to be logged of that.
    fn write(&self, sample: &Sample) -> Option<String> {
        if sample.is_empty() || !self.folder.is_dir() {
            return None;
        }
        let mut is_full = self.is_full.lock().unwrap_or_else(PoisonError::into_inner);
        match (self.size_of)(&self.folder) {
            Ok(MOST..) => {
                let was_full = std::mem::replace(&mut *is_full, true);
                return (!was_full).then(|| {
                    format!("{SAMPLES_FOLDER} holds 5 GB, so no more dictations are kept in it")
                });
            }
            Ok(_) => *is_full = false,
            Err(err) => return self.not_kept(&err),
        }
        self.write_both(sample)
            .err()
            .and_then(|err| self.not_kept(err.as_ref()))
    }

    fn write_both(&self, sample: &Sample) -> Result<(), Box<dyn std::error::Error>> {
        let since = sample.recording.begun.duration_since(UNIX_EPOCH);
        let begun = iso(since.map_or(0, |at| at.as_millis() as u64));
        let name = format!("{}-{}", begun.replace(['-', ':'], ""), sample.id);
        let json = sample.json(&begun, &self.versions)?;
        let write = |kind: &str, bytes: &[u8]| -> Result<(), Box<dyn std::error::Error>> {
            let name = format!("{name}.{kind}");
            if self.files.write_new(&self.folder.join(&name), bytes)? {
                Ok(())
            } else {
                Err(format!("{name} is already there").into())
            }
        };
        write("wav", &wav(&sample.recording.sound))?;
        write("json", &json)
    }

    /// What is logged of a dictation that could not be kept: nothing where the
    /// user took the folder away.
    fn not_kept(&self, err: &dyn std::error::Error) -> Option<String> {
        let is_there = self.folder.is_dir();
        is_there.then(|| format!("a dictation was not kept in {SAMPLES_FOLDER}: {err}"))
    }
}

#[cfg(test)]
pub(crate) mod tests;
