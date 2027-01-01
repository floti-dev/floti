//! A record read on from where the last read of it stopped.
//!
//! An agent's record is only ever added to, so a pass reads what it gained:
//! [`read_on`] keeps the place after the last whole line, the bytes just
//! before it and what was gathered so far that the next lines need
//! ([`Gather`]). A record that shrank or whose bytes there changed, one that
//! is compressed, and one nothing is held of are read from their start. A
//! record is streamed line by line and never held whole.
//!
//! [`Readings`] keeps them between passes, in memory only, and drops those of
//! records that have been quiet for [`QUIET`].

use std::any::Any;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use floti_protocol::channels::sessions::ArchiveMessage;

use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::LineAt;

/// The bytes before the place a read stopped at, by which the next one knows
/// the record is the one it read with more after it.
const MARK_BYTES: u64 = 256;

/// How long a record may go without growing before its reading is dropped.
const QUIET: Duration = Duration::from_secs(30 * 60);

/// What to do after a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Flow {
    On,
    /// What was given before this line no longer stands: only the record read
    /// from its start says what does. It names the messages an earlier read
    /// gave that are taken back; none where the read from the start says
    /// everything that stands.
    Again(Vec<String>),
}

/// What a backend makes of a record, a line at a time, holding what the lines
/// after need.
pub(crate) trait Gather: Send + 'static {
    /// Takes the record's line `at`, adding what was said on it to `said`,
    /// from which it may take back what an earlier line added. It changes
    /// nothing of itself where it answers [`Flow::Again`].
    fn line(&mut self, at: LineAt, line: &[u8], said: &mut Vec<ArchiveMessage>) -> Flow;

    /// A read of a pass has taken its last line.
    fn ended(&mut self) {}

    /// The folder the record says the conversation ran in, if it did.
    fn folder(&self) -> Option<String> {
        None
    }
}

/// One record as a listing found it, not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its conversation's id.
    pub id: String,
    pub file: PathBuf,
    /// The folder the conversation ran in, where something beside the record
    /// says.
    pub folder: Option<String>,
}

/// Where a read of a record stopped, to go on from.
pub struct Reading {
    file: PathBuf,
    /// The line after the last whole one read.
    next: LineAt,
    /// The bytes just before it, as they were read.
    mark: Vec<u8>,
    gathered: Box<dyn Any + Send>,
}

/// What a read of a record gave.
pub struct ReadOn {
    pub folder: Option<String>,
    /// What was said, in order: everything the record holds, or only what it
    /// gained where `added`.
    pub messages: Vec<ArchiveMessage>,
    /// `messages` follow those the reading it went on from had given.
    pub added: bool,
    /// Messages the reading it went on from had given, which a later line
    /// takes back.
    pub taken_back: Vec<String>,
    /// Where to go on from; `None` where the next read is from the start.
    pub reading: Option<Reading>,
    /// The bytes taken from the record: its lines and the marks.
    pub read: u64,
}

impl ReadOn {
    /// A record read whole, which is not gone on from.
    pub fn whole(folder: Option<String>, messages: Vec<ArchiveMessage>) -> Self {
        Self {
            folder,
            messages,
            added: false,
            taken_back: Vec::new(),
            reading: None,
            read: 0,
        }
    }
}

/// Where a read over some lines ended.
struct End {
    /// The line after the last one taken.
    next: LineAt,
    /// What a line that stopped the read took back.
    again: Option<Vec<String>>,
    bytes: u64,
}

fn take<G: Gather>(
    file: &Path,
    encoding: Encoding,
    from: LineAt,
    gathered: &mut G,
    said: &mut Vec<ArchiveMessage>,
) -> io::Result<End> {
    let mut stopped = None;
    let mut again = None;
    let read = lines::for_each_line_from(file, encoding, from, |at, line| {
        match gathered.line(at, line, said) {
            Flow::On => ControlFlow::Continue(()),
            Flow::Again(taken_back) => {
                stopped = Some(at);
                again = Some(taken_back);
                ControlFlow::Break(())
            }
        }
    })?;
    Ok(End {
        next: stopped.unwrap_or(LineAt {
            number: from.number + read.lines,
            start: from.start + read.bytes,
        }),
        again,
        bytes: read.bytes,
    })
}

/// Everything `gathered` makes of `file`, read from its start.
pub(crate) fn whole<G: Gather>(
    file: &Path,
    encoding: Encoding,
    gathered: &mut G,
) -> io::Result<Vec<ArchiveMessage>> {
    let mut said = Vec::new();
    take(file, encoding, LineAt::default(), gathered, &mut said)?;
    Ok(said)
}

/// `file` from where `held` stopped, where it is that file with nothing but
/// more after it; from its start otherwise, with what `start` makes. Only
/// whole lines are taken, so one still being written is the next read's.
pub(crate) fn read_on<G: Gather>(
    file: &Path,
    encoding: Encoding,
    held: Option<Reading>,
    start: impl FnOnce() -> io::Result<G>,
) -> io::Result<ReadOn> {
    let mut read = 0;
    let mut taken_back = Vec::new();
    let held = held.filter(|held| encoding == Encoding::Plain && held.file == file);
    if let Some(held) = held
        && let Ok(mut gathered) = held.gathered.downcast::<G>()
        && std::fs::metadata(file)?.len() >= held.next.start
        && mark_before(file, held.next.start)? == held.mark
    {
        read += held.mark.len() as u64;
        let mut said = Vec::new();
        let end = take(file, encoding, held.next, &mut *gathered, &mut said)?;
        read += end.bytes;
        match end.again {
            None => return finish(file, encoding, *gathered, said, true, end.next, read),
            Some(ids) => taken_back = ids,
        }
    }
    let mut gathered = start()?;
    let mut said = Vec::new();
    let end = take(file, encoding, LineAt::default(), &mut gathered, &mut said)?;
    read += end.bytes;
    let mut read_on = finish(file, encoding, gathered, said, false, end.next, read)?;
    read_on.taken_back = taken_back;
    Ok(read_on)
}

fn finish<G: Gather>(
    file: &Path,
    encoding: Encoding,
    mut gathered: G,
    messages: Vec<ArchiveMessage>,
    added: bool,
    next: LineAt,
    mut read: u64,
) -> io::Result<ReadOn> {
    gathered.ended();
    let folder = gathered.folder();
    // A compressed file's offsets are not its own, and it is not added to.
    // A read from the start that gave nothing (a conversation gone back to
    // before its first message) says nothing of what an earlier one gave, so
    // the next is from the start too, and its messages are all that stand.
    let says_something = added || !messages.is_empty();
    let reading = if encoding == Encoding::Plain && says_something {
        let mark = mark_before(file, next.start)?;
        read += mark.len() as u64;
        Some(Reading {
            file: file.to_path_buf(),
            next,
            mark,
            gathered: Box::new(gathered),
        })
    } else {
        None
    };
    Ok(ReadOn {
        folder,
        messages,
        added,
        taken_back: Vec::new(),
        reading,
        read,
    })
}

/// The bytes of `file` just before `offset`.
fn mark_before(file: &Path, offset: u64) -> io::Result<Vec<u8>> {
    let from = offset.saturating_sub(MARK_BYTES);
    let mut opened = File::open(file)?;
    opened.seek(SeekFrom::Start(from))?;
    let mut mark = Vec::new();
    opened.take(offset - from).read_to_end(&mut mark)?;
    Ok(mark)
}

/// A file's size and modification time.
pub(crate) type Stamp = (u64, Option<SystemTime>);

/// A reading kept, with what of it the store holds.
pub(crate) struct Held {
    pub reading: Reading,
    /// The size of the file that the archive's cursor was moved to with it.
    pub bytes: u64,
    /// The folder its prompts are indexed under.
    pub project: Option<String>,
    used: Instant,
}

/// The readings kept between passes, by record.
#[derive(Default)]
pub struct Readings {
    held: Mutex<HashMap<PathBuf, Held>>,
    /// Records that could not be read, as they were then: not read again, nor
    /// their reason logged again, until they change.
    failed: Mutex<HashMap<PathBuf, (Stamp, Instant)>>,
}

impl Readings {
    /// Takes the reading of `file` out. It is gone unless the pass
    /// [`keep`](Self::keep)s the next one, so a pass that fails or stops
    /// leaves the record to be read from its start. `None` too where the
    /// store's `cursor` is not where this reading left it.
    pub(crate) fn take(&self, file: &Path, cursor: Option<u64>) -> Option<Held> {
        lock(&self.held)
            .remove(file)
            .filter(|held| cursor == Some(held.bytes))
    }

    /// Keeps `reading`, once the store holds what it gave.
    pub(crate) fn keep(&self, reading: Reading, bytes: u64, project: Option<String>) {
        lock(&self.held).insert(
            reading.file.clone(),
            Held {
                reading,
                bytes,
                project,
                used: Instant::now(),
            },
        );
    }

    /// Whether `file` could not be read when it was as `stamp` says.
    pub(crate) fn failed(&self, file: &Path, stamp: Stamp) -> bool {
        lock(&self.failed)
            .get(file)
            .is_some_and(|(then, _)| *then == stamp)
    }

    pub(crate) fn fail(&self, file: &Path, stamp: Stamp) {
        lock(&self.failed).insert(file.to_path_buf(), (stamp, Instant::now()));
    }

    /// Drops what has been quiet for [`QUIET`] at `now`.
    pub(crate) fn forget_quiet(&self, now: Instant) {
        let recent = |used: Instant| now.saturating_duration_since(used) < QUIET;
        lock(&self.held).retain(|_, held| recent(held.used));
        lock(&self.failed).retain(|_, (_, used)| recent(*used));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
