//! The transcript archive: the conversations out of an agent's transcripts,
//! kept in `floti.db` after the agent deletes them.
//!
//! Read-only towards the agent's folder without exception: the only thing
//! done with a transcript is reading it and storing what was read. Every
//! message is keyed by its own `uuid`, so a fork that copies its parent's
//! rows into a second transcript stores each once, and offering a transcript
//! again is harmless.
//!
//! The ceiling drops whole conversations, oldest last message first, and
//! keeps their row as `evicted`: "Floti had this and dropped it to stay under
//! your limit" is a different fact from "this was gone before Floti saw it",
//! and it is what stops the next pass archiving it again.
//!
//! A body longer than [`COMPRESS_ABOVE_BYTES`] is stored as raw deflate
//! when that makes it shorter, and as read otherwise: raw deflate on a short
//! string comes out longer than the input, because the Huffman table has to
//! go somewhere. `compressed` says which, and `stored_bytes` is what the row
//! takes in the database, which is what the ceiling is measured on. A body
//! that cannot be inflated reads as empty text: it is one message of one
//! conversation, and failing the read would lose the rest with it.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::io::{Read as _, Write as _};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::{
    ArchiveMessage, ArchiveRole, ArchiveSessionState, ArchiveStats, ArchivedConversation,
    HistoryMatchLine,
};
use rusqlite::{Connection, OptionalExtension, params};

use super::index::{to_i64, to_u32, to_u64};
use super::sql;
use crate::Result;

/// The `app_settings` key holding the ceiling, as today's settings name it.
pub const CEILING_SETTING: &str = "transcriptArchiveMaxBytes";

/// The ceiling when none is set: 1 GiB.
pub const DEFAULT_CEILING: u64 = 1024 * 1024 * 1024;

/// The smallest and largest ceiling a setting may name.
pub const CEILING_RANGE: std::ops::RangeInclusive<u64> = 1024..=64 * 1024 * 1024 * 1024;

/// One transcript's messages, to be archived.
pub struct ArchiveInput<'a> {
    /// The backend whose history the transcript is.
    pub backend: &'a BackendId,
    /// The transcript they were read from; also the cursor's key.
    pub file: &'a str,
    /// The conversation they belong to.
    pub session_id: &'a str,
    /// The transcript's size when it was read.
    pub bytes: u64,
    /// Its messages in order: every one it holds now, or only those it
    /// gained since the last pass, in which case `branches` is false.
    pub messages: &'a [ArchiveMessage],
    /// Its conversation can go back and on another way
    /// ([`HistorySource::branches`](crate::agent::HistorySource::branches)):
    /// a stored message that is not among these is no longer part of it.
    pub branches: bool,
    /// Messages stored of it that it takes back, by `uuid`.
    pub taken_back: &'a [String],
}

/// What archiving one transcript did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveWrite {
    /// Messages added. A message already stored is not counted.
    pub messages: u64,
    /// Bytes those messages take in the database.
    pub stored_bytes: u64,
    /// True when the conversation is one the ceiling has already dropped.
    pub skipped_evicted: bool,
}

/// What a ceiling pass dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Eviction {
    /// Conversations dropped whole, oldest first.
    pub sessions: Vec<String>,
    pub messages: u64,
    /// Stored bytes reclaimed.
    pub bytes: u64,
    /// Stored bytes after it, at or under the ceiling unless nothing was
    /// left to drop.
    pub stored_bytes: u64,
}

/// The transcript size the archive last read `file` at, or `None` when it
/// never has.
pub fn cursor(conn: &Connection, file: &str) -> Result<Option<u64>> {
    conn.query_row(
        "SELECT bytes FROM transcript_index WHERE file = ?",
        [file],
        |row| row.get::<_, i64>(0),
    )
    .optional()
    .map(|bytes| bytes.map(to_u64))
    .map_err(sql("read the archive cursor"))
}

/// Every transcript of `backend`'s the archive has a cursor for, with its
/// size then.
pub fn indexed_files(conn: &Connection, backend: &BackendId) -> Result<BTreeMap<String, u64>> {
    let mut statement = conn
        .prepare("SELECT file, bytes FROM transcript_index WHERE backend = ?")
        .map_err(sql("read the archive cursors"))?;
    statement
        .query_map([backend.as_str()], |row| {
            Ok((row.get(0)?, to_u64(row.get(1)?)))
        })
        .and_then(Iterator::collect)
        .map_err(sql("read the archive cursors"))
}

/// Forgets the cursors of transcripts no longer on disk. The conversations
/// they held stay; that is the archive's whole point.
pub fn forget_files<'a>(
    conn: &Connection,
    files: impl IntoIterator<Item = &'a String>,
) -> Result<usize> {
    let tx = conn
        .unchecked_transaction()
        .map_err(sql("forget archive cursors"))?;
    let mut removed = 0;
    {
        let mut drop = tx
            .prepare("DELETE FROM transcript_index WHERE file = ?")
            .map_err(sql("forget archive cursors"))?;
        for file in files {
            removed += drop
                .execute([file])
                .map_err(sql("forget archive cursors"))?;
        }
    }
    tx.commit().map_err(sql("forget archive cursors"))?;
    Ok(removed)
}

/// What the archive holds for a conversation, or `None` when it never held
/// anything.
pub fn state_of(conn: &Connection, session_id: &str) -> Result<Option<ArchiveSessionState>> {
    conn.query_row(
        "SELECT state FROM transcript_sessions WHERE session_id = ?",
        [session_id.to_lowercase()],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map(|state| state.as_deref().and_then(parse_state))
    .map_err(sql("read an archive state"))
}

/// Archives one transcript's messages. A message already stored is left as
/// it is, and dropped where its conversation went on without it
/// ([`ArchiveInput::branches`]). A conversation the ceiling dropped has
/// nothing stored, and its cursor still moves, so it is not offered again.
pub fn archive_transcript(conn: &Connection, input: &ArchiveInput<'_>) -> Result<ArchiveWrite> {
    let session = input.session_id.to_lowercase();
    let mut result = ArchiveWrite::default();
    let tx = conn
        .unchecked_transaction()
        .map_err(sql("start an archive pass"))?;
    let run = |result: &mut ArchiveWrite| -> rusqlite::Result<()> {
        let evicted = tx
            .query_row(
                "SELECT state = 'evicted' FROM transcript_sessions WHERE session_id = ?",
                [&session],
                |row| row.get::<_, bool>(0),
            )
            .optional()?
            .unwrap_or(false);
        if evicted {
            result.skipped_evicted = !input.messages.is_empty();
        } else {
            let encoded: Vec<StoredMessage<'_>> =
                input.messages.iter().map(StoredMessage::encode).collect();
            let mut dropped = take_back(&tx, &session, input.taken_back)?;
            dropped += if input.branches {
                drop_others(&tx, &session, input.messages)?
            } else {
                0
            };
            let written = insert_messages(&tx, &session, &encoded)?;
            result.messages = written.messages;
            result.stored_bytes = written.stored_bytes;
            // Adding to the row's totals costs what was written; summing them
            // again reads every message the conversation holds.
            let added_to =
                result.messages > 0 && dropped == 0 && add_to(&tx, &session, input, &written)?;
            if !added_to && (result.messages > 0 || dropped > 0) {
                tx.execute(
                    "INSERT INTO transcript_sessions
                       (session_id, source_file, state, first_at, last_at,
                        message_count, raw_bytes, stored_bytes, captured_at)
                     SELECT ?1, ?2, 'archived', MIN(at), MAX(at),
                            COUNT(*), COALESCE(SUM(raw_bytes), 0), COALESCE(SUM(stored_bytes), 0),
                            strftime('%Y-%m-%dT%H:%M:%fZ','now')
                     FROM transcript_messages WHERE session_id = ?1
                     ON CONFLICT(session_id) DO UPDATE SET
                       source_file   = excluded.source_file,
                       first_at      = excluded.first_at,
                       last_at       = excluded.last_at,
                       message_count = excluded.message_count,
                       raw_bytes     = excluded.raw_bytes,
                       stored_bytes  = excluded.stored_bytes",
                    params![session, input.file],
                )?;
            }
        }
        tx.execute(
            "INSERT INTO transcript_index (file, backend, bytes, messages, indexed_at)
             VALUES (?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ','now'))
             ON CONFLICT(file) DO UPDATE SET
               backend = excluded.backend,
               bytes = excluded.bytes,
               messages = transcript_index.messages + excluded.messages,
               indexed_at = excluded.indexed_at",
            params![
                input.file,
                input.backend.as_str(),
                to_i64(input.bytes),
                to_i64(result.messages)
            ],
        )?;
        Ok(())
    };
    run(&mut result).map_err(sql("archive a transcript"))?;
    tx.commit().map_err(sql("finish an archive pass"))?;
    Ok(result)
}

/// Adds `written` to what `session`'s row says it holds. `false` where it has
/// no row yet.
fn add_to(
    tx: &Connection,
    session: &str,
    input: &ArchiveInput<'_>,
    written: &Written,
) -> rusqlite::Result<bool> {
    let changed = tx.execute(
        "UPDATE transcript_sessions SET
           source_file   = ?2,
           first_at      = min(coalesce(first_at, ?3), ?3),
           last_at       = max(coalesce(last_at, ?4), ?4),
           message_count = message_count + ?5,
           raw_bytes     = raw_bytes + ?6,
           stored_bytes  = stored_bytes + ?7
         WHERE session_id = ?1 AND state = 'archived'",
        params![
            session,
            input.file,
            to_i64(written.first_at),
            to_i64(written.last_at),
            to_i64(written.messages),
            to_i64(written.raw_bytes),
            to_i64(written.stored_bytes),
        ],
    )?;
    Ok(changed > 0)
}

/// Drops the messages of `session` named by `uuids`, and answers how many
/// were stored.
fn take_back(tx: &Connection, session: &str, uuids: &[String]) -> rusqlite::Result<usize> {
    let mut drop =
        tx.prepare("DELETE FROM transcript_messages WHERE uuid = ? AND session_id = ?")?;
    let mut dropped = 0;
    for uuid in uuids {
        dropped += drop.execute(params![uuid, session])?;
    }
    Ok(dropped)
}

/// Drops the messages stored of `session` that are not among `messages`, and
/// answers how many. A transcript with none says nothing of them: they stay.
fn drop_others(
    tx: &Connection,
    session: &str,
    messages: &[ArchiveMessage],
) -> rusqlite::Result<usize> {
    if messages.is_empty() {
        return Ok(0);
    }
    let kept: HashSet<&str> = messages
        .iter()
        .map(|message| message.uuid.as_str())
        .collect();
    let stored: Vec<String> = tx
        .prepare("SELECT uuid FROM transcript_messages WHERE session_id = ?")?
        .query_map([session], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    // Their delete trigger takes them out of the search index.
    let mut drop = tx.prepare("DELETE FROM transcript_messages WHERE uuid = ?")?;
    let mut dropped = 0;
    for uuid in stored.iter().filter(|uuid| !kept.contains(uuid.as_str())) {
        dropped += drop.execute([uuid])?;
    }
    Ok(dropped)
}

/// A message as it is stored: its body compressed when that makes it
/// shorter. Encoded before the store is taken, so the compression does not
/// hold anybody else's request.
pub(crate) struct StoredMessage<'a> {
    pub message: &'a ArchiveMessage,
    body: Cow<'a, [u8]>,
    compressed: bool,
}

impl<'a> StoredMessage<'a> {
    pub fn encode(message: &'a ArchiveMessage) -> Self {
        let (body, compressed) = encode_body(&message.text);
        Self {
            message,
            body,
            compressed,
        }
    }
}

/// What [`insert_messages`] wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Written {
    pub messages: u64,
    /// The bytes they take in the database.
    pub stored_bytes: u64,
    /// The bytes of their texts.
    pub raw_bytes: u64,
    /// When the first and the last of them were said.
    pub first_at: u64,
    pub last_at: u64,
}

/// Writes `messages` under `session` (lower-cased) inside the caller's
/// transaction, each with its search entry. A message already stored, under
/// any conversation, is left as it is. Answers what was written.
pub(crate) fn insert_messages(
    tx: &Connection,
    session: &str,
    messages: &[StoredMessage<'_>],
) -> rusqlite::Result<Written> {
    let mut insert = tx.prepare(
        "INSERT INTO transcript_messages
           (uuid, session_id, role, at, body, compressed, raw_bytes, stored_bytes)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(uuid) DO NOTHING",
    )?;
    let mut index = tx.prepare("INSERT INTO transcript_fts(rowid, text) VALUES (?, ?)")?;
    let mut written = Written::default();
    for stored in messages {
        let message = stored.message;
        let raw_bytes = message.text.len() as u64;
        let inserted = insert.execute(params![
            message.uuid,
            session,
            stored_role(message),
            to_i64(message.at),
            stored.body.as_ref(),
            stored.compressed,
            to_i64(raw_bytes),
            to_i64(stored.body.len() as u64),
        ])?;
        if inserted == 0 {
            continue;
        }
        // Written beside the row and in its transaction, so a message and its
        // search entry cannot disagree.
        index.execute(params![tx.last_insert_rowid(), message.text])?;
        written.first_at = match written.messages {
            0 => message.at,
            _ => written.first_at.min(message.at),
        };
        written.last_at = written.last_at.max(message.at);
        written.messages += 1;
        written.raw_bytes += raw_bytes;
        written.stored_bytes += stored.body.len() as u64;
    }
    Ok(written)
}

/// Stored bytes of every conversation still archived: what the ceiling is
/// measured on.
pub fn archived_bytes(conn: &Connection) -> Result<u64> {
    conn.query_row(
        "SELECT COALESCE(SUM(stored_bytes), 0) FROM transcript_sessions WHERE state = 'archived'",
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(to_u64)
    .map_err(sql("measure the archive"))
}

/// Brings the archive under `max_bytes` by dropping whole conversations,
/// oldest last message first, and only as many as it has to. Never part of
/// one: half a conversation under a row that says how many messages it has
/// is a transcript that lies about being complete. Stops when nothing is
/// left to drop.
pub fn evict_to_ceiling(conn: &Connection, max_bytes: u64) -> Result<Eviction> {
    let mut result = Eviction::default();
    let tx = conn
        .unchecked_transaction()
        .map_err(sql("start an archive eviction"))?;
    let run = |result: &mut Eviction| -> rusqlite::Result<()> {
        let measure = |tx: &Connection| {
            tx.query_row(
                "SELECT COALESCE(SUM(stored_bytes), 0) FROM transcript_sessions WHERE state = 'archived'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(to_u64)
        };
        let mut stored = measure(&tx)?;
        let mut oldest = tx.prepare(
            "SELECT session_id, stored_bytes, message_count
             FROM transcript_sessions
             WHERE state = 'archived'
             ORDER BY COALESCE(last_at, 0), session_id
             LIMIT 1",
        )?;
        // The messages go first: their delete trigger is what takes them out
        // of the search index.
        let mut drop_messages =
            tx.prepare("DELETE FROM transcript_messages WHERE session_id = ?")?;
        let mut mark = tx.prepare(
            "UPDATE transcript_sessions
             SET state = 'evicted', stored_bytes = 0,
                 evicted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
             WHERE session_id = ?",
        )?;
        while stored > max_bytes {
            let Some((session, bytes, messages)) = oldest
                .query_row([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        to_u64(row.get(1)?),
                        to_u64(row.get(2)?),
                    ))
                })
                .optional()?
            else {
                break;
            };
            drop_messages.execute([&session])?;
            mark.execute([&session])?;
            result.sessions.push(session);
            result.messages += messages;
            result.bytes += bytes;
            stored = stored.saturating_sub(bytes);
        }
        result.stored_bytes = measure(&tx)?;
        Ok(())
    };
    run(&mut result).map_err(sql("evict from the archive"))?;
    tx.commit().map_err(sql("finish an archive eviction"))?;
    Ok(result)
}

/// One archived conversation in the order it happened, or `None` when the
/// archive never held it. An evicted one is returned with no messages: "we
/// had this" is the answer to paint.
pub fn read_conversation(
    conn: &Connection,
    session_id: &str,
) -> Result<Option<ArchivedConversation>> {
    let key = session_id.to_lowercase();
    let fail = sql("read an archived conversation");
    let Some(mut conversation) = conn
        .query_row(
            "SELECT session_id, source_file, state, first_at, last_at,
                    message_count, raw_bytes, stored_bytes, captured_at, evicted_at
             FROM transcript_sessions WHERE session_id = ?",
            [&key],
            |row| {
                Ok(ArchivedConversation {
                    session_id: row.get(0)?,
                    source_file: row.get(1)?,
                    state: parse_state(&row.get::<_, String>(2)?)
                        .unwrap_or(ArchiveSessionState::Archived),
                    first_at: row.get::<_, Option<i64>>(3)?.map(to_u64),
                    last_at: row.get::<_, Option<i64>>(4)?.map(to_u64),
                    message_count: to_u32(row.get(5)?),
                    raw_bytes: to_u64(row.get(6)?),
                    stored_bytes: to_u64(row.get(7)?),
                    captured_at: row.get(8)?,
                    evicted_at: row.get(9)?,
                    messages: Vec::new(),
                })
            },
        )
        .optional()
        .map_err(sql("read an archived conversation"))?
    else {
        return Ok(None);
    };
    if conversation.state == ArchiveSessionState::Archived {
        let mut statement = conn
            .prepare(
                "SELECT uuid, role, at, body, compressed FROM transcript_messages
                 WHERE session_id = ? ORDER BY at, id",
            )
            .map_err(sql("read an archived conversation"))?;
        conversation.messages = statement
            .query_map([&key], |row| {
                let role: String = row.get(1)?;
                Ok(ArchiveMessage {
                    uuid: row.get(0)?,
                    role: if role == role_name(ArchiveRole::User) {
                        ArchiveRole::User
                    } else {
                        ArchiveRole::Assistant
                    },
                    at: to_u64(row.get(2)?),
                    text: decode_body(&row.get::<_, Vec<u8>>(3)?, row.get(4)?),
                    thinking: role == THINKING_ROLE,
                })
            })
            .and_then(Iterator::collect)
            .map_err(fail)?;
    }
    Ok(Some(conversation))
}

/// A search box's text as an FTS5 query: every token quoted, so FTS5's own
/// syntax typed into the box is inert, and the last a prefix, so a word is
/// found while it is still being typed. `None` when there is nothing to
/// search for, which is not a query that matches nothing.
pub fn search_query(search: &str) -> Option<String> {
    let lowered = search.to_lowercase();
    let tokens: Vec<&str> = lowered
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|token| !token.is_empty())
        .collect();
    let last = tokens.len().checked_sub(1)?;
    Some(
        tokens
            .iter()
            .enumerate()
            .map(|(index, token)| {
                if index == last {
                    format!("\"{token}\"*")
                } else {
                    format!("\"{token}\"")
                }
            })
            .collect::<Vec<_>>()
            .join(" AND "),
    )
}

/// The archived conversations whose messages match `search`, each with the
/// first matching message's [`excerpt`], keyed by lower-cased id. At most
/// `limit` conversations. Only a conversation with a row is searched: the messages of
/// one a copy has not finished are not shown yet. A query that fails (the
/// database locked, a table missing) is an error, never "nothing matched":
/// History shows the archive as Unknown then.
pub fn search_archive(
    conn: &Connection,
    search: &str,
    limit: usize,
) -> Result<BTreeMap<String, String>> {
    let mut found = BTreeMap::new();
    let Some(query) = search_query(search) else {
        return Ok(found);
    };
    let mut statement = conn
        .prepare(
            "SELECT m.session_id, m.body, m.compressed
             FROM transcript_fts f
             JOIN transcript_messages m ON m.id = f.rowid
             JOIN transcript_sessions s ON s.session_id = m.session_id
             WHERE transcript_fts MATCH ?
             ORDER BY rank
             LIMIT ?",
        )
        .map_err(sql("search the archive"))?;
    let rows = statement
        .query_map(params![query, to_i64(limit as u64 * 4)], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, bool>(2)?,
            ))
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("search the archive"))?;
    for (session, body, compressed) in rows {
        if found.len() >= limit {
            break;
        }
        found
            .entry(session)
            .or_insert_with(|| excerpt(&decode_body(&body, compressed), search));
    }
    Ok(found)
}

/// The messages of archived conversation `session` that match `search`:
/// the first `limit`, oldest first, each as its [`excerpt`], and how many
/// match in all. A query that fails is an error, as [`search_archive`]'s is.
pub fn matching_lines(
    conn: &Connection,
    search: &str,
    session: &str,
    limit: usize,
) -> Result<(Vec<HistoryMatchLine>, u32)> {
    let Some(query) = search_query(search) else {
        return Ok((Vec::new(), 0));
    };
    let session = session.to_lowercase();
    let mut statement = conn
        .prepare(
            "SELECT m.uuid, m.at, m.body, m.compressed, COUNT(*) OVER ()
             FROM transcript_fts f
             JOIN transcript_messages m ON m.id = f.rowid
             WHERE transcript_fts MATCH ?1 AND m.session_id = ?2
             ORDER BY m.at, m.id
             LIMIT ?3",
        )
        .map_err(sql("read a conversation's matching lines"))?;
    let rows = statement
        .query_map(params![query, session, to_i64(limit as u64)], |row| {
            Ok((
                HistoryMatchLine {
                    uuid: row.get(0)?,
                    at: to_u64(row.get(1)?),
                    text: excerpt(
                        &decode_body(&row.get::<_, Vec<u8>>(2)?, row.get(3)?),
                        search,
                    ),
                },
                row.get::<_, i64>(4)?,
            ))
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read a conversation's matching lines"))?;
    let count = rows.first().map_or(0, |(_, count)| to_u32(*count));
    Ok((rows.into_iter().map(|(line, _)| line).collect(), count))
}

/// How many characters of a matching message History is sent: the part
/// around its match, never the whole message, which can run to megabytes.
pub const MATCH_EXCERPT_CHARS: usize = 240;

/// How many of an [`excerpt`]'s characters come before its match.
const MATCH_LEAD_CHARS: usize = 80;

/// The part of `text` around the first place a word of `search` starts, at
/// most [`MATCH_EXCERPT_CHARS`] long, with `…` where it was cut. Words are
/// found as [`search_query`] splits them, ignoring case; a text in which none
/// is found (the full-text index matched a form of it) gives its start.
pub fn excerpt(text: &str, search: &str) -> String {
    let total = text.chars().count();
    if total <= MATCH_EXCERPT_CHARS {
        return text.to_owned();
    }
    let lowered = search.to_lowercase();
    let words: Vec<&str> = lowered
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .collect();
    let found = text
        .char_indices()
        .enumerate()
        .find(|(_, (at, _))| {
            words
                .iter()
                .any(|word| starts_with_folded(&text[*at..], word))
        })
        .map_or(0, |(chars, _)| chars);
    let end = (found.saturating_sub(MATCH_LEAD_CHARS) + MATCH_EXCERPT_CHARS).min(total);
    let start = end - MATCH_EXCERPT_CHARS;
    let byte = |chars: usize| {
        text.char_indices()
            .nth(chars)
            .map_or(text.len(), |(at, _)| at)
    };
    format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        &text[byte(start)..byte(end)],
        if end < total { "…" } else { "" }
    )
}

/// Whether `text` starts with `word` (lower case) when `text` is lower-cased.
fn starts_with_folded(text: &str, word: &str) -> bool {
    let mut folded = text.chars().flat_map(char::to_lowercase);
    word.chars().all(|expected| folded.next() == Some(expected))
}

/// How long a [`last_reply`] may be, in characters, before it is cut.
pub const LAST_REPLY_CHARS: usize = 300;

/// How many of a conversation's newest messages [`last_reply`] reads for a
/// turn that ended in a reply.
const LAST_REPLY_LOOKBACK: i64 = 100;

/// The last thing the agent said in archived conversation `session`: the
/// final paragraph of its newest turn that ended in words rather than a tool
/// call, its whitespace run together, cut to [`LAST_REPLY_CHARS`]. `None`
/// when none of its newest [`LAST_REPLY_LOOKBACK`] messages holds one.
///
/// The archive stores a transcript's rows as they are: Claude Code writes
/// each of a message's thinking, text and tool calls as a row of its own,
/// and a row that is only thinking is stored as such ([`THINKING_ROLE`]). A
/// turn is the agent's rows between two of the user's, and its reply is its
/// last row, which comes after its thinking. A turn whose last row is a tool
/// call or thinking never finished (it was interrupted, or the session was
/// lost or stopped mid-turn), so whatever it said or thought before is
/// passed over for the turn before it. A row that joins several parts (an
/// earlier version wrote a message whole) gives its last paragraph by the
/// same rule.
pub fn last_reply(conn: &Connection, session: &str) -> Result<Option<String>> {
    const DOING: &str = "read a conversation's last reply";
    let mut statement = conn
        .prepare_cached(
            "SELECT role, body, compressed FROM transcript_messages
             WHERE session_id = ?1
             ORDER BY at DESC, id DESC
             LIMIT ?2",
        )
        .map_err(sql(DOING))?;
    let mut rows = statement
        .query(params![session.to_lowercase(), LAST_REPLY_LOOKBACK])
        .map_err(sql(DOING))?;
    let user = role_name(ArchiveRole::User);
    // Newest first, so the first of the agent's rows after one of the
    // user's is the last row of its turn.
    let mut turn_end = true;
    while let Some(row) = rows.next().map_err(sql(DOING))? {
        let role: String = row.get(0).map_err(sql(DOING))?;
        if role == user {
            turn_end = true;
            continue;
        }
        if !std::mem::replace(&mut turn_end, false) || role == THINKING_ROLE {
            continue;
        }
        let body: Vec<u8> = row.get(1).map_err(sql(DOING))?;
        if let Some(reply) = said(&decode_body(&body, row.get(2).map_err(sql(DOING))?)) {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}

/// The last paragraph of a reply, on one line and cut to
/// [`LAST_REPLY_CHARS`]; `None` when the reply ends in a tool call (`[tool:
/// Name]`) or holds no words.
fn said(body: &str) -> Option<String> {
    let last = body
        .rsplit("\n\n")
        .map(str::trim)
        .find(|part| !part.is_empty())?;
    if is_tool_marker(last) {
        return None;
    }
    let line = last.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(match line.char_indices().nth(LAST_REPLY_CHARS) {
        Some((cut, _)) => format!("{}…", line[..cut].trim_end()),
        None => line,
    })
}

/// `[tool]` or `[tool: Name]`, as the archive stores a tool call.
fn is_tool_marker(part: &str) -> bool {
    part == "[tool]" || (part.starts_with("[tool: ") && part.ends_with(']'))
}

/// What the archive holds, against `max_bytes`.
pub fn read_stats(conn: &Connection, max_bytes: u64) -> Result<ArchiveStats> {
    conn.query_row(
        "SELECT
           COALESCE(SUM(CASE WHEN state = 'archived' THEN 1 ELSE 0 END), 0),
           COALESCE(SUM(CASE WHEN state = 'evicted'  THEN 1 ELSE 0 END), 0),
           COALESCE(SUM(CASE WHEN state = 'archived' THEN message_count END), 0),
           COALESCE(SUM(CASE WHEN state = 'archived' THEN raw_bytes END), 0),
           COALESCE(SUM(CASE WHEN state = 'archived' THEN stored_bytes END), 0),
           MIN(CASE WHEN state = 'archived' THEN last_at END),
           MAX(CASE WHEN state = 'archived' THEN last_at END)
         FROM transcript_sessions",
        [],
        |row| {
            Ok(ArchiveStats {
                sessions: to_u32(row.get(0)?),
                evicted_sessions: to_u32(row.get(1)?),
                messages: to_u64(row.get(2)?),
                raw_bytes: to_u64(row.get(3)?),
                stored_bytes: to_u64(row.get(4)?),
                max_bytes,
                oldest_at: row.get::<_, Option<i64>>(5)?.map(to_u64),
                newest_at: row.get::<_, Option<i64>>(6)?.map(to_u64),
            })
        },
    )
    .map_err(sql("read the archive's size"))
}

/// The ceiling the settings name, or [`DEFAULT_CEILING`] when they name
/// none or one outside [`CEILING_RANGE`]. Read on every pass: it can change
/// while the host runs.
pub fn ceiling(conn: &Connection) -> Result<u64> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?",
            [CEILING_SETTING],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql("read the archive's ceiling"))?;
    Ok(value
        .and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok())
        .and_then(|value| value.as_u64())
        .filter(|bytes| CEILING_RANGE.contains(bytes))
        .unwrap_or(DEFAULT_CEILING))
}

fn parse_state(state: &str) -> Option<ArchiveSessionState> {
    match state {
        "archived" => Some(ArchiveSessionState::Archived),
        "evicted" => Some(ArchiveSessionState::Evicted),
        _ => None,
    }
}

fn role_name(role: ArchiveRole) -> &'static str {
    match role {
        ArchiveRole::User => "user",
        ArchiveRole::Assistant => "assistant",
    }
}

/// How the archive's `role` column stores one of the agent's messages that
/// is only its thinking. Read back, it is the agent's, with `thinking` set.
const THINKING_ROLE: &str = "thinking";

/// The `role` a message is stored under.
fn stored_role(message: &ArchiveMessage) -> &'static str {
    if message.thinking && message.role == ArchiveRole::Assistant {
        THINKING_ROLE
    } else {
        role_name(message.role)
    }
}

/// Bodies this long or shorter are stored as they are without trying:
/// deflate does not make them shorter.
pub const COMPRESS_ABOVE_BYTES: usize = 120;

/// A message's text as it is stored, and whether that is raw deflate: the
/// deflated bytes when they are shorter, the text's own bytes otherwise.
fn encode_body(text: &str) -> (Cow<'_, [u8]>, bool) {
    let raw = text.as_bytes();
    if raw.len() <= COMPRESS_ABOVE_BYTES {
        return (Cow::Borrowed(raw), false);
    }
    let mut encoder =
        DeflateEncoder::new(Vec::with_capacity(raw.len() / 2), Compression::default());
    // Writing into a `Vec` cannot fail; were it to, the body is kept as read.
    match encoder.write_all(raw).and_then(|()| encoder.finish()) {
        Ok(packed) if packed.len() < raw.len() => (Cow::Owned(packed), true),
        _ => (Cow::Borrowed(raw), false),
    }
}

/// A stored body as text. One that cannot be inflated reads as empty: it is
/// one message, and failing the read would take its conversation down with
/// it.
fn decode_body(body: &[u8], compressed: bool) -> String {
    if !compressed {
        return String::from_utf8_lossy(body).into_owned();
    }
    let mut raw = Vec::with_capacity(body.len() * 4);
    match DeflateDecoder::new(body).read_to_end(&mut raw) {
        Ok(_) => String::from_utf8_lossy(&raw).into_owned(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests;
