//! Getting files from the network onto the disk, each pinned by its size and
//! SHA-256: what voice typing and local models need. Nothing begins a download
//! but what a user asked for.
//!
//! Each file comes in under a name of its own, `<name>.<hash>.part`, so a
//! download that broke off goes on where it stopped, after a restart of the
//! host too. A file whole and with the hash it is to have is renamed into
//! place and written down in [`RECORD`]; a file that is not in the record is
//! never used.
//!
//! What comes is written and hashed on a thread of its own, behind a queue with
//! a bound, so the network waits for the disk only when that is the slower, and
//! is put on the disk as it comes: an OS left to itself keeps a gigabyte and
//! more of it in memory, and the last flush then takes up to half a minute.
//!
//! Only files that the pieces or the record name are ever touched, each by its
//! name in the folder: whatever else is there stays. The folder itself may be
//! a link, for a user who keeps the model on another disk. A file of ours that
//! is a link is not ours: it is unlinked, and never read or written through.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::Duration;

use url::Url;

use crate::platform::downloads::Downloads;
use crate::platform::held_files::{self, HeldFiles};
use crate::platform::links;
use crate::sha256::Sha256;
use crate::update::network::{FetchError, Https, Resume, Stop};

/// One file to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// What it is called on the disk, beside the others.
    pub name: String,
    pub url: Url,
    pub bytes: u64,
    /// Its SHA-256, in lowercase hex.
    pub sha256: String,
    /// Whether it is a program the host runs.
    pub program: bool,
}

/// How long a download that gets nowhere waits before each further try.
pub const PAUSES: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(30),
];

/// How finely a download is told: in this many steps.
pub const STEPS: u64 = 200;

/// Makes the network, once there is something to download.
pub type Networks = Box<dyn Fn() -> Result<Box<dyn Resume>, String> + Send + Sync>;

/// The network a host downloads from.
pub fn https() -> Networks {
    Box::new(|| Https::new().map(|network| Box::new(network) as Box<dyn Resume>))
}

/// The file that says which pieces are in place, each with its hash. A part is
/// in it too from before it begins to come, so that one no piece wants any more
/// is known by its name.
pub const RECORD: &str = "pieces.json";

/// The record as it is written, before it takes the old one's place.
const RECORD_NEW: &str = "pieces.json.new";

/// What is left free on the disk beside what is downloaded.
const ROOM_TO_SPARE: u64 = 200 * 1000 * 1000;

const CHUNK: usize = 1024 * 1024;

/// How many blocks of about [`CHUNK`] at most wait to be written.
const QUEUE: usize = 8;

/// How much is written before it is flushed to the disk. A disk that takes
/// 100 MB in a second is done with it before the queue is full.
const FLUSH: u64 = 8 * CHUNK as u64;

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
    /// What the pieces are of, for the log.
    of: &'static str,
}

/// What a download goes by.
pub struct Means<'a> {
    pub network: &'a dyn Resume,
    pub disk: &'a dyn Downloads,
    pub stop: &'a Stop,
    /// Whether to try again after so many tries in a row that brought nothing,
    /// having waited as long as it wants to.
    pub again: &'a mut dyn FnMut(u32) -> bool,
    /// Told how many bytes of all the pieces are here, as they are written.
    pub came: &'a mut (dyn FnMut(u64) + Send),
}

impl Files {
    pub fn new(folder: PathBuf, of: &'static str) -> Self {
        Self { folder, of }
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
        self.fetch_all(pieces, means)?;
        self.put_in_place(pieces)
    }

    /// Downloads what is not in place, and leaves it beside: whatever is in
    /// place, under the same names too, can be used until
    /// [`put_in_place`](Self::put_in_place).
    pub fn fetch_all(&self, pieces: &[Piece], means: &mut Means<'_>) -> Result<(), Ended> {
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
            record.insert(part_name(piece), piece.sha256.clone());
            self.write_down(&record).map_err(|err| unwritten(&err))?;
            let before = self.here(pieces) - length(&self.part(piece)).min(piece.bytes);
            self.fetch(piece, before, means)?;
            if piece.program {
                means
                    .disk
                    .let_run(&self.part(piece))
                    .map_err(|err| unwritten(&err))?;
            }
        }
        Ok(())
    }

    /// Puts what [`fetch_all`](Self::fetch_all) has just brought in place, and
    /// takes away what is no longer any piece's.
    pub fn put_in_place(&self, pieces: &[Piece]) -> Result<(), Ended> {
        let mut record = self.record();
        for piece in pieces {
            if self.has(&record, piece) {
                continue;
            }
            // What is there under its name is not it.
            if record.remove(&piece.name).is_some() {
                self.write_down(&record).map_err(|err| unwritten(&err))?;
            }
            let place = self.folder.join(&piece.name);
            unlink(&place).map_err(|err| unwritten(&err))?;
            retry(&mut || fs::rename(self.part(piece), &place)).map_err(|err| unwritten(&err))?;
            record.remove(&part_name(piece));
            record.insert(piece.name.clone(), piece.sha256.clone());
            self.write_down(&record).map_err(|err| unwritten(&err))?;
        }
        self.clear_old(pieces);
        Ok(())
    }

    /// Deletes what the record names and is none of the pieces, nor what came
    /// of one.
    pub fn clear_old(&self, pieces: &[Piece]) {
        if let Err(err) = self.try_clear_old(pieces) {
            log_line!(
                "floti host: old files of {} could not be deleted: {err}",
                self.of
            );
        }
    }

    fn try_clear_old(&self, pieces: &[Piece]) -> io::Result<()> {
        let mut record = self.record();
        let is_wanted = |(name, hash): &(&String, &String)| {
            pieces.iter().any(|piece| {
                piece.sha256 == **hash && (piece.name == **name || part_name(piece) == **name)
            })
        };
        let old: Vec<String> = record
            .iter()
            .filter(|recorded| !is_wanted(recorded))
            .map(|(name, _)| name.clone())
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
                    "floti host: {} of {} is damaged and is downloaded again",
                    piece.name,
                    self.of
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
            let (fetched, saved) = thread::scope(|scope| {
                let (mut queue, blocks) = Queue::new();
                let (part, disk, came) = (&mut part, means.disk, &mut *means.came);
                let writer = scope
                    .spawn(move || part.take_all(blocks, disk, &mut |here| came(before + here)));
                let fetched = means.network.get_from(
                    &piece.url,
                    from,
                    piece.bytes,
                    means.stop,
                    &mut |at, bytes| queue.add(at, bytes),
                );
                queue.close();
                let saved = writer.join();
                let saved = saved.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                (fetched, saved)
            });
            if means.stop.is_asked() {
                return Err(Ended::Stopped);
            }
            // The network knows only that the writing ended, not why.
            saved.map_err(|err| unwritten(&err))?;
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
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    held_files::remove_tree(&links::Native, path).map_err(io::Error::other)
}

/// The hash of the file at `path`, or `None` when it cannot be read.
fn hash_of(path: &Path, stop: &Stop) -> Result<Option<String>, Ended> {
    let Ok(mut file) = File::open(path) else {
        return Ok(None);
    };
    hash_of_file(&mut file, stop)
}

/// The hash of what `file` holds from where it is read, or `None` when it
/// cannot be read.
pub(crate) fn hash_of_file(file: &mut File, stop: &Stop) -> Result<Option<String>, Ended> {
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

/// Bytes that follow one another, and where in the file they belong.
struct Block {
    at: u64,
    bytes: Vec<u8>,
}

/// What came and is still to be written. A writer that keeps up gets each piece
/// as it comes; for one that does not they are gathered into blocks.
struct Queue {
    blocks: SyncSender<Block>,
    gathered: Block,
}

impl Queue {
    fn new() -> (Self, Receiver<Block>) {
        let (blocks, coming) = sync_channel(QUEUE);
        let gathered = Block {
            at: 0,
            bytes: Vec::new(),
        };
        (Self { blocks, gathered }, coming)
    }

    /// Adds the bytes that belong at `at`, once there is room for them.
    fn add(&mut self, at: u64, bytes: &[u8]) -> io::Result<()> {
        if at != self.gathered.at + self.gathered.bytes.len() as u64 {
            self.hand_over()?;
            self.gathered.at = at;
        }
        self.gathered.bytes.extend_from_slice(bytes);
        if self.gathered.bytes.len() >= CHUNK {
            return self.hand_over();
        }
        let block = self.take_gathered();
        match self.blocks.try_send(block) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(block)) => {
                self.gathered = block;
                Ok(())
            }
            Err(TrySendError::Disconnected(_)) => Err(no_writer()),
        }
    }

    /// Hands over what is left. Whether it was written is the writer's to say.
    fn close(mut self) {
        let _ = self.hand_over();
    }

    fn hand_over(&mut self) -> io::Result<()> {
        if self.gathered.bytes.is_empty() {
            return Ok(());
        }
        let block = self.take_gathered();
        self.blocks.send(block).map_err(|_| no_writer())
    }

    /// What is gathered, with nothing left of it and the next to follow it.
    fn take_gathered(&mut self) -> Block {
        let next = Block {
            at: self.gathered.at + self.gathered.bytes.len() as u64,
            bytes: Vec::new(),
        };
        std::mem::replace(&mut self.gathered, next)
    }
}

fn no_writer() -> io::Error {
    io::Error::other("the writing of it ended")
}

/// A file as it comes in, hashed as it is written.
struct Part {
    file: File,
    length: u64,
    /// How much of it was written since the last flush.
    unflushed: u64,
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
            unflushed: 0,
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

    /// Takes each block as it comes, tells `came` how much is in the file, and
    /// has `disk` flush it every [`FLUSH`] bytes. Ends with the blocks, or with
    /// the first that cannot be written.
    fn take_all(
        &mut self,
        blocks: Receiver<Block>,
        disk: &dyn Downloads,
        came: &mut dyn FnMut(u64),
    ) -> io::Result<()> {
        for block in blocks {
            self.take(block.at, &block.bytes)?;
            came(self.length);
            if self.unflushed >= FLUSH {
                disk.flush(&self.file)?;
                self.unflushed = 0;
            }
        }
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
        self.unflushed += bytes.len() as u64;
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
