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
//! What a line means is the backend's ([`crate::agent::live`]). [`page`]
//! reads a conversation once for the blocks before one a client has.
//! [`watch`] says when a record may have grown.

mod watch;

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use floti_protocol::channels::sessions::{
    BlockBody, CONVERSATION_BLOCKS, ConversationBlock, ConversationPage, ToolState,
};

use crate::agent::AgentBackend;
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::{BlockChange, LiveConversations, RecordReader};
use crate::{Error, Result};

pub use watch::RecordWatch;

/// The most bytes of blocks in one message: half a frame, which leaves the
/// rest for how they are encoded.
pub const MESSAGE_BYTES: usize = floti_protocol::MAX_FRAME_LEN as usize / 2;

/// How many of the bytes before the place a read got to are looked at again
/// before the next: enough to tell an agent's record from any other text.
const MARK_BYTES: u64 = 256;

/// What a block takes in a message besides its texts: its id, time and the
/// names of its fields.
const BLOCK_OVERHEAD: usize = 256;

/// About how many bytes `block` takes in a message.
fn weight(block: &ConversationBlock) -> usize {
    let texts = match &block.body {
        BlockBody::User { text } | BlockBody::Assistant { text } | BlockBody::Thinking { text } => {
            text.len()
        }
        BlockBody::Tool {
            name,
            summary,
            output,
            ..
        } => name.len() + summary.len() + output.as_ref().map_or(0, |output| output.text.len()),
    };
    BLOCK_OVERHEAD + block.id.len() + texts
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

/// The latest blocks of a conversation, as many as `most` and one message
/// allow.
struct Window {
    most: usize,
    blocks: VecDeque<ConversationBlock>,
    bytes: usize,
    /// Whether an earlier block was let go.
    has_earlier: bool,
}

impl Window {
    fn new(most: usize) -> Self {
        Self {
            most,
            blocks: VecDeque::new(),
            bytes: 0,
            has_earlier: false,
        }
    }

    fn push(&mut self, block: ConversationBlock) {
        self.bytes += weight(&block);
        self.blocks.push_back(block);
        self.fit();
    }

    /// Puts `block` in the place of the one with its id, if it is still here.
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
        }
    }

    fn fit(&mut self) {
        while self.blocks.len() > self.most || (self.bytes > MESSAGE_BYTES && self.blocks.len() > 1)
        {
            if let Some(gone) = self.blocks.pop_front() {
                self.bytes -= weight(&gone);
                self.has_earlier = true;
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
    /// The byte after the last line read.
    offset: u64,
    /// How many lines are before it.
    lines: usize,
    /// The bytes just before it, as they were read.
    mark: Vec<u8>,
    /// The file's length and time when it was read to its end.
    stamp: Option<(u64, Option<SystemTime>)>,
    reader: Box<dyn RecordReader>,
    window: Window,
}

impl Place {
    fn at_start_of(file: PathBuf, reader: Box<dyn RecordReader>) -> Self {
        Self {
            file,
            offset: 0,
            lines: 0,
            mark: Vec::new(),
            stamp: None,
            reader,
            window: Window::new(CONVERSATION_BLOCKS),
        }
    }
}

/// One conversation, followed.
pub struct Tail {
    backend: Arc<dyn AgentBackend>,
    conversation_id: String,
    place: Option<Place>,
}

impl Tail {
    /// Conversation `conversation_id` of `backend`, not read yet.
    pub fn new(backend: Arc<dyn AgentBackend>, conversation_id: String) -> Self {
        Self {
            backend,
            conversation_id,
            place: None,
        }
    }

    pub fn conversation_id(&self) -> &str {
        &self.conversation_id
    }

    /// The record it reads, once it has read one.
    pub fn file(&self) -> Option<&Path> {
        self.place.as_ref().map(|place| place.file.as_path())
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

    /// Reads what the record has now that it did not at the last read.
    ///
    /// # Errors
    ///
    /// When the record cannot be found out or read. The next read starts
    /// from the record's start.
    pub fn read(&mut self) -> Result<Found> {
        let found = self.read_on();
        if found.is_err() {
            self.place = None;
        }
        found
    }

    fn read_on(&mut self) -> Result<Found> {
        let backend = Arc::clone(&self.backend);
        let source = source(&backend)?;
        if self
            .place
            .as_ref()
            .is_some_and(|place| !place.file.is_file())
        {
            // Moved or compressed since, or gone.
            self.place = None;
        }
        let mut afresh = self.place.is_none();
        let mut place = match self.place.take() {
            Some(place) => place,
            None => match source.record(&self.conversation_id)? {
                Some(file) => Place::at_start_of(file, source.reader(&self.conversation_id)),
                None => return Ok(Found::NoRecord),
            },
        };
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
            place = Place::at_start_of(place.file, source.reader(&self.conversation_id));
        }
        let mut new: Vec<ConversationBlock> = Vec::new();
        let mut changed: Vec<ConversationBlock> = Vec::new();
        let mut changes = Vec::new();
        let (reader, window) = (&mut place.reader, &mut place.window);
        let read = lines::for_each_line_from(
            &place.file,
            encoding_of(&place.file),
            place.offset,
            place.lines,
            |at, line| {
                reader.line(at, line, &mut changes);
                for change in changes.drain(..) {
                    match change {
                        BlockChange::New(block) => {
                            if !afresh {
                                new.push(block.clone());
                            }
                            window.push(block);
                        }
                        BlockChange::Changed(block) => {
                            window.change(&block);
                            if afresh {
                                continue;
                            }
                            match new.iter_mut().rev().find(|given| given.id == block.id) {
                                Some(given) => *given = block,
                                None => changed.push(block),
                            }
                        }
                    }
                }
                ControlFlow::Continue(())
            },
        )
        .map_err(failed(&place.file))?;
        place.offset += read.bytes;
        place.lines += read.lines;
        place.mark = mark_before(&place.file, place.offset).map_err(failed(&place.file))?;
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
    let Some(file) = source.record(conversation_id)? else {
        return Ok(None);
    };
    let mut reader = source.reader(conversation_id);
    let mut window = Window::new(limit.clamp(1, CONVERSATION_BLOCKS));
    let mut reached = false;
    let mut changes = Vec::new();
    lines::for_each_line_from(&file, encoding_of(&file), 0, 0, |at, line| {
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
                BlockChange::New(_) => {}
                BlockChange::Changed(block) => window.change(&block),
            }
        }
        if reached && !window.running() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .map_err(|err| Error::path("read", &file, err))?;
    Ok(reached.then(|| ConversationPage {
        blocks: window.blocks.into(),
        has_earlier: window.has_earlier,
    }))
}

fn source(backend: &Arc<dyn AgentBackend>) -> Result<&dyn LiveConversations> {
    backend
        .live_conversations()
        .ok_or_else(|| Error::backend(backend.id(), "read a live conversation"))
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
        && len >= place.offset
        && mark_before(&place.file, place.offset)? == place.mark)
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
