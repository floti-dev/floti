//! A conversation read from its agent's record while the agent writes it.
//!
//! [`Tail`] follows one conversation. Its record is read once for everybody in
//! the host that wants to know of it, line by line, and from then on only what
//! was added, keeping the latest blocks and how far it got ([`reading`]). Of a
//! long one the end is read first, and a part further back is read from a place
//! near it ([`places`]). The file is never held whole, however long the
//! conversation.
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
//! half a minute.
//!
//! What a line means is the backend's ([`crate::agent::live`]). [`page`]
//! reads the blocks before one a client has, and [`whole`] a conversation once
//! from start to end, for an agent.
//! [`watch`] says when a record may have grown.
//!
//! **Of a picture only its place in the record is kept** ([`PictureAt`]), for
//! every block of the conversation, so a client's request for one reads that
//! line or file and nothing else ([`picture`]).
//!
//! **Of an edit only its counts are kept**, for every block too ([`Change`]).

pub mod changes;
pub mod picture;
mod places;
mod reading;
mod watch;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_protocol::channels::sessions::{
    BlockBody, CONVERSATION_BLOCKS, ConversationBlock, ConversationPage, ConversationSnapshot,
    DiffHunk, EarlierWork, EditChange, FileEdit, ToolState,
};

use crate::agent::AgentBackend;
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::{BlockChange, LineAt, LiveConversations};
use crate::agent::pictures::PictureAt;
use crate::{Error, Result};

pub use changes::{Change, RecordStamp, Touched, edits_in};
pub use reading::{Found, Latest, Readings, Tail};
pub use watch::{RecordWatch, Watched};

use places::{Back, Sizes, Start};
use reading::Place;

/// The most bytes of blocks in one message: half a frame, which leaves the
/// rest for how they are encoded.
pub const MESSAGE_BYTES: usize = floti_protocol::MAX_FRAME_LEN as usize / 2;

/// How many of the bytes before the place a read got to are looked at again
/// before the next: enough to tell an agent's record from any other text.
const MARK_BYTES: u64 = 256;

/// What a block takes in a message besides its texts: its id, time and the
/// names of its fields.
const BLOCK_OVERHEAD: usize = 256;

/// What an edit, a hunk of one, a to-do, an artifact or a picture takes
/// besides its texts.
const PART_OVERHEAD: usize = 96;

/// What a line of a hunk takes besides its text.
const LINE_OVERHEAD: usize = 3;

/// About how many bytes `block` takes in a message.
pub(crate) fn weight(block: &ConversationBlock) -> usize {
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

pub(crate) fn edit_weight(edit: &FileEdit) -> usize {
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
/// is counted with what was before it, where it says that.
pub fn last_of(mut snapshot: ConversationSnapshot, most: usize) -> ConversationSnapshot {
    if snapshot.blocks.len() > most {
        if !snapshot.has_earlier {
            snapshot.before.get_or_insert_default();
        }
        let gone = snapshot.blocks.len() - most;
        for block in snapshot.blocks.drain(..gone) {
            if let Some(before) = &mut snapshot.before {
                count(before, &block);
            }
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
    /// Whether there are blocks before them.
    has_earlier: bool,
    /// How many blocks were let go.
    gone: usize,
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
            gone: 0,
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
                self.gone += 1;
                count(&mut self.before, &gone);
            }
        }
    }

    /// About how much memory its blocks take.
    fn bytes(&self) -> usize {
        self.bytes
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
    readings: &Readings,
    backend: &Arc<dyn AgentBackend>,
    conversation_id: &str,
    before: &str,
    limit: usize,
) -> Result<Option<ConversationPage>> {
    let most = limit.clamp(1, CONVERSATION_BLOCKS);
    let known = |place: &Place| {
        let Some(at) = place.places.find(before) else {
            return Some(None);
        };
        let near = place.places.near(at.saturating_sub(most + 1), at)?;
        Some(Some((place.file.clone(), near)))
    };
    let known = (readings.held(backend.id(), conversation_id))
        .and_then(|reading| reading.with_whole(known)?);
    if let Some(known) = known {
        let Some((file, near)) = known else {
            return Ok(None);
        };
        let mut page = Page::new(before, most);
        page.window.has_earlier = near.before > 0;
        page.known = Some((near.blocks, near.running));
        return page
            .read(&file, near.start)
            .map_err(|err| Error::path("read", &file, err));
    }
    let sizes = readings.sizes();
    from_ever_further_back(backend, conversation_id, sizes, |file, start| {
        let is_within = start.at.start > 0;
        let mut page = Page::new(before, most);
        page.window.has_earlier = is_within;
        page.spare = if is_within { sizes.spare } else { 0 };
        page.read(file, start)
    })
}

/// A page being read.
struct Page<'a> {
    before: &'a str,
    window: Window,
    /// How many blocks it has to have let go of.
    spare: usize,
    /// The blocks there are from where it begins, and the calls that never
    /// had a result, where the whole record was read.
    known: Option<(HashSet<u64>, HashSet<u64>)>,
}

impl<'a> Page<'a> {
    fn new(before: &'a str, most: usize) -> Self {
        Self {
            before,
            window: Window::new(most),
            spare: 0,
            known: None,
        }
    }

    /// Reads it from `start` of `file`. `None` where `before` is not there, or
    /// what comes before the start is needed to tell.
    fn read(mut self, file: &Path, start: Start) -> io::Result<Option<ConversationPage>> {
        let mut reached = false;
        let is_all = places::changes_from(file, start, |change| {
            match change {
                BlockChange::New(block) if !reached => {
                    let number = places::number_of(&block.id);
                    let is_there =
                        (self.known.as_ref()).is_none_or(|(blocks, _)| blocks.contains(&number));
                    if block.id == self.before {
                        reached = true;
                    } else if is_there {
                        self.window.push(block);
                    }
                }
                BlockChange::New(_) | BlockChange::Pictured { .. } => {}
                BlockChange::Changed(block) => self.window.change(&block),
            }
            if reached && !self.waits() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        Ok(
            (reached && is_all && self.window.gone >= self.spare).then(|| ConversationPage {
                blocks: self.window.blocks.into(),
                has_earlier: self.window.has_earlier,
            }),
        )
    }

    /// Whether the result of one of its calls is still to come.
    fn waits(&self) -> bool {
        let never = |block: &ConversationBlock| {
            (self.known.as_ref())
                .is_some_and(|(_, running)| running.contains(&places::number_of(&block.id)))
        };
        let mut blocks = self.window.blocks.iter();
        blocks.any(|block| places::is_running(block) && !never(block))
    }
}

/// Where picture `index` of block `block` of conversation `conversation_id`
/// is, and the record it is in or named by. `None` when the conversation holds
/// no such picture.
///
/// # Errors
///
/// When the record cannot be read.
pub fn picture_in(
    readings: &Readings,
    backend: &Arc<dyn AgentBackend>,
    conversation_id: &str,
    block: &str,
    index: usize,
) -> Result<Option<(PathBuf, PictureAt)>> {
    let known = |place: &Place| {
        let at = place.pictures.get(block)?.get(index)?;
        Some((place.file.clone(), at.clone()))
    };
    let known = (readings.held(backend.id(), conversation_id))
        .and_then(|reading| reading.with_whole(known));
    if let Some(known) = known {
        return Ok(known);
    }
    from_ever_further_back(backend, conversation_id, readings.sizes(), |file, start| {
        let mut found = None;
        places::changes_from(file, start, |change| {
            if let BlockChange::Pictured { id, at } = change
                && id == block
            {
                found = at.into_iter().nth(index);
            }
            ControlFlow::Continue(())
        })?;
        Ok(found.map(|at| (file.to_path_buf(), at)))
    })
}

/// What `read` finds of conversation `conversation_id` in its record, from a
/// start near the record's end, then from ones further back until it finds
/// something, and from the record's start last.
fn from_ever_further_back<R>(
    backend: &Arc<dyn AgentBackend>,
    conversation_id: &str,
    sizes: Sizes,
    mut read: impl FnMut(&Path, Start) -> io::Result<Option<R>>,
) -> Result<Option<R>> {
    let source = source(backend)?;
    let copies = source.records(conversation_id)?;
    let Some(file) = last_written(&copies, None) else {
        return Ok(None);
    };
    let mut look = || {
        let mut back = Back::new(source, conversation_id, file, sizes)?;
        while let Some(start) = back.next_start()? {
            if let Some(found) = read(file, start)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    };
    look().map_err(|err| Error::path("read", file, err))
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

/// The bytes of `file` just before `offset`; none for a compressed one,
/// whose offsets are not its own.
pub(crate) fn mark_before(file: &Path, offset: u64) -> io::Result<Vec<u8>> {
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
