//! What a conversation changed in files, by its agent's record.
//!
//! The reading of a conversation keeps every edit in it as a [`Change`]: which
//! file and how many lines, and not the lines, which [`edits_in`] reads from
//! the record again when somebody looks at them.

use std::collections::{HashMap, HashSet};
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use floti_protocol::channels::sessions::{
    BlockBody, ConversationBlock, EditChange, FileEdit, ToolState,
};
use serde::{Deserialize, Serialize};

use super::places::{self, Near, Start};
use super::reading::Place;
use super::{Readings, from_ever_further_back};
use crate::agent::AgentBackend;
use crate::agent::live::BlockChange;
use crate::{Error, Result};

/// What one tool call changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The call's block.
    pub block: String,
    /// When it was recorded, in epoch milliseconds.
    pub at: u64,
    pub edits: Vec<Touched>,
}

/// One file a call changed, without its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Touched {
    /// As the agent named it.
    pub path: String,
    pub change: EditChange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<String>,
    pub added: u32,
    pub removed: u32,
}

/// A record's file as it was when it was read to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordStamp {
    pub file: PathBuf,
    pub len: u64,
    pub modified: Option<SystemTime>,
}

impl RecordStamp {
    /// `file` as it is now, or `None` where it cannot be looked at.
    pub fn of(file: &Path) -> Option<Self> {
        let meta = std::fs::metadata(file).ok()?;
        Some(Self {
            file: file.to_path_buf(),
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// The files `block` changed: none unless it is a call that is done.
fn edits_of(block: &ConversationBlock) -> &[FileEdit] {
    match &block.body {
        BlockBody::Tool {
            state: ToolState::Done,
            edits,
            ..
        } => edits,
        _ => &[],
    }
}

/// The changes of a conversation, in the order their calls were made.
#[derive(Default)]
pub(super) struct Changes {
    all: Vec<Change>,
    /// Where each block's is in `all`.
    places: HashMap<String, usize>,
}

impl Changes {
    pub(super) fn all(&self) -> &[Change] {
        &self.all
    }

    /// Takes a block as it is told, or told again.
    pub(super) fn take(&mut self, block: &ConversationBlock) {
        let edits = edits_of(block);
        if edits.is_empty() {
            return;
        }
        let change = Change {
            block: block.id.clone(),
            at: block.at,
            edits: edits
                .iter()
                .map(|edit| Touched {
                    path: edit.path.clone(),
                    change: edit.change,
                    moved_to: edit.moved_to.clone(),
                    added: edit.added,
                    removed: edit.removed,
                })
                .collect(),
        };
        if let Some(&place) = self.places.get(&block.id) {
            self.all[place] = change;
        } else {
            self.places.insert(block.id.clone(), self.all.len());
            self.all.push(change);
        }
    }
}

/// What each of the blocks `wanted` of conversation `conversation_id` changed,
/// with its lines, by the block's id. One the record does not hold is not
/// there.
///
/// # Errors
///
/// When the record cannot be read.
pub fn edits_in(
    readings: &Readings,
    backend: &Arc<dyn AgentBackend>,
    conversation_id: &str,
    wanted: &HashSet<String>,
) -> Result<HashMap<String, Vec<FileEdit>>> {
    let known = (readings.held(backend.id(), conversation_id))
        .and_then(|reading| reading.with_whole(|place| near_each(place, wanted))?);
    let mut found = HashMap::new();
    if let Some((file, starts)) = known {
        for (block, near) in starts {
            if !found.contains_key(&block) {
                read_edits(&file, near.start, wanted, &mut found, |found| {
                    found.contains_key(&block)
                })
                .map_err(|err| Error::path("read", &file, err))?;
            }
        }
        return Ok(found);
    }
    from_ever_further_back(backend, conversation_id, readings.sizes(), |file, start| {
        found.clear();
        read_edits(file, start, wanted, &mut found, |found| {
            found.len() == wanted.len()
        })?;
        Ok((found.len() == wanted.len()).then_some(()))
    })?;
    Ok(found)
}

/// The record `place` is of, and where to read it for each of `wanted` that
/// changed files, in their order. `None` where no place is kept.
fn near_each(place: &Place, wanted: &HashSet<String>) -> Option<(PathBuf, Vec<(String, Near)>)> {
    let mut all: Vec<(usize, &String)> = wanted
        .iter()
        .filter(|block| place.changes.places.contains_key(*block))
        .filter_map(|block| Some((place.places.find(block)?, block)))
        .collect();
    all.sort_unstable();
    let starts = all
        .into_iter()
        .map(|(at, block)| Some((block.clone(), place.places.near(at, at)?)))
        .collect::<Option<_>>()?;
    Some((place.file.clone(), starts))
}

/// Adds the edits of each of `wanted` it meets in `file` from `start` on to
/// `found`, until that `is_enough`.
fn read_edits(
    file: &Path,
    start: Start,
    wanted: &HashSet<String>,
    found: &mut HashMap<String, Vec<FileEdit>>,
    is_enough: impl Fn(&HashMap<String, Vec<FileEdit>>) -> bool,
) -> io::Result<()> {
    places::changes_from(file, start, |change| {
        if let BlockChange::New(block) | BlockChange::Changed(block) = change
            && wanted.contains(&block.id)
            && !edits_of(&block).is_empty()
        {
            let edits = edits_of(&block).to_vec();
            found.insert(block.id, edits);
        }
        if is_enough(found) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .map(drop)
}
