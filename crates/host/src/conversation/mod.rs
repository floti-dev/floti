//! A conversation read from its agent's record while the agent writes it.
//!
//! [`Tail`] follows one conversation: it reads the record once, line by line,
//! and from then on only what was added, keeping the latest blocks and how
//! far it got. The file is never held whole, however long the conversation.
//!
//! **Where it got to** is the byte after the last line that ended. A line
//! still being written stays unread, and is read whole once it ends.
//!
//! **A file that is not the one it was** is read again from its start: one
//! that shrank, or whose bytes before that place are not the ones read there
//! (it was replaced or rewritten), and one an agent keeps compressed, which
//! cannot be added to.
//!
//! **A conversation may be in two files**, where its project was copied or
//! moved. The one last written is its record, so the tail starts afresh from
//! another copy once the agent writes to that one. The copies known are
//! compared at every read; the agent's folders are searched for them only
//! when one of those goes, when asked ([`Tail::look_again`]), and every
//! [`SEARCH_EVERY`].
//!
//! What a line means is the backend's ([`crate::agent::live`]). [`page`]
//! reads a conversation once for the blocks before one a client has, and
//! [`whole`] reads it once from start to end, for an agent.
//! [`watch`] says when a record may have grown.
//!
//! **Of a picture only its place in the record is kept** ([`PictureAt`]), for
//! every block of the conversation, so a client's request for one reads that
//! line or file and nothing else ([`picture`]).
//!
//! **Of an edit only its counts are kept**, for every block too ([`Change`]).

pub mod changes;
pub mod picture;
mod watch;

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use floti_protocol::channels::sessions::{
    BlockBody, CONVERSATION_BLOCKS, ConversationBlock, ConversationPage, ConversationSnapshot,
    DiffHunk, EarlierWork, EditChange, FileEdit, ModelUse, ToolState,
};

use crate::agent::AgentBackend;
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::{
    Background, BlockChange, LaunchedWith, LineAt, LiveConversations, RecordReader,
};
use crate::agent::pictures::PictureAt;
use crate::{Error, Result};

pub use changes::{Change, RecordStamp, Touched, edits_in};
pub use watch::{RecordWatch, Watched};

/// The most bytes of blocks in one message: half a frame, which leaves the
/// rest for how they are encoded.
pub const MESSAGE_BYTES: usize = floti_protocol::MAX_FRAME_LEN as usize / 2;

/// How many of the bytes before the place a read got to are looked at again
/// before the next: enough to tell an agent's record from any other text.
const MARK_BYTES: u64 = 256;

/// How long the files found for a conversation, or that there are none, stand
/// before the agent's folders are searched again unasked. A search lists
/// every one of them.
const SEARCH_EVERY: Duration = Duration::from_secs(30);

/// What a block takes in a message besides its texts: its id, time and the
/// names of its fields.
const BLOCK_OVERHEAD: usize = 256;

/// What an edit, a hunk of one, a to-do, an artifact or a picture takes
/// besides its texts.
const PART_OVERHEAD: usize = 96;

/// What a line of a hunk takes besides its text.
const LINE_OVERHEAD: usize = 3;

/// About how many bytes `block` takes in a message.
fn weight(block: &ConversationBlock) -> usize {
    let texts = match &block.body {
        BlockBody::User { text } | BlockBody::Assistant { text } | BlockBody::Thinking { text } => {
            text.len()
        }
        BlockBody::Tool {
            name,
            summary,
            state: _,
            output,
            edits,
            todos,
            artifact,
        } => {
            name.len()
                + artifact
                    .as_ref()
                    .map_or(0, |artifact| PART_OVERHEAD + artifact.id.len())
                + summary.len()
                + output.as_ref().map_or(0, |output| output.text.len())
                + edits.iter().map(edit_weight).sum::<usize>()
                + todos
                    .iter()
                    .map(|todo| PART_OVERHEAD + todo.text.len())
                    .sum::<usize>()
        }
    };
    BLOCK_OVERHEAD + block.id.len() + PART_OVERHEAD * block.pictures.len() + texts
}

fn edit_weight(edit: &FileEdit) -> usize {
    let hunk = |hunk: &DiffHunk| {
        let lines = hunk.lines.iter().map(|line| LINE_OVERHEAD + line.len());
        PART_OVERHEAD + lines.sum::<usize>()
    };
    PART_OVERHEAD
        + edit.path.len()
        + edit.moved_to.as_ref().map_or(0, String::len)
        + edit.hunks.iter().map(hunk).sum::<usize>()
}

/// `blocks` in order, in runs that each fit a message.
pub fn in_messages(blocks: Vec<ConversationBlock>) -> Vec<Vec<ConversationBlock>> {
    let mut runs: Vec<Vec<ConversationBlock>> = Vec::new();
    let mut bytes = 0;
    for block in blocks {
        let weighs = weight(&block);
        match runs.last_mut() {
            Some(run) if bytes + weighs <= MESSAGE_BYTES => {
                bytes += weighs;
                run.push(block);
            }
            _ => {
                bytes = weighs;
                runs.push(vec![block]);
            }
        }
    }
    runs
}

/// `snapshot` with its last `most` blocks alone. What those before them came to
/// is counted with what was before it.
pub fn last_of(mut snapshot: ConversationSnapshot, most: usize) -> ConversationSnapshot {
    if snapshot.blocks.len() > most {
        let before = snapshot.before.get_or_insert_default();
        let gone = snapshot.blocks.len() - most;
        for block in snapshot.blocks.drain(..gone) {
            count(before, &block);
        }
        snapshot.has_earlier = true;
    }
    snapshot
}

/// Adds what `block` came to: the files it changed, and the to-do list it
/// left. A call that is not done has changed nothing.
fn count(work: &mut EarlierWork, block: &ConversationBlock) {
    let BlockBody::Tool {
        state: ToolState::Done,
        edits,
        todos,
        ..
    } = &block.body
    else {
        return;
    };
    for edit in edits {
        let latest = work
            .edits
            .iter_mut()
            .rev()
            .find(|held| held.path == edit.path)
            .filter(|held| matches!(held.change, EditChange::Added | EditChange::Changed));
        match latest {
            Some(held) if edit.change == EditChange::Changed => {
                held.added = held.added.saturating_add(edit.added);
                held.removed = held.removed.saturating_add(edit.removed);
            }
            _ => work.edits.push(FileEdit {
                path: edit.path.clone(),
                change: edit.change,
                moved_to: edit.moved_to.clone(),
                added: edit.added,
                removed: edit.removed,
                hunks: Vec::new(),
                truncated: edit.truncated || !edit.hunks.is_empty(),
            }),
        }
    }
    if !todos.is_empty() {
        work.todos.clone_from(todos);
    }
}

/// The latest blocks of a conversation, as many as `most` and one message
/// allow.
struct Window {
    most: usize,
    blocks: VecDeque<ConversationBlock>,
    bytes: usize,
    /// Whether an earlier block was let go.
    has_earlier: bool,
    /// What the blocks let go came to.
    before: EarlierWork,
}

impl Window {
    fn new(most: usize) -> Self {
        Self {
            most,
            blocks: VecDeque::new(),
            bytes: 0,
            has_earlier: false,
            before: EarlierWork::default(),
        }
    }

    fn push(&mut self, block: ConversationBlock) {
        self.bytes += weight(&block);
        self.blocks.push_back(block);
        self.fit();
    }

    /// Puts `block` in the place of the one with its id. One that was let go
    /// counts for what it came to since: a call is told with its edits, or
    /// its to-dos, once.
    fn change(&mut self, block: &ConversationBlock) {
        if let Some(held) = self
            .blocks
            .iter_mut()
            .rev()
            .find(|held| held.id == block.id)
        {
            self.bytes = self.bytes - weight(held) + weight(block);
            held.clone_from(block);
            self.fit();
        } else {
            count(&mut self.before, block);
        }
    }

    fn fit(&mut self) {
        while self.blocks.len() > self.most || (self.bytes > MESSAGE_BYTES && self.blocks.len() > 1)
        {
            if let Some(gone) = self.blocks.pop_front() {
                self.bytes -= weight(&gone);
                self.has_earlier = true;
                count(&mut self.before, &gone);
            }
        }
    }

    fn running(&self) -> bool {
        self.blocks.iter().any(|block| {
            matches!(
                block.body,
                BlockBody::Tool {
                    state: ToolState::Running,
                    ..
                }
            )
        })
    }
}

/// What a read of a tail found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The agent has no record of the conversation.
    NoRecord,
    /// Nothing the conversation did not have at the last read.
    Same,
    /// `new` blocks, in order, and blocks from before them that `changed`.
    /// A new block that changed in the same read is given as it is now.
    More {
        new: Vec<ConversationBlock>,
        changed: Vec<ConversationBlock>,
    },
    /// The record was read from its start, for the first time or again: what
    /// was given before does not lead to what is there now.
    Afresh,
}

/// How far into a record a tail has read.
struct Place {
    file: PathBuf,
    /// The line after the last one read.
    next: LineAt,
    /// The bytes just before it, as they were read.
    mark: Vec<u8>,
    /// The file's length and time when it was read to its end.
    stamp: Option<(u64, Option<SystemTime>)>,
    reader: Box<dyn RecordReader>,
    window: Window,
    /// Where the pictures of each block that has any are, by its id.
    pictures: HashMap<String, Vec<PictureAt>>,
    /// What its calls changed in files.
    changes: changes::Changes,
}

impl Place {
    fn at_start_of(file: PathBuf, reader: Box<dyn RecordReader>, most: usize) -> Self {
        Self {
            file,
            next: LineAt::default(),
            mark: Vec::new(),
            stamp: None,
            reader,
            window: Window::new(most),
            pictures: HashMap::new(),
            changes: changes::Changes::default(),
        }
    }
}

/// The last search of an agent's folders for a conversation's files.
struct Search {
    at: Instant,
    /// Whether the folder they are under was there. Where it was not, a
    /// search costs one look at it.
    rooted: bool,
    /// Why it could not tell, where it could not.
    failed: Option<String>,
}

/// One conversation, followed.
pub struct Tail {
    backend: Arc<dyn AgentBackend>,
    conversation_id: String,
    /// The files it was in at the last search.
    copies: Vec<PathBuf>,
    search: Option<Search>,
    place: Option<Place>,
    /// The most of the latest blocks it keeps.
    most: usize,
}

impl Tail {
    /// Conversation `conversation_id` of `backend`, not read yet.
    pub fn new(backend: Arc<dyn AgentBackend>, conversation_id: String) -> Self {
        Self {
            backend,
            conversation_id,
            copies: Vec::new(),
            search: None,
            place: None,
            most: CONVERSATION_BLOCKS,
        }
    }

    /// The same, for what it changed in files alone: it keeps no blocks.
    pub fn for_changes(backend: Arc<dyn AgentBackend>, conversation_id: String) -> Self {
        Self {
            most: 0,
            ..Self::new(backend, conversation_id)
        }
    }

    pub fn conversation_id(&self) -> &str {
        &self.conversation_id
    }

    /// What to watch for the next change: the record it reads, or while it
    /// has none the folder one would appear under, once that is there.
    pub fn watched(&self) -> Option<Watched> {
        if let Some(place) = &self.place {
            return Some(Watched::Record(place.file.clone()));
        }
        let root = source(&self.backend).ok()?.root();
        root.is_dir().then(|| Watched::Under {
            root,
            id: self.conversation_id.to_lowercase(),
        })
    }

    /// The next read searches the agent's folders for the record.
    pub fn look_again(&mut self) {
        self.search = None;
    }

    /// The latest blocks, and whether there are any before them.
    pub fn latest(&self) -> (Vec<ConversationBlock>, bool) {
        self.place.as_ref().map_or_else(
            || (Vec::new(), false),
            |place| {
                (
                    place.window.blocks.iter().cloned().collect(),
                    place.window.has_earlier,
                )
            },
        )
    }

    /// What the blocks before the latest came to, where there are any.
    pub fn before(&self) -> Option<EarlierWork> {
        let window = &self.place.as_ref()?.window;
        window.has_earlier.then(|| window.before.clone())
    }

    /// What the conversation changed in files, as far as the record was read.
    pub fn changes(&self) -> &[Change] {
        self.place.as_ref().map_or(&[], |place| place.changes.all())
    }

    /// The record as it was when it was read last.
    pub fn stamp(&self) -> Option<RecordStamp> {
        let place = self.place.as_ref()?;
        let (len, modified) = place.stamp?;
        Some(RecordStamp {
            file: place.file.clone(),
            len,
            modified,
        })
    }

    /// What the record says runs in the background, as far as it was read.
    /// `None` where it does not say.
    pub fn background(&self) -> Option<Vec<Background>> {
        self.place.as_ref()?.reader.background()
    }

    /// The model the record says the conversation is on and how full its
    /// context is, as far as it was read.
    pub fn using(&self) -> ModelUse {
        self.place
            .as_ref()
            .map(|place| place.reader.using())
            .unwrap_or_default()
    }

    /// [`using`](Self::using) with the size the agent counts the context
    /// against in the session `launched`.
    pub fn counted(&self, launched: &LaunchedWith) -> ModelUse {
        let using = self.using();
        match (&self.place, self.backend.live_conversations()) {
            (Some(place), Some(source)) => source.counted(using, place.reader.version(), launched),
            _ => using,
        }
    }

    /// The size and time of the file beside the record that
    /// [`counted`](Self::counted) reads in the session `launched`: another
    /// one is to be counted again.
    pub fn counted_stamp(&self, launched: &LaunchedWith) -> Option<(u64, Option<SystemTime>)> {
        let file = self.backend.live_conversations()?.counted_from(launched)?;
        let meta = std::fs::metadata(file).ok()?;
        Some((meta.len(), meta.modified().ok()))
    }

    /// Where picture `index` of block `block` is, and the record it is in or
    /// named by, as far as the record was read.
    pub fn picture(&self, block: &str, index: usize) -> Option<(PathBuf, PictureAt)> {
        let place = self.place.as_ref()?;
        let at = place.pictures.get(block)?.get(index)?;
        Some((place.file.clone(), at.clone()))
    }

    /// Reads what the record has now that it did not at the last read.
    ///
    /// # Errors
    ///
    /// When the record cannot be found out or read. The next read starts
    /// from the record's start.
    pub fn read(&mut self) -> Result<Found> {
        self.read_at(Instant::now())
    }

    fn read_at(&mut self, now: Instant) -> Result<Found> {
        let found = self.read_on(now);
        if found.is_err() {
            self.place = None;
        }
        found
    }

    /// Brings [`copies`](Self::copies) up to `now`, searching only where the
    /// last search does not stand any more.
    fn find_copies(&mut self, source: &dyn LiveConversations, now: Instant) -> Result<()> {
        let known = self.copies.len();
        self.copies.retain(|file| file.is_file());
        let stands = self.search.as_ref().is_some_and(|search| {
            search.rooted && now.saturating_duration_since(search.at) < SEARCH_EVERY
        });
        // One that went was moved or compressed, or is gone.
        if !stands || self.copies.len() < known {
            let rooted = source.root().is_dir();
            let found = source.records(&self.conversation_id);
            self.search = Some(Search {
                at: now,
                rooted,
                failed: found.as_ref().err().map(without_path),
            });
            match found {
                Ok(files) => self.copies = files,
                // The files known are still there to read.
                Err(_) if !self.copies.is_empty() => {}
                Err(err) => return Err(err),
            }
        }
        match &self.search {
            Some(Search {
                failed: Some(why), ..
            }) if self.copies.is_empty() => Err(Error::Refused(why.clone())),
            _ => Ok(()),
        }
    }

    fn read_on(&mut self, now: Instant) -> Result<Found> {
        let backend = Arc::clone(&self.backend);
        let source = source(&backend)?;
        self.find_copies(source, now)?;
        let reading = self.place.as_ref().map(|place| place.file.as_path());
        let Some(file) = last_written(&self.copies, reading).map(Path::to_path_buf) else {
            self.place = None;
            return Ok(Found::NoRecord);
        };
        let held = self.place.take().filter(|place| place.file == file);
        let mut afresh = held.is_none();
        let at_start = |file: PathBuf| {
            let reader = source.reader(&self.conversation_id, &file);
            Place::at_start_of(file, reader, self.most)
        };
        let mut place = held.unwrap_or_else(|| at_start(file));
        let failed = |file: &Path| {
            let file = file.to_path_buf();
            move |err: io::Error| Error::path("read", &file, err)
        };
        let meta = std::fs::metadata(&place.file).map_err(failed(&place.file))?;
        let stamp = Some((meta.len(), meta.modified().ok()));
        if !afresh && stamp == place.stamp {
            self.place = Some(place);
            return Ok(Found::Same);
        }
        if !afresh && !continues(&place, meta.len()).map_err(failed(&place.file))? {
            afresh = true;
            place = at_start(place.file);
        }
        let mut new: Vec<ConversationBlock> = Vec::new();
        let mut changed: Vec<ConversationBlock> = Vec::new();
        let mut changes = Vec::new();
        let Place {
            file,
            next,
            reader,
            window,
            pictures,
            changes: changed_files,
            ..
        } = &mut place;
        let read = lines::for_each_line_from(file, encoding_of(file), *next, |at, line| {
            reader.line(at, line, &mut changes);
            for change in changes.drain(..) {
                match change {
                    BlockChange::New(block) => {
                        changed_files.take(&block);
                        if !afresh {
                            new.push(block.clone());
                        }
                        window.push(block);
                    }
                    BlockChange::Changed(block) => {
                        changed_files.take(&block);
                        window.change(&block);
                        if afresh {
                            continue;
                        }
                        match new.iter_mut().rev().find(|given| given.id == block.id) {
                            Some(given) => *given = block,
                            None => changed.push(block),
                        }
                    }
                    BlockChange::Pictured { id, at } => {
                        pictures.insert(id, at);
                    }
                }
            }
            if reader.branched() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .map_err(failed(&place.file))?;
        if place.reader.branched() {
            // What was made of it stands no more. A new reader begins with
            // the way the conversation takes now.
            return self.read_on(now);
        }
        place.next.start += read.bytes;
        place.next.number += read.lines;
        place.mark = mark_before(&place.file, place.next.start).map_err(failed(&place.file))?;
        place.stamp = stamp;
        self.place = Some(place);
        Ok(if afresh {
            Found::Afresh
        } else if new.is_empty() && changed.is_empty() {
            Found::Same
        } else {
            Found::More { new, changed }
        })
    }
}

/// The blocks of conversation `conversation_id` just before block `before`,
/// at most `limit` of them and no more than a message holds, or `None` when
/// the conversation does not hold that block. Their tool calls carry their
/// results, which may be recorded after `before`.
///
/// # Errors
///
/// When the record cannot be read.
pub fn page(
    backend: &Arc<dyn AgentBackend>,
    conversation_id: &str,
    before: &str,
    limit: usize,
) -> Result<Option<ConversationPage>> {
    let source = source(backend)?;
    let copies = source.records(conversation_id)?;
    let Some(file) = last_written(&copies, None) else {
        return Ok(None);
    };
    let mut reader = source.reader(conversation_id, file);
    let mut window = Window::new(limit.clamp(1, CONVERSATION_BLOCKS));
    let mut reached = false;
    let mut changes = Vec::new();
    lines::for_each_line_from(file, encoding_of(file), LineAt::default(), |at, line| {
        reader.line(at, line, &mut changes);
        for change in changes.drain(..) {
            match change {
                BlockChange::New(block) if !reached => {
                    if block.id == before {
                        reached = true;
                    } else {
                        window.push(block);
                    }
                }
                BlockChange::New(_) | BlockChange::Pictured { .. } => {}
                BlockChange::Changed(block) => window.change(&block),
            }
        }
        if reached && !window.running() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .map_err(|err| Error::path("read", file, err))?;
    Ok(reached.then(|| ConversationPage {
        blocks: window.blocks.into(),
        has_earlier: window.has_earlier,
    }))
}

/// A conversation read from its start to its end.
#[derive(Debug)]
pub struct Whole {
    /// The record it was read from.
    pub file: PathBuf,
    /// Its blocks in order, each by its id with what was kept of it.
    pub blocks: Vec<(String, String)>,
}

/// The whole of conversation `conversation_id`, with what `keep` makes of each
/// block as the record leaves it, so that a long one is never held in full.
/// `None` when the agent has no record of it.
///
/// # Errors
///
/// When the record cannot be read.
pub fn whole(
    backend: &Arc<dyn AgentBackend>,
    conversation_id: &str,
    keep: &dyn Fn(&ConversationBlock) -> String,
) -> Result<Option<Whole>> {
    let source = source(backend)?;
    let copies = source.records(conversation_id)?;
    let Some(file) = last_written(&copies, None) else {
        return Ok(None);
    };
    let mut reader = source.reader(conversation_id, file);
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut changes = Vec::new();
    lines::for_each_line_from(file, encoding_of(file), LineAt::default(), |at, line| {
        reader.line(at, line, &mut changes);
        for change in changes.drain(..) {
            match change {
                BlockChange::New(block) => {
                    places.insert(block.id.clone(), blocks.len());
                    let kept = keep(&block);
                    blocks.push((block.id, kept));
                }
                BlockChange::Changed(block) => {
                    if let Some(&place) = places.get(&block.id) {
                        blocks[place].1 = keep(&block);
                    }
                }
                BlockChange::Pictured { .. } => {}
            }
        }
        ControlFlow::Continue(())
    })
    .map_err(|err| Error::path("read", file, err))?;
    Ok(Some(Whole {
        file: file.to_path_buf(),
        blocks,
    }))
}

fn source(backend: &Arc<dyn AgentBackend>) -> Result<&dyn LiveConversations> {
    backend
        .live_conversations()
        .ok_or_else(|| Error::backend(backend.id(), "read a live conversation"))
}

/// Which of a conversation's `copies` is its record: the one last written,
/// the longer of two written at once, and `reading` of two alike. A plain one
/// comes before a compressed one, which may still be being written.
fn last_written<'a>(copies: &'a [PathBuf], reading: Option<&Path>) -> Option<&'a Path> {
    let rank = |file: &Path| {
        let meta = std::fs::metadata(file).ok()?;
        Some((
            encoding_of(file) == Encoding::Plain,
            meta.modified().ok(),
            meta.len(),
        ))
    };
    copies
        .iter()
        .map(PathBuf::as_path)
        .max_by_key(|file| (rank(file), Some(*file) == reading))
}

/// `err` for the host's log, which agents can read: without the record's
/// path, which names the conversation. Every line about a conversation that
/// could not be read says why through this.
pub fn without_path(err: &Error) -> String {
    match err {
        Error::Path { action, source, .. } => {
            format!("could not {action} the agent's records: {source}")
        }
        other => other.to_string(),
    }
}

fn encoding_of(file: &Path) -> Encoding {
    file.file_name()
        .and_then(|name| name.to_str())
        .and_then(Encoding::split)
        .map_or(Encoding::Plain, |(_, encoding)| encoding)
}

/// Whether the file at `place`, `len` bytes long now, is the one read there
/// with nothing but more after it.
fn continues(place: &Place, len: u64) -> io::Result<bool> {
    Ok(encoding_of(&place.file) == Encoding::Plain
        && len >= place.next.start
        && mark_before(&place.file, place.next.start)? == place.mark)
}

/// The bytes of `file` just before `offset`; none for a compressed one,
/// whose offsets are not its own.
fn mark_before(file: &Path, offset: u64) -> io::Result<Vec<u8>> {
    if encoding_of(file) != Encoding::Plain {
        return Ok(Vec::new());
    }
    let from = offset.saturating_sub(MARK_BYTES);
    let mut opened = File::open(file)?;
    opened.seek(SeekFrom::Start(from))?;
    let mut mark = Vec::new();
    opened.take(offset - from).read_to_end(&mut mark)?;
    Ok(mark)
}

#[cfg(test)]
mod tests;
