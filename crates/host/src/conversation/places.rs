//! Where to begin to read a long record for a part of it.
//!
//! [`Places`] are kept by a reading from the record's start: one every few MB,
//! each with the reader as it stood there, and a number for the id of each
//! block. A block is then found by reading from the place before it.
//!
//! [`Back`] finds places where nothing is known: each further back from the
//! record's end, and the record's start last.
//!
//! Both are for a plain record. A compressed one is only read from its start.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io;
use std::ops::ControlFlow;
use std::path::Path;

use floti_protocol::channels::sessions::{BlockBody, ConversationBlock, ToolState};

use super::encoding_of;
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::{BlockChange, LineAt, LiveConversations, RecordReader};

/// How much of a record is read at a time.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sizes {
    /// A record up to this long is read from its start at once.
    pub short: u64,
    /// How much of a record's end is tried first. Each next try is four times
    /// as long.
    pub first_try: u64,
    /// How many blocks more than wanted a reading that began within the record
    /// has to find: the first may belong to lines before it.
    pub spare: usize,
    /// How far apart places are kept.
    pub places_every: u64,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            short: 4 * 1024 * 1024,
            first_try: 1024 * 1024,
            spare: 40,
            places_every: 4 * 1024 * 1024,
        }
    }
}

/// A line to read from, and the reader for it.
pub(super) struct Start {
    pub at: LineAt,
    pub reader: Box<dyn RecordReader>,
}

/// A place kept.
struct Kept {
    start: Start,
    /// How many blocks are before it.
    blocks: usize,
}

/// What a reading from a record's start keeps to find its parts again.
pub(super) struct Places {
    every: u64,
    kept: Vec<Kept>,
    /// About how much memory their readers take.
    held: usize,
    /// Each block's id, in order, as a number.
    blocks: Vec<u64>,
    /// The calls with no result yet.
    running: HashSet<u64>,
}

/// Where to read for some of the blocks.
pub(super) struct Near {
    pub start: Start,
    /// How many blocks are before it.
    pub before: usize,
    /// The blocks from there on, as far as they are wanted. What a reader finds
    /// besides was told before it.
    pub blocks: HashSet<u64>,
    /// The calls that have no result in the whole record.
    pub running: HashSet<u64>,
}

/// The number kept for the block `id`.
pub(super) fn number_of(id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn is_running(block: &ConversationBlock) -> bool {
    matches!(
        block.body,
        BlockBody::Tool {
            state: ToolState::Running,
            ..
        }
    )
}

impl Places {
    pub fn new(every: u64) -> Self {
        Self {
            every,
            kept: Vec::new(),
            held: 0,
            blocks: Vec::new(),
            running: HashSet::new(),
        }
    }

    /// The line `at` is read next, by `reader`.
    pub fn pass(&mut self, at: LineAt, reader: &dyn RecordReader) {
        let is_due =
            (self.kept.last()).is_none_or(|last| at.start - last.start.at.start >= self.every);
        if is_due {
            let reader = reader.fork();
            self.held += size_of_val(&*reader) + reader.bytes();
            self.kept.push(Kept {
                start: Start { at, reader },
                blocks: self.blocks.len(),
            });
        }
    }

    pub fn take(&mut self, change: &BlockChange) {
        match change {
            BlockChange::New(block) => {
                let number = number_of(&block.id);
                self.blocks.push(number);
                if is_running(block) {
                    self.running.insert(number);
                }
            }
            BlockChange::Changed(block) if !is_running(block) => {
                self.running.remove(&number_of(&block.id));
            }
            BlockChange::Changed(_) | BlockChange::Pictured { .. } => {}
        }
    }

    /// Where block `id` is among the blocks, or `None` where there is none.
    pub fn find(&self, id: &str) -> Option<usize> {
        let number = number_of(id);
        self.blocks.iter().rposition(|held| *held == number)
    }

    /// Where to read for the blocks from number `first` to number `last`.
    /// `None` where no place is kept.
    pub fn near(&self, first: usize, last: usize) -> Option<Near> {
        let after = self.kept.partition_point(|kept| kept.blocks <= first);
        let kept = self.kept.get(after.checked_sub(1)?)?;
        Some(Near {
            start: Start {
                at: kept.start.at,
                reader: kept.start.reader.fork(),
            },
            before: kept.blocks,
            blocks: self.blocks[kept.blocks..=last].iter().copied().collect(),
            running: self.running.clone(),
        })
    }

    /// About how much memory they take.
    pub fn bytes(&self) -> usize {
        size_of::<Kept>() * self.kept.len()
            + self.held
            + size_of::<u64>() * (self.blocks.len() + 2 * self.running.len())
    }
}

/// Starts ever further back from a record's end.
pub(super) struct Back<'a> {
    source: &'a dyn LiveConversations,
    conversation_id: &'a str,
    file: &'a Path,
    len: u64,
    /// How much of the end is tried next.
    length: u64,
    /// The last place tried, where its line's number was counted.
    counted: Option<LineAt>,
    ended: bool,
}

impl<'a> Back<'a> {
    pub fn new(
        source: &'a dyn LiveConversations,
        conversation_id: &'a str,
        file: &'a Path,
        sizes: Sizes,
    ) -> io::Result<Self> {
        let len = std::fs::metadata(file)?.len();
        let is_short = len <= sizes.short || encoding_of(file) != Encoding::Plain;
        Ok(Self {
            source,
            conversation_id,
            file,
            len,
            length: if is_short { len } else { sizes.first_try },
            counted: None,
            ended: false,
        })
    }

    /// The next place, or `None` after the record's start.
    pub fn next_start(&mut self) -> io::Result<Option<Start>> {
        while self.length < self.len {
            let from = self.len - self.length;
            self.length = self.length.saturating_mul(4);
            let Some(start) = lines::line_from(self.file, from, self.len)? else {
                // One line is longer than that.
                continue;
            };
            let number = if self.source.names_by_line() {
                match self.counted {
                    Some(at) => at.number - lines::count_lines(self.file, start, at.start)?,
                    None => lines::count_lines(self.file, 0, start)?,
                }
            } else {
                0
            };
            let at = LineAt { number, start };
            self.counted = Some(at);
            match (self.source).reader_at(self.conversation_id, self.file, at) {
                Some(reader) => return Ok(Some(Start { at, reader })),
                None => self.length = self.len,
            }
        }
        if std::mem::replace(&mut self.ended, true) {
            return Ok(None);
        }
        Ok(Some(Start {
            at: LineAt::default(),
            reader: self.source.reader(self.conversation_id, self.file),
        }))
    }
}

/// Reads plain or compressed `file` from `start` on until `each` breaks, and
/// gives it each change. Whether those changes say all there is to say.
pub(super) fn changes_from(
    file: &Path,
    start: Start,
    mut each: impl FnMut(BlockChange) -> ControlFlow<()>,
) -> io::Result<bool> {
    let Start { at, mut reader } = start;
    let mut changes = Vec::new();
    lines::for_each_line_from(file, encoding_of(file), at, |at, line| {
        reader.line(at, line, &mut changes);
        // The line is taken whole.
        let mut flow = ControlFlow::Continue(());
        for change in changes.drain(..) {
            if each(change).is_break() {
                flow = ControlFlow::Break(());
            }
        }
        flow
    })?;
    Ok(!reader.left_out())
}
