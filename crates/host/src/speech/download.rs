//! Getting the pieces voice typing needs onto the disk.
//!
//! Each file comes in under a name of its own, `<name>.<hash>.part`, so a
//! download that broke off goes on where it stopped, after a restart of the
//! host too. A file whole and with the hash it is to have is renamed into
//! place and written down in [`RECORD`]; a file that is not in the record is
//! never used.
//!
//! Only files that the pieces or the record name are ever touched, each by its
//! name in the folder: whatever else is there stays. The folder itself may be
//! a link, for a user who keeps the model on another disk. A file of ours that
//! is a link is not ours: it is unlinked, and never read or written through.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::pieces::Piece;
use crate::platform::downloads::Downloads;
use crate::platform::held_files::{self, HeldFiles};
use crate::platform::links;
use crate::sha256::Sha256;
use crate::update::network::{FetchError, Resume, Stop};

/// The file that says which pieces are in place, each with its hash. A part is
/// in it too from before it begins to come, so that one no piece wants any more
/// is known by its name.
pub const RECORD: &str = "pieces.json";

/// The record as it is written, before it takes the old one's place.
const RECORD_NEW: &str = "pieces.json.new";

/// What is left free on the disk beside what is downloaded.
const ROOM_TO_SPARE: u64 = 200 * 1000 * 1000;

const CHUNK: usize = 1024 * 1024;

/// How a download ended before its end.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Stopped,
    /// Why, as a sentence.
    Failed(String),
}

/// The folder the pieces are in.
#[derive(Debug, Clone)]
pub struct Files {
    folder: PathBuf,
}

/// What a download goes by.
pub struct Means<'a> {
    pub network: &'a dyn Resume,
    pub disk: &'a dyn Downloads,
    pub stop: &'a Stop,
    /// Whether to try again after so many tries in a row that brought nothing,
    /// having waited as long as it wants to.
    pub again: &'a mut dyn FnMut(u32) -> bool,
    /// Told how many bytes of all the pieces are here, as they come.
    pub came: &'a mut dyn FnMut(u64),
}

impl Files {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn part(&self, piece: &Piece) -> PathBuf {
        self.folder.join(part_name(piece))
    }

    /// The hash of each piece in place. A record that is not there or cannot
    /// be read has none.
    fn record(&self) -> BTreeMap<String, String> {
        let path = self.folder.join(RECORD);
        if links::is_link(&path) {
            return BTreeMap::new();
        }
        fs::read(path)
            .ok()
            .and_then(|record| serde_json::from_slice(&record).ok())
            .unwrap_or_default()
    }

    /// Whether `piece` is in place, checked.
    fn has(&self, record: &BTreeMap<String, String>, piece: &Piece) -> bool {
        record.get(&piece.name) == Some(&piece.sha256)
            && length(&self.folder.join(&piece.name)) == piece.bytes
    }

    /// Whether every piece is in place.
    pub fn are_whole(&self, pieces: &[Piece]) -> bool {
        let record = self.record();
        pieces.iter().all(|piece| self.has(&record, piece))
    }

    /// How many bytes of the pieces are here, those of one that broke off too.
    pub fn here(&self, pieces: &[Piece]) -> u64 {
        let record = self.record();
        let of = |piece: &Piece| {
            if self.has(&record, piece) {
                piece.bytes
            } else {
                length(&self.part(piece)).min(piece.bytes)
            }
        };
        pieces.iter().map(of).sum()
    }

    /// Downloads what is not in place, and takes away what is no longer any
    /// piece's.
    pub fn complete(&self, pieces: &[Piece], means: &mut Means<'_>) -> Result<(), Ended> {
        fs::create_dir_all(&self.folder).map_err(|err| unwritten(&err))?;
        let missing = pieces
            .iter()
            .map(|piece| piece.bytes)
            .sum::<u64>()
            .saturating_sub(self.here(pieces));
        let free = means.disk.free(&self.folder);
        if let Some(free) = free
            && free < missing.saturating_add(ROOM_TO_SPARE)
        {
            return Err(Ended::Failed(format!(
                "There is not enough room on this disk: {} are needed, and {} are free.",
                megabytes(missing + ROOM_TO_SPARE),
                megabytes(free)
            )));
        }
        let mut record = self.record();
        for piece in pieces {
            if self.has(&record, piece) {
                continue;
            }
            // What is there under its name is not it.
            record.remove(&piece.name);
            record.insert(part_name(piece), piece.sha256.clone());
            self.write_down(&record).map_err(|err| unwritten(&err))?;
            let before = self.here(pieces) - length(&self.part(piece)).min(piece.bytes);
            self.fetch(piece, before, means)?;
            let place = self.folder.join(&piece.name);
            if piece.program {
                means
                    .disk
                    .let_run(&self.part(piece))
                    .map_err(|err| unwritten(&err))?;
            }
            unlink(&place).map_err(|err| unwritten(&err))?;
            retry(&mut || fs::rename(self.part(piece), &place)).map_err(|err| unwritten(&err))?;
            record.remove(&part_name(piece));
            record.insert(piece.name.clone(), piece.sha256.clone());
            self.write_down(&record).map_err(|err| unwritten(&err))?;
        }
        if let Err(err) = self.clear_old(pieces, record) {
            log_line!("floti host: old files of voice typing could not be deleted: {err}");
        }
        Ok(())
    }

    /// Deletes what the record names and no piece is any more.
    fn clear_old(&self, pieces: &[Piece], mut record: BTreeMap<String, String>) -> io::Result<()> {
        let old: Vec<String> = record
            .keys()
            .filter(|name| !pieces.iter().any(|piece| piece.name == **name))
            .cloned()
            .collect();
        if old.is_empty() {
            return Ok(());
        }
        for name in old {
            self.delete(&name)?;
            record.remove(&name);
        }
        self.write_down(&record)
    }

    /// Hashes the pieces in place, and takes those that are not what they were
    /// out of the record, so that they are fetched again.
    pub fn check(&self, pieces: &[Piece], stop: &Stop) -> Result<(), Ended> {
        let mut record = self.record();
        let mut damaged = false;
        for piece in pieces {
            if !self.has(&record, piece) {
                continue;
            }
            // One that cannot be read is as good as damaged.
            if hash_of(&self.folder.join(&piece.name), stop)?.as_ref() != Some(&piece.sha256) {
                log_line!(
                    "floti host: {} of voice typing is damaged and is downloaded again",
                    piece.name
                );
                record.remove(&piece.name);
                damaged = true;
            }
        }
        if damaged {
            self.write_down(&record).map_err(|err| unwritten(&err))?;
        }
        Ok(())
    }

    /// Brings `piece` whole into its part, with the hash it is to have.
    /// `before` is what is here of the others.
    fn fetch(&self, piece: &Piece, before: u64, means: &mut Means<'_>) -> Result<(), Ended> {
        let path = self.part(piece);
        unlink(&path).map_err(|err| unwritten(&err))?;
        let mut part = Part::open(&path, piece, means.stop)?;
        let mut fruitless = 0;
        while part.length < piece.bytes {
            let from = part.length;
            let came = &mut means.came;
            let fetched = means.network.get_from(
                &piece.url,
                from,
                piece.bytes,
                means.stop,
                &mut |at, bytes| {
                    part.take(at, bytes)?;
                    came(before + part.length);
                    Ok(())
                },
            );
            if means.stop.is_asked() {
                return Err(Ended::Stopped);
            }
            let why = match fetched {
                Ok(()) if part.length == piece.bytes => break,
                Ok(()) => "it ended early".to_owned(),
                Err(FetchError::Sink(err)) => return Err(unwritten(&err)),
                Err(why @ (FetchError::Failed(_) | FetchError::Cut(_))) => why.to_string(),
                // The server has no such file, or another than the one meant.
                Err(why) => return Err(failed(&why.to_string())),
            };
            fruitless = if part.length > from { 0 } else { fruitless + 1 };
            if fruitless > 0 && !(means.again)(fruitless) {
                return Err(if means.stop.is_asked() {
                    Ended::Stopped
                } else {
                    failed(&why)
                });
            }
        }
        if part.finish().map_err(|err| unwritten(&err))? != piece.sha256 {
            // Nothing of it can be gone on with.
            let _ = fs::remove_file(&path);
            return Err(failed("a file came changed"));
        }
        Ok(())
    }

    /// Replaces the record whole.
    fn write_down(&self, record: &BTreeMap<String, String>) -> io::Result<()> {
        let new = self.folder.join(RECORD_NEW);
        let place = self.folder.join(RECORD);
        unlink(&new)?;
        fs::write(&new, serde_json::to_vec(record)?)?;
        unlink(&place)?;
        retry(&mut || fs::rename(&new, &place))
    }

    /// Deletes everything downloaded. The record goes last: until then a file
    /// that could not be deleted is still known by its name.
    pub fn remove(&self, pieces: &[Piece]) -> io::Result<()> {
        let recorded = self.record().into_keys();
        let named = pieces
            .iter()
            .flat_map(|piece| [piece.name.clone(), part_name(piece)]);
        for name in named.chain(recorded) {
            self.delete(&name)?;
        }
        self.delete(RECORD_NEW)?;
        self.delete(RECORD)
    }

    /// Deletes the file called `name` in the folder, or unlinks the link. A
    /// folder of that name is not ours, and a name that leads anywhere else is
    /// none we gave.
    fn delete(&self, name: &str) -> io::Result<()> {
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', ':']) {
            return Ok(());
        }
        let path = self.folder.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|found| found.is_dir()) {
            return Ok(());
        }
        remove(&path)
    }
}

/// What `piece` is called while it comes in.
fn part_name(piece: &Piece) -> String {
    let hash = piece.sha256.get(..12).unwrap_or(&piece.sha256);
    format!("{}.{hash}.part", piece.name)
}

/// Removes the link at `path`, if it is one.
fn unlink(path: &Path) -> io::Result<()> {
    if links::is_link(path) {
        remove(path)?;
    }
    Ok(())
}

/// Removes the file or the link at `path`, which is no folder.
fn remove(path: &Path) -> io::Result<()> {
    held_files::remove_tree(&links::Native, path).map_err(io::Error::other)
}

/// The hash of the file at `path`, or `None` when it cannot be read.
fn hash_of(path: &Path, stop: &Stop) -> Result<Option<String>, Ended> {
    let Ok(mut file) = File::open(path) else {
        return Ok(None);
    };
    let mut hash = Sha256::new();
    let mut chunk = vec![0; CHUNK];
    loop {
        if stop.is_asked() {
            return Err(Ended::Stopped);
        }
        match file.read(&mut chunk) {
            Ok(0) => return Ok(Some(hash.finish_hex())),
            Ok(read) => hash.update(&chunk[..read]),
            Err(_) => return Ok(None),
        }
    }
}

/// A file as it comes in, hashed as it is written.
struct Part {
    file: File,
    length: u64,
    hash: Sha256,
}

impl Part {
    /// What is here of `piece`, to go on with.
    fn open(path: &Path, piece: &Piece, stop: &Stop) -> Result<Self, Ended> {
        let open = || {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(path)
        };
        let mut part = Self {
            file: open().map_err(|err| unwritten(&err))?,
            length: 0,
            hash: Sha256::new(),
        };
        let mut chunk = vec![0; CHUNK];
        loop {
            if stop.is_asked() {
                return Err(Ended::Stopped);
            }
            let read = part.file.read(&mut chunk).map_err(|err| unwritten(&err))?;
            if read == 0 {
                break;
            }
            part.hash.update(&chunk[..read]);
            part.length += read as u64;
        }
        if part.length > piece.bytes {
            part.begin_again().map_err(|err| unwritten(&err))?;
        }
        Ok(part)
    }

    fn begin_again(&mut self) -> io::Result<()> {
        self.file.set_len(0)?;
        io::Seek::rewind(&mut self.file)?;
        self.length = 0;
        self.hash = Sha256::new();
        Ok(())
    }

    /// Takes the bytes that belong at `at`: after the last, or at the start
    /// when the server sends the whole of it again.
    fn take(&mut self, at: u64, bytes: &[u8]) -> io::Result<()> {
        if at != self.length {
            if at != 0 {
                return Err(io::Error::other("a part of it is missing"));
            }
            self.begin_again()?;
        }
        self.file.write_all(bytes)?;
        self.hash.update(bytes);
        self.length += bytes.len() as u64;
        Ok(())
    }

    /// Its hash, with every byte on the disk.
    fn finish(self) -> io::Result<String> {
        self.file.sync_all()?;
        Ok(self.hash.finish_hex())
    }
}

/// `op`, tried again while something holds the file for a moment.
fn retry(op: &mut dyn FnMut() -> io::Result<()>) -> io::Result<()> {
    held_files::retry(
        &|err| held_files::Native.is_held(err),
        op,
        &mut std::thread::sleep,
    )
}

/// How long the file at `path` is: 0 for one that is not there, and for a link.
fn length(path: &Path) -> u64 {
    fs::symlink_metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
        .map_or(0, |found| found.len())
}

fn failed(why: &str) -> Ended {
    Ended::Failed(format!("The download did not finish: {why}."))
}

fn unwritten(err: &io::Error) -> Ended {
    Ended::Failed(format!("The download could not be saved: {err}."))
}

/// `bytes` as a person reads it, rounded up.
fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1_000_000))
}

#[cfg(test)]
mod tests;
