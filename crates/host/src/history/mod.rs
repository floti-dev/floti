//! History and the transcript archive, in `floti.db`, built from each
//! backend's own history ([`HistorySource`]) and nothing else.
//!
//! - [`index`]: the history index, the conversations and their prompts.
//! - [`archive`]: the transcript archive, the conversations kept after the
//!   agent deletes them, under a ceiling.
//! - [`command_use`]: how much each of an agent's commands is used.
//! - [`reading`]: how a record that grew is read on from where it was left.
//!
//! [`index_history`] is one pass over one backend's history into both, and
//! touches no other backend's rows. A pass
//! reads the agent's prompt record, where it keeps one, and its transcripts
//! without holding the store, then writes what it read in its own
//! transactions. Only what the prompt record and each transcript gained since
//! the last pass is read, where that can be told ([`reading`]); nothing in the
//! agent's folder is ever written.

pub mod archive;
pub mod command_use;
pub mod index;
pub mod reading;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::Instant;

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::{
    ArchiveMessage, ArchiveRole, ArchiveStats, HistorySummary,
};
use rusqlite::{Connection, params};

use crate::agent::{HistorySource, Whereabouts};
use crate::conversation::without_path;
use crate::store::Store;
use crate::{Error, Result};

use archive::ArchiveInput;
use index::{HistoryIndex, IndexInput, PromptLine, TranscriptFile, UNKNOWN_FOLDER};
use reading::{Reading, Readings};

/// A failed statement as an error naming what the host was doing.
pub(crate) fn sql(action: &'static str) -> impl FnOnce(rusqlite::Error) -> Error {
    move |err| Error::io(action, std::io::Error::other(err))
}

/// What a pass left the index and the archive holding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indexed {
    pub summary: HistorySummary,
    pub stats: ArchiveStats,
}

/// What the index and the archive hold now, without a pass: every
/// backend's, with `backend`'s record as the one it was fed from.
pub fn read_indexed(conn: &Connection, backend: &BackendId) -> Result<Indexed> {
    let index = HistoryIndex::new(conn, backend);
    let record = index.last_record()?.unwrap_or_default();
    Ok(Indexed {
        summary: index.summary(&record)?,
        stats: archive::read_stats(conn, archive::ceiling(conn)?)?,
    })
}

/// Whether a recorded folder is still a folder.
pub fn directory_exists(folder: &str) -> bool {
    Path::new(folder).is_dir()
}

/// The folder Floti launched each of `backend`'s conversations in, by the
/// conversation's id lower-cased: its first session's `cwd`, as a resume runs
/// in that same folder. For an agent whose transcript records no folder
/// (Antigravity's), this is the folder history records for it; one Floti did
/// not launch has none, and is listed under [`UNKNOWN_FOLDER`].
fn launched_folders(conn: &Connection, backend: &BackendId) -> Result<HashMap<String, String>> {
    let mut statement = conn
        .prepare(
            "SELECT lower(conversation), cwd FROM (
               SELECT claude_session_id AS conversation, cwd, id, backend FROM sessions
               UNION ALL
               SELECT last_claude_session_id, cwd, id, backend FROM sessions)
             WHERE conversation IS NOT NULL AND cwd <> ''
               AND coalesce(backend, 'claude-code') = ?1
             ORDER BY id DESC",
        )
        .map_err(sql("read the folders sessions ran in"))?;
    let rows = statement
        .query_map([backend.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the folders sessions ran in"))?;
    // Newest first, so the oldest row of a conversation is the one kept.
    Ok(rows.into_iter().collect())
}

/// The folders Floti launched one backend's conversations in, read from the
/// store the first time a pass needs one, and only then.
struct Launched<'b> {
    backend: &'b BackendId,
    folders: Option<HashMap<String, String>>,
}

impl<'b> Launched<'b> {
    fn new(backend: &'b BackendId) -> Self {
        Self {
            backend,
            folders: None,
        }
    }

    /// The folder Floti first launched conversation `id` in, if it did.
    fn folder<S: Deref<Target = Store>>(
        &mut self,
        lock: &impl Fn() -> S,
        id: &str,
    ) -> Result<Option<String>> {
        if self.folders.is_none() {
            self.folders = Some(launched_folders(lock().connection(), self.backend)?);
        }
        Ok(self
            .folders
            .as_ref()
            .and_then(|folders| folders.get(&id.to_lowercase()).cloned()))
    }
}

/// Where sessions ran and `backend`'s conversations are, by the store in
/// `file`, read on a connection of its own.
pub fn whereabouts(file: &Path, backend: &BackendId) -> Result<Whereabouts> {
    let read = |what, query: &str, params: &[&dyn rusqlite::ToSql]| {
        let conn = crate::store::reader(file)?;
        let mut statement = conn.prepare(query).map_err(sql(what))?;
        statement
            .query_map(params, |row| row.get::<_, String>(0))
            .and_then(|rows| rows.map(|row| row.map(PathBuf::from)).collect())
            .map_err(sql(what))
    };
    Ok(Whereabouts {
        folders: read(
            "read the folders sessions ran in",
            "SELECT cwd FROM sessions WHERE cwd <> ''
             UNION SELECT project FROM history_sessions WHERE project <> ''
             UNION SELECT path FROM projects",
            &[],
        )?,
        records: read(
            "read the files conversations are in",
            "SELECT transcript_file FROM history_sessions
             WHERE backend = ?1 AND transcript_file IS NOT NULL",
            &[&backend.as_str()],
        )?,
        ran: !read(
            "read whether a session ran on it",
            "SELECT backend FROM sessions WHERE backend = ?1 LIMIT 1",
            &[&backend.as_str()],
        )?
        .is_empty(),
    })
}

/// `backend`'s conversations the index lists under no known folder
/// ([`UNKNOWN_FOLDER`]), by id lower-cased.
fn unplaced(conn: &Connection, backend: &BackendId) -> Result<BTreeSet<String>> {
    let mut statement = conn
        .prepare(
            "SELECT lower(session_id) FROM history_sessions WHERE backend = ?1 AND project = ?2",
        )
        .map_err(sql("read the sessions with no folder"))?;
    statement
        .query_map(params![backend.as_str(), UNKNOWN_FOLDER], |row| row.get(0))
        .and_then(Iterator::collect::<rusqlite::Result<BTreeSet<String>>>)
        .map_err(sql("read the sessions with no folder"))
}

/// A transcript read this pass, to be archived.
struct Tail {
    session_id: String,
    file: String,
    bytes: u64,
    messages: Vec<ArchiveMessage>,
    /// `messages` are only what the transcript gained.
    added: bool,
    /// Messages an earlier pass archived that the transcript takes back.
    taken_back: Vec<String>,
    /// Where to go on from, and the folder its prompts are under.
    reading: Option<(Reading, Option<String>)>,
}

/// One pass over each backend's history in `sources`, each on its own: a
/// pass that fails is logged, and the passes after it still run. Answers
/// the first error a pass gave or a backend's history named, if any.
pub fn index_every<S: Deref<Target = Store>>(
    lock: impl Fn() -> S,
    readings: &Readings,
    sources: &[(&dyn HistorySource, &BackendId)],
    keep_going: &dyn Fn() -> bool,
) -> Option<String> {
    let mut first = None;
    for &(source, backend) in sources {
        let error = match index_history(&lock, readings, source, backend, keep_going) {
            Ok(indexed) => indexed.summary.error,
            Err(err) => {
                let why = without_path(&err);
                crate::log_line!("floti host: {backend}'s history was not indexed: {why}");
                Some(err.to_string())
            }
        };
        first = first.or(error);
    }
    first
}

/// One pass over `source`, `backend`'s history, into the index and the
/// archive in the store `lock` opens.
///
/// Where the backend keeps a prompt record, the index is fed what the record
/// gained since its cursor, and every conversation it names is a session,
/// whether or not its transcript survives. Where it keeps none, every
/// conversation with a transcript is a session and its prompts are what its
/// transcript says the person submitted. Either way a transcript is read
/// again, for its messages for the archive, only when it changed size since
/// the last pass, and then from where `readings` left it
/// ([`HistorySource::read_on`]), or when it is listed under no folder and the agent's
/// records or Floti's own session row have named its folder since (a pass can read a new
/// conversation before the hook's record has reached its row), and a
/// conversation whose transcript has gone stays in
/// both, marked as no longer on disk. When the transcripts cannot be listed
/// at all, nothing indexed is touched and the summary says why.
///
/// The store is held only to write, and for one transcript's messages at a
/// time, so a first pass over a long history does not keep sessions waiting
/// on it. `keep_going` is asked between transcripts: once it says no, the
/// pass writes nothing more and returns what is indexed, and the next pass
/// carries on from there, because a transcript's cursor moves only with its
/// messages.
pub fn index_history<S: Deref<Target = Store>>(
    lock: impl Fn() -> S,
    readings: &Readings,
    source: &dyn HistorySource,
    backend: &BackendId,
    keep_going: &dyn Fn() -> bool,
) -> Result<Indexed> {
    readings.forget_quiet(Instant::now());
    let listed = match source.listed() {
        Ok(listed) => listed,
        Err(err) => {
            let store = lock();
            let mut indexed = read_indexed(store.connection(), backend)?;
            indexed.summary.error = Some(err.to_string());
            return Ok(indexed);
        }
    };
    let cursors = archive::indexed_files(lock().connection(), backend)?;
    // Read before the transcripts are listed, as today's app does: a prompt
    // appended in between finds its transcript on this pass or the next.
    let recorded = match source.prompt_record() {
        Some(record) => {
            let file = record.prompt_file().display().to_string();
            let cursor = {
                let store = lock();
                HistoryIndex::new(store.connection(), backend).cursor(&file)?
            };
            Some((file, record.prompts_since(cursor)))
        }
        None => None,
    };

    let mut transcripts = BTreeMap::new();
    let mut replaced = BTreeSet::new();
    let mut lines = Vec::new();
    let mut tails = Vec::new();
    let mut record = None;
    let mut launched = Launched::new(backend);
    let unplaced = match recorded {
        Some(_) => BTreeSet::new(),
        None => unplaced(lock().connection(), backend)?,
    };
    for found in listed {
        if !keep_going() {
            return read_indexed(lock().connection(), backend);
        }
        let Ok(meta) = std::fs::metadata(&found.file) else {
            continue;
        };
        let file = found.file.display().to_string();
        let bytes = meta.len();
        let stamp = (bytes, meta.modified().ok());
        if readings.failed(&found.file, stamp) {
            continue;
        }
        record = record.or_else(|| {
            source
                .transcripts_dir()
                .or_else(|| found.file.parent()?.parent().map(Path::to_path_buf))
                .map(|folder| folder.display().to_string())
        });
        transcripts.insert(
            found.id.clone(),
            TranscriptFile {
                file: file.clone(),
                bytes,
            },
        );
        let cursor = cursors.get(&file).copied();
        let unchanged = cursor == Some(bytes);
        if unchanged {
            // Listed under no folder, and one is known now: the agent's
            // records or Floti's row named it after the pass that read it.
            let placed_since = unplaced.contains(&found.id.to_lowercase())
                && (found.folder.is_some() || launched.folder(&lock, &found.id)?.is_some());
            if !placed_since {
                continue;
            }
        }
        // One placed since is read whole, to list every prompt under it.
        let held = readings.take(&found.file, cursor).filter(|_| !unchanged);
        let held_project = held.as_ref().and_then(|held| held.project.clone());
        let mut read = source.read_on(&found, held.map(|held| held.reading))?;
        let mut project = None;
        if let Some(given) = &read {
            project = match &given.folder {
                Some(folder) => Some(folder.clone()),
                None => launched.folder(&lock, &found.id)?,
            };
            // Its prompts are all indexed under one folder, so another one
            // now is all of them again.
            if given.added && recorded.is_none() && project != held_project {
                read = source.read_on(&found, None)?;
            }
        }
        let Some(read) = read else {
            transcripts.remove(&found.id);
            readings.fail(&found.file, stamp);
            continue;
        };
        // With a prompt record the transcript is read for the archive only.
        if recorded.is_none() {
            if !read.added {
                replaced.insert(found.id.clone());
            }
            // A conversation whose folder nobody recorded is still listed,
            // under a folder not known.
            let folder = project.as_deref().unwrap_or(UNKNOWN_FOLDER);
            lines.extend(
                read.messages
                    .iter()
                    .filter(|message| message.role == ArchiveRole::User)
                    .map(|message| PromptLine {
                        session_id: found.id.clone(),
                        project: folder.to_owned(),
                        at: message.at,
                        text: message.text.clone(),
                    }),
            );
        }
        tails.push(Tail {
            session_id: found.id,
            file,
            bytes,
            messages: read.messages,
            added: read.added,
            taken_back: read.taken_back,
            reading: read.reading.map(|reading| (reading, project)),
        });
    }

    let summary = {
        let store = lock();
        let index = HistoryIndex::new(store.connection(), backend);
        let none_replaced = BTreeSet::new();
        let transcript_record: String;
        let input = match &recorded {
            Some((file, tail)) => IndexInput {
                record: file,
                bytes: tail.bytes,
                reset: tail.reset,
                replaced: &none_replaced,
                lines: &tail.lines,
                transcripts: &transcripts,
                directory_exists: &directory_exists,
                error: tail.error.clone(),
            },
            None => {
                let record = match record {
                    Some(record) => record,
                    None => index.last_record()?.unwrap_or_default(),
                };
                transcript_record = record;
                IndexInput {
                    record: &transcript_record,
                    bytes: transcripts
                        .values()
                        .map(|transcript| transcript.bytes)
                        .sum(),
                    reset: false,
                    replaced: &replaced,
                    lines: &lines,
                    transcripts: &transcripts,
                    directory_exists: &directory_exists,
                    error: None,
                }
            }
        };
        let summary = index.index(&input)?;
        if index.took_prompts() {
            store.took_prompts();
        }
        summary
    };
    for tail in tails {
        if !keep_going() {
            break;
        }
        archive::archive_transcript(
            lock().connection(),
            &ArchiveInput {
                backend,
                file: &tail.file,
                session_id: &tail.session_id,
                bytes: tail.bytes,
                messages: &tail.messages,
                // What was added says nothing of the messages before it.
                branches: !tail.added && source.branches(),
                taken_back: &tail.taken_back,
            },
        )?;
        if let Some((reading, project)) = tail.reading {
            readings.keep(reading, tail.bytes, project);
        }
    }
    let store = lock();
    let conn = store.connection();
    let on_disk: BTreeSet<&String> = transcripts
        .values()
        .map(|transcript| &transcript.file)
        .collect();
    archive::forget_files(conn, cursors.keys().filter(|file| !on_disk.contains(file)))?;
    let ceiling = archive::ceiling(conn)?;
    archive::evict_to_ceiling(conn, ceiling)?;
    Ok(Indexed {
        summary,
        stats: archive::read_stats(conn, ceiling)?,
    })
}

#[cfg(test)]
mod tests;
