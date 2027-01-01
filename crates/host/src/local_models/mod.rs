//! The GGUF models on this computer: in the folders Hugging Face, LM Studio
//! and llama.cpp keep theirs in, and in the folders it is given ([`Finder`]);
//! what of the computer they run on ([`computer`]), and all of it as clients
//! are told it ([`service`]); llama.cpp, which runs them ([`program`]), and its
//! server, which sessions reach through this host ([`server`]); the preset file
//! the user has for llama.cpp (`preset_file`); and the model servers they run
//! themselves ([`servers`]).
//!
//! Only the header of a file is read (`gguf`), and what was read is kept by
//! the file's path, size and time, so a second look reads no unchanged file
//! again. Nothing is written in any folder looked in, and no path or model
//! name is logged.
//!
//! A model in several files is one, and is not listed while a part is
//! missing. Unfinished downloads, whose names do not end in `.gguf`,
//! projectors, adapters, draft heads named as llama.cpp names them (the file
//! name starts with `mtp-` or another such mark), embedding and rerank models
//! and vocabularies are not listed.

pub mod computer;
mod gguf;
mod models;
mod options;
mod places;
mod preset_file;
pub mod program;
pub mod server;
pub mod servers;
pub mod service;
mod walk;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use crate::agent::local::Thinking;
use crate::platform::folders::UserEnv;

pub use places::{ModelFolder, folders};
pub use program::ProgramFrom;
pub use service::{Given, LocalModelsFrom};

/// How many directory entries one look reads, over all its folders.
const MAX_ENTRIES: usize = 200_000;

/// The most read of one of a program's own small files.
const SMALL_FILE: u64 = 1024 * 1024;

/// The start of a small text file, `None` when it cannot be read.
fn read_small(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(SMALL_FILE)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// Whose folder a model was found in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    HuggingFace,
    LmStudio,
    LlamaCpp,
    /// A folder the user gave.
    Folder,
}

/// One model, whatever number of files it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// Of letters, digits, `.`, `_` and `-`, made of the source and the
    /// model's name there, so it is the same after a restart.
    pub id: String,
    /// From the file's metadata, else its file name.
    pub name: String,
    pub source: Source,
    /// The first file, the one a program is given.
    pub path: PathBuf,
    /// Every file of the model, in order.
    pub files: Vec<PathBuf>,
    /// Their size together, in bytes.
    pub bytes: u64,
    pub architecture: Option<String>,
    pub size_label: Option<String>,
    pub quantization: Option<&'static str>,
    /// The context length it was trained with.
    pub context_length: Option<u64>,
    /// How many layers it has.
    pub layers: Option<u64>,
    /// Whether it is a mixture of experts.
    pub experts: bool,
    pub chat_template: bool,
    /// What of its thinking a request sets.
    pub thinking: Thinking,
    /// The file beside it that lets it read pictures.
    pub projector: Option<PathBuf>,
}

/// A file that was left out because it could not be read as a model file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: PathBuf,
    pub why: String,
}

/// What one look found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// By name.
    pub models: Vec<Model>,
    pub skipped: Vec<Skipped>,
    /// Folders that are there and could not be read: what they hold is
    /// unknown. A folder that is not there is in neither list.
    pub unreadable: Vec<PathBuf>,
    /// The look stopped at its limit of files, so there may be more.
    pub partial: bool,
}

/// A header as it was last read, or why it could not be.
struct Known {
    size: u64,
    modified: Option<SystemTime>,
    header: Result<Arc<gguf::Header>, &'static str>,
}

/// Looks for models, keeping what it has read for the next look.
#[derive(Default)]
pub struct Finder {
    known: Mutex<HashMap<PathBuf, Known>>,
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

/// Gives a look up when the one waiting for it stops waiting.
struct GiveUpOnDrop(Arc<AtomicBool>);

impl Drop for GiveUpOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Finder {
    /// [`Finder::look`] on a thread for blocking work, since a disk may be
    /// asleep or slow. Dropping the future gives the look up. `None` when the
    /// look did not finish.
    pub async fn find(self: Arc<Self>, env: UserEnv, own: Vec<PathBuf>) -> Option<Found> {
        let give_up = Arc::new(AtomicBool::new(false));
        let _guard = GiveUpOnDrop(Arc::clone(&give_up));
        tokio::task::spawn_blocking(move || self.look(&env, &own, &give_up))
            .await
            .ok()
            .flatten()
    }

    /// The models in the usual folders of the user `env` describes and in
    /// `own`. `None` when the look was given up.
    pub fn look(&self, env: &UserEnv, own: &[PathBuf], give_up: &AtomicBool) -> Option<Found> {
        models::look(self, &folders(env, own), MAX_ENTRIES, give_up)
    }

    /// The header of one file, read only if the file has changed since it was
    /// last read.
    fn header(
        &self,
        entry: &walk::Entry,
        give_up: &AtomicBool,
    ) -> Result<Arc<gguf::Header>, gguf::Fault> {
        if let Some(known) = self.known().get(&entry.path)
            && known.size == entry.size
            && known.modified == entry.modified
        {
            return known.header.clone().map_err(gguf::Fault::Bad);
        }
        #[cfg(test)]
        self.reads.fetch_add(1, Ordering::Relaxed);
        // Not under the lock: a slow disk would hold up every other look.
        let header = match gguf::read(File::open(&entry.path)?, entry.size, give_up) {
            Ok(header) => Ok(Arc::new(header)),
            Err(gguf::Fault::Bad(why)) => Err(why),
            Err(fault) => return Err(fault),
        };
        self.known().insert(
            entry.path.clone(),
            Known {
                size: entry.size,
                modified: entry.modified,
                header: header.clone(),
            },
        );
        header.map_err(gguf::Fault::Bad)
    }

    fn known(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Known>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
