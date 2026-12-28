//! The history index: the conversations each backend's history holds and
//! every prompt submitted in them, mirrored into `floti.db` so a client can
//! search and group hundreds of sessions without the host re-reading the
//! agents' records per keystroke.
//!
//! Every row says which backend's history it came from. A pass writes only
//! its own backend's rows; a read lists every backend's, each session with
//! the backend it ran on.
//!
//! `history_prompts` is the record; `history_sessions` is derived from it and
//! computed again in full on any pass that changed the prompts, so arithmetic
//! never has to stay right across resets and re-reads. `history_names` holds
//! the names given by hand and is derived from nothing, which is why a rebuild
//! never touches it. The transcript columns say what is on disk now and are
//! checked on every pass, because a transcript is reaped and a project
//! folder deleted without the record changing.
//!
//! A pass runs every few seconds for as long as the host does, and a session's
//! row carries whole prompts, so a pass writes a row only where it differs
//! from what the row holds. The one row written every time is the pass's
//! cursor, whose `indexed_at` is what [`HistoryIndex::last_record`] reads.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;

use floti_protocol::BackendId;
use floti_protocol::channels::common::ChildReport;
use floti_protocol::channels::sessions::{
    ArchiveSessionState, HistoryCommand, HistoryMatchLine, HistoryPage, HistoryProject,
    HistoryPrompt, HistoryQuery, HistorySearchScope, HistorySession, HistorySummary,
};
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};

use super::archive::{excerpt, last_reply, matching_lines, search_archive};
use super::sql;
use crate::Result;
use crate::agent::transcript::session_title_from;

/// The most sessions one page returns when the query names no limit.
const DEFAULT_LIMIT: u32 = 2000;

/// How many matching messages a `messages` search gives each conversation.
const MATCH_LINES: usize = 2;

/// How many of a page's sessions carry their last reply: the first, as many
/// as History shows at once. Each is a read of the archive under the store's
/// lock, so a page of thousands does not read thousands.
const LAST_REPLY_SESSIONS: usize = 50;

/// The longest name a session can be given by hand, in characters.
pub const HISTORY_NAME_MAX: usize = 120;

/// The recorded folder of a conversation whose folder is not known: one the
/// agent ran outside Floti whose records do not say where (Antigravity's).
/// Never a guess. Such a session is listed, its folder shown as Unknown, and
/// is never resumed.
pub const UNKNOWN_FOLDER: &str = "";

/// One prompt as the record holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptLine {
    pub session_id: String,
    /// The folder the session ran in, exactly as recorded.
    pub project: String,
    /// Epoch ms.
    pub at: u64,
    /// The prompt as submitted. An empty one is still a submission.
    pub text: String,
}

/// A transcript still on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptFile {
    pub file: String,
    pub bytes: u64,
}

/// One pass's worth of what the backend's history says.
pub struct IndexInput<'a> {
    /// The record these prompts came from; also the cursor's key.
    pub record: &'a str,
    /// How much of the record has been consumed after this pass.
    pub bytes: u64,
    /// The record is not the one the cursor belonged to: everything indexed
    /// from it is discarded before `lines` are added.
    pub reset: bool,
    /// Sessions whose prompts `lines` replace whole rather than add to: a
    /// conversation read again from its transcript.
    pub replaced: &'a BTreeSet<String>,
    /// Prompts to add, in submission order.
    pub lines: &'a [PromptLine],
    /// Conversations with a transcript on disk now, keyed by lower-cased id.
    pub transcripts: &'a BTreeMap<String, TranscriptFile>,
    /// Whether a recorded folder is still a folder. Passed in so the answer
    /// is taken inside the pass that has to agree with it, and so a test can
    /// give it without a file system.
    pub directory_exists: &'a dyn Fn(&str) -> bool,
    /// Set when the record could not be read; what was indexed stays.
    pub error: Option<String>,
}

/// What a past session is looked for by; each that is given narrows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PastQuery {
    /// Text its title holds.
    pub title: Option<String>,
    /// Words one message of its conversation holds. An agent's children are
    /// found by them too.
    pub search: Option<String>,
    /// Text its folder's path holds.
    pub folder: Option<String>,
    /// Last active then or later, in milliseconds since the epoch.
    pub since: Option<u64>,
    /// Last active before then.
    pub before: Option<u64>,
    pub limit: u32,
}

/// A past session as an agent is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastSession {
    /// Its conversation's id, which a handle stands for.
    pub conversation: String,
    /// What History calls it: the name given by hand, else its agent's title,
    /// else the one made from its prompts.
    pub title: String,
    pub folder: String,
    pub last_at: u64,
    pub backend: String,
    /// The agent it ran as, if any.
    pub agent: Option<String>,
    /// Its transcript and its folder are still there.
    pub resumable: bool,
    /// The conversation of the session whose agent started it, if one did.
    pub parent: Option<String>,
    /// The first messages that hold the words looked for, and how many do.
    pub matches: Vec<HistoryMatchLine>,
    pub match_count: u32,
}

/// The history index in `conn`: written for one backend, read for all.
pub struct HistoryIndex<'a> {
    conn: &'a Connection,
    backend: &'a BackendId,
    took_prompts: Cell<bool>,
}

impl<'a> HistoryIndex<'a> {
    /// The index in `conn`, where a pass writes the history `backend`
    /// records.
    pub fn new(conn: &'a Connection, backend: &'a BackendId) -> Self {
        Self {
            conn,
            backend,
            took_prompts: Cell::new(false),
        }
    }

    /// Whether a pass through this took prompts out, rather than only
    /// adding some.
    pub fn took_prompts(&self) -> bool {
        self.took_prompts.get()
    }

    /// Bytes of `record` already consumed, or 0 when it was never indexed.
    pub fn cursor(&self, record: &str) -> Result<u64> {
        let bytes: Option<i64> = self
            .conn
            .query_row(
                "SELECT bytes FROM history_index WHERE file = ?",
                [record],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql("read the history cursor"))?;
        Ok(bytes.map_or(0, to_u64))
    }

    /// The record this backend's index was last fed from, when it has been
    /// fed at all.
    pub fn last_record(&self) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT file FROM history_index WHERE backend = ?
                 ORDER BY indexed_at DESC, file LIMIT 1",
                [self.backend.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql("read the history cursor"))
    }

    /// Applies one pass over this backend's history, in one transaction: a
    /// reader never sees new prompts without the sessions built from them.
    /// No other backend's rows are touched.
    pub fn index(&self, input: &IndexInput<'_>) -> Result<HistorySummary> {
        let backend = self.backend.as_str();
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(sql("start a history pass"))?;
        let fail = sql("index history");
        let run = || -> rusqlite::Result<bool> {
            let mut cleared = 0;
            if input.reset {
                cleared = tx.execute("DELETE FROM history_prompts WHERE backend = ?", [backend])?;
                tx.execute("DELETE FROM history_sessions WHERE backend = ?", [backend])?;
            }
            let (removed, lines) = drop_replaced(&tx, backend, input)?;
            if !lines.is_empty() {
                let next: i64 = tx.query_row(
                    "SELECT COALESCE(MAX(seq), -1) + 1 FROM history_prompts",
                    [],
                    |row| row.get(0),
                )?;
                let mut insert = tx.prepare(
                    "INSERT INTO history_prompts
                       (seq, session_id, backend, project, at, text, title_rank)
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                )?;
                for (seq, line) in (next..).zip(&lines) {
                    insert.execute(params![
                        seq,
                        line.session_id,
                        backend,
                        line.project,
                        to_i64(line.at),
                        line.text,
                        title_rank(&line.text),
                    ])?;
                }
            }
            // Always: rows written without a rank have no next prompt coming
            // to trigger a pass.
            let backfilled = rank_unranked(&tx)?;
            if input.reset || !lines.is_empty() || removed > 0 || backfilled > 0 {
                rebuild_sessions(&tx, backend)?;
            }
            apply_transcripts(&tx, backend, input.transcripts)?;
            apply_project_existence(&tx, input.directory_exists)?;
            tx.execute(
                "INSERT INTO history_index (file, backend, bytes, indexed_at)
                 VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ','now'))
                 ON CONFLICT(file) DO UPDATE SET
                   backend = excluded.backend, bytes = excluded.bytes,
                   indexed_at = excluded.indexed_at",
                params![input.record, backend, to_i64(input.bytes)],
            )?;
            Ok(cleared + removed > 0)
        };
        let took = run().map_err(fail)?;
        tx.commit().map_err(sql("finish a history pass"))?;
        if took {
            self.took_prompts.set(true);
        }
        let mut summary = self.summary(input.record)?;
        summary.error.clone_from(&input.error);
        Ok(summary)
    }

    /// Most recently active first; `total` is the match count before the
    /// limit. A `messages` search asks the archive which conversations said
    /// it and lists those; a `prompts` search matches prompts, the project,
    /// a name given by hand and the title an agent gave it. The two are never mixed.
    pub fn sessions(&self, query: &HistoryQuery) -> Result<HistoryPage> {
        let started = Instant::now();
        let search = query.search.as_deref().map_or("", str::trim);
        let archived = (query.scope == Some(HistorySearchScope::Messages) && !search.is_empty())
            .then(|| search_archive(self.conn, search, DEFAULT_LIMIT as usize))
            .transpose()?;

        let mut clauses: Vec<String> = Vec::new();
        let mut filter: Vec<SqlValue> = Vec::new();
        let mut like = None;
        if !search.is_empty() {
            match &archived {
                // Nothing said it is an answer, and lists no rows.
                Some(found) if found.is_empty() => clauses.push("0".to_owned()),
                Some(found) => {
                    clauses.push(format!(
                        "lower(s.session_id) IN ({})",
                        vec!["?"; found.len()].join(", ")
                    ));
                    filter.extend(found.keys().cloned().map(SqlValue::Text));
                }
                None => {
                    let pattern = like_pattern(search);
                    clauses.push(
                        "(s.session_id IN (SELECT session_id FROM history_prompts WHERE text LIKE ? ESCAPE '\\')
                          OR s.project_key LIKE ? ESCAPE '\\'
                          OR n.name LIKE ? ESCAPE '\\'
                          OR t.title LIKE ? ESCAPE '\\')"
                            .to_owned(),
                    );
                    filter.push(SqlValue::Text(pattern.clone()));
                    filter.push(SqlValue::Text(like_pattern(&search.to_lowercase())));
                    filter.push(SqlValue::Text(pattern.clone()));
                    filter.push(SqlValue::Text(pattern.clone()));
                    like = Some(pattern);
                }
            }
        }
        if let Some(project) = query.project.as_deref().map(str::trim)
            && !project.is_empty()
        {
            clauses.push("s.project_key = ?".to_owned());
            filter.push(SqlValue::Text(project.to_lowercase()));
        }
        if let Some(parent) = query.parent.as_deref().map(str::trim)
            && !parent.is_empty()
        {
            clauses.push("g.parent = ?".to_owned());
            filter.push(SqlValue::Text(parent.to_lowercase()));
        }
        if query.top_level == Some(true) {
            clauses.push("g.parent IS NULL".to_owned());
        }
        if query.resumable_only == Some(true) {
            clauses.push("s.transcript_file IS NOT NULL AND s.project_exists = 1".to_owned());
        }
        let where_clause = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };
        let limit = query.limit.unwrap_or(DEFAULT_LIMIT).max(1);

        // Only a prompt search pays for the matching prompt; a message
        // search has its match from the archive already.
        let match_column = if like.is_some() {
            ", (SELECT p.text FROM history_prompts p
                WHERE p.session_id = s.session_id AND p.text LIKE ? ESCAPE '\\'
                ORDER BY p.seq LIMIT 1) AS matched"
        } else {
            ", NULL AS matched"
        };
        let mut select_params: Vec<SqlValue> = like.into_iter().map(SqlValue::Text).collect();
        select_params.extend(filter.iter().cloned());
        select_params.push(SqlValue::Integer(i64::from(limit)));

        let fail = sql("read history sessions");
        let mut statement = self
            .conn
            .prepare(&format!(
                "{SESSION_COLUMNS}{match_column}
                 FROM history_sessions s {JOINS}
                 {where_clause}
                 ORDER BY s.last_at DESC, s.session_id
                 LIMIT ?"
            ))
            .map_err(sql("read history sessions"))?;
        let mut sessions = statement
            .query_map(params_from_iter(select_params), |row| self.session_row(row))
            .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
            .map_err(fail)?;
        let total: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM history_sessions s {JOINS} {where_clause}"),
                params_from_iter(filter),
                |row| row.get(0),
            )
            .map_err(sql("count history sessions"))?;

        // A prompt is stored whole, and can run long: what is sent is the
        // part around its match, as for a message.
        if archived.is_none() && !search.is_empty() {
            for session in &mut sessions {
                session.matched = session.matched.take().map(|text| excerpt(&text, search));
            }
        }
        if let Some(found) = &archived {
            for session in &mut sessions {
                if let Some(hit) = found.get(&session.session_id.to_lowercase()) {
                    session.matched = Some(hit.clone());
                    let (lines, count) =
                        matching_lines(self.conn, search, &session.session_id, MATCH_LINES)?;
                    session.matches = Some(lines);
                    session.match_count = Some(count);
                }
            }
        }
        if query.parent.is_some() {
            for session in &mut sessions {
                session.last_report = self.last_report(&session.session_id)?;
            }
        }
        for session in sessions.iter_mut().take(LAST_REPLY_SESSIONS) {
            session.last_reply = last_reply(self.conn, &session.session_id)?;
        }
        let commands = match query.parent.as_deref().map(str::trim) {
            Some(parent) if !parent.is_empty() => Some(self.commands(parent, limit)?),
            _ => None,
        };
        Ok(HistoryPage {
            sessions,
            total: to_u32(total),
            took_ms: started.elapsed().as_secs_f64() * 1000.0,
            commands,
        })
    }

    /// The commands the sessions of conversation `parent` ran as command
    /// children: the newest `limit`, as many as its children a page lists,
    /// oldest first. A command belongs to the conversation its parent was in
    /// when it started it, as a child does ([`CONVERSATION_AGENTS`]'s
    /// `parent`), so after a `/clear` it is listed under one conversation
    /// only.
    fn commands(&self, parent: &str, limit: u32) -> Result<Vec<HistoryCommand>> {
        let fail = sql("read the commands a session ran");
        let mut statement = self
            .conn
            .prepare(
                "SELECT command, started, status, stopped, stopped_by, exit_code FROM (
                   SELECT r.command,
                     CAST(round((julianday(r.started_at) - 2440587.5) * 86400000) AS INTEGER)
                       AS started,
                     r.status, r.stopped, r.stopped_by, r.exit_code, r.started_at, r.id
                   FROM sessions r
                   WHERE r.command IS NOT NULL
                     AND lower(coalesce(r.parent_conversation_id,
                       (SELECT coalesce(p.last_claude_session_id, p.claude_session_id)
                         FROM sessions p WHERE p.id = r.parent_session_id))) = lower(?1)
                   ORDER BY r.started_at DESC, r.id DESC
                   LIMIT ?2)
                 ORDER BY started_at, id",
            )
            .map_err(sql("read the commands a session ran"))?;
        statement
            .query_map(params![parent, i64::from(limit)], |row| {
                let status: String = row.get(2)?;
                let ended_by = crate::server::records::ended_by(
                    &status,
                    row.get::<_, Option<bool>>(3)?.unwrap_or(false),
                    row.get::<_, Option<String>>(4)?.as_deref(),
                );
                Ok(HistoryCommand {
                    command: row.get(0)?,
                    started_at: row.get::<_, Option<i64>>(1)?.map_or(0, to_u64),
                    running: status == "running",
                    ended_by,
                    exit_code: ended_by
                        .and(row.get::<_, Option<i64>>(5)?)
                        .and_then(|code| i32::try_from(code).ok()),
                })
            })
            .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
            .map_err(fail)
    }

    /// The newest report a session of conversation `session_id` sent its
    /// parent, or `None` for one that never reported.
    fn last_report(&self, session_id: &str) -> Result<Option<ChildReport>> {
        self.conn
            .query_row(
                "SELECT i.state, i.detail, i.at FROM agent_inbox i
                 JOIN sessions r ON r.id = i.child_session_id
                 WHERE i.event = 'report'
                   AND (lower(r.claude_session_id) = lower(?1)
                        OR lower(r.last_claude_session_id) = lower(?1))
                 ORDER BY i.id DESC LIMIT 1",
                [session_id],
                |row| {
                    Ok(ChildReport {
                        state: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        text: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        at: row.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(sql("read a child's last report"))
    }

    /// One session's prompts, in submission order.
    pub fn prompts(&self, session_id: &str) -> Result<Vec<HistoryPrompt>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT seq, session_id, at, text FROM history_prompts
                 WHERE session_id = ? ORDER BY seq",
            )
            .map_err(sql("read history prompts"))?;
        statement
            .query_map([session_id], |row| {
                Ok(HistoryPrompt {
                    seq: to_u64(row.get(0)?),
                    session_id: row.get(1)?,
                    at: to_u64(row.get(2)?),
                    text: row.get(3)?,
                })
            })
            .and_then(Iterator::collect)
            .map_err(sql("read history prompts"))
    }

    /// The past sessions `query` asks for, newest first, and how many there
    /// are in all, each called what History calls it. An agent's children are
    /// their parents', so they are listed only by a search of what was said.
    pub fn past(&self, query: &PastQuery) -> Result<(Vec<PastSession>, u32)> {
        let mut clauses: Vec<String> = Vec::new();
        let mut filter: Vec<SqlValue> = Vec::new();
        match &query.search {
            None => clauses.push("g.parent IS NULL".to_owned()),
            Some(search) => {
                let found = search_archive(self.conn, search, DEFAULT_LIMIT as usize)?;
                clauses.push(format!(
                    "lower(s.session_id) IN ({})",
                    vec!["?"; found.len()].join(", ")
                ));
                filter.extend(found.into_keys().map(SqlValue::Text));
            }
        }
        if let Some(title) = &query.title {
            clauses.push(
                "coalesce(n.name, nullif(trim(t.title), ''), s.title_prompt, s.first_prompt) LIKE ? ESCAPE '\\'"
                    .to_owned(),
            );
            filter.push(SqlValue::Text(like_pattern(title)));
        }
        if let Some(folder) = &query.folder {
            // Whichever way the folder's separators are written.
            clauses.push("replace(s.project_key, '\\', '/') LIKE ? ESCAPE '\\'".to_owned());
            filter.push(SqlValue::Text(like_pattern(
                &folder.to_lowercase().replace('\\', "/"),
            )));
        }
        if let Some(since) = query.since {
            clauses.push("s.last_at >= ?".to_owned());
            filter.push(SqlValue::Integer(to_i64(since)));
        }
        if let Some(before) = query.before {
            clauses.push("s.last_at < ?".to_owned());
            filter.push(SqlValue::Integer(to_i64(before)));
        }
        let of = format!(
            "FROM history_sessions s {JOINS} WHERE {}",
            clauses.join(" AND ")
        );
        let total: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) {of}"),
                params_from_iter(filter.iter()),
                |row| row.get(0),
            )
            .map_err(sql("count past sessions"))?;
        filter.push(SqlValue::Integer(i64::from(query.limit)));
        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT s.session_id, coalesce(n.name, nullif(trim(t.title), '')),
                        coalesce(s.title_prompt, s.first_prompt), s.project, s.last_at, s.backend,
                        g.agent, s.transcript_file IS NOT NULL AND s.project_exists = 1, g.parent
                 {of} ORDER BY s.last_at DESC, s.session_id LIMIT ?"
            ))
            .map_err(sql("read past sessions"))?;
        let mut found = statement
            .query_map(params_from_iter(filter), |row| {
                let named: Option<String> = row.get(1)?;
                let prompt: String = row.get(2)?;
                Ok(PastSession {
                    conversation: row.get(0)?,
                    title: named.unwrap_or_else(|| session_title_from(&[prompt]).text),
                    folder: row.get(3)?,
                    last_at: to_u64(row.get(4)?),
                    backend: row.get(5)?,
                    agent: row.get(6)?,
                    resumable: row.get(7)?,
                    parent: row.get(8)?,
                    matches: Vec::new(),
                    match_count: 0,
                })
            })
            .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
            .map_err(sql("read past sessions"))?;
        if let Some(search) = &query.search {
            for session in &mut found {
                (session.matches, session.match_count) =
                    matching_lines(self.conn, search, &session.conversation, MATCH_LINES)?;
            }
        }
        Ok((found, to_u32(total)))
    }

    /// The conversation of every past session; `children` with those an
    /// agent started for itself.
    pub fn past_conversations(&self, children: bool) -> Result<Vec<String>> {
        let which = if children {
            ""
        } else {
            "WHERE g.parent IS NULL"
        };
        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT s.session_id FROM history_sessions s {JOINS} {which}"
            ))
            .map_err(sql("read past sessions"))?;
        statement
            .query_map([], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(sql("read past sessions"))
    }

    /// The recorded folders, most recently active first. One folder recorded
    /// under two casings is one project.
    pub fn projects(&self) -> Result<Vec<HistoryProject>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT MAX(project), COUNT(*), SUM(prompt_count), MAX(last_at),
                        SUM(CASE WHEN transcript_file IS NOT NULL AND project_exists = 1
                                 THEN 1 ELSE 0 END),
                        MAX(project_exists)
                 FROM history_sessions
                 GROUP BY project_key
                 ORDER BY MAX(last_at) DESC",
            )
            .map_err(sql("read history projects"))?;
        statement
            .query_map([], |row| {
                let project: String = row.get(0)?;
                Ok(HistoryProject {
                    name: project_name(&project),
                    project,
                    sessions: to_u32(row.get(1)?),
                    prompts: to_u32(row.get(2)?),
                    last_at: to_u64(row.get(3)?),
                    resumable: to_u32(row.get(4)?),
                    exists: row.get::<_, i64>(5)? == 1,
                })
            })
            .and_then(Iterator::collect)
            .map_err(sql("read history projects"))
    }

    /// What the index holds now for every backend, with `record` as the
    /// record it was fed from.
    pub fn summary(&self, record: &str) -> Result<HistorySummary> {
        let (sessions, prompts, projects, latest, resumable): (i64, i64, i64, i64, Option<i64>) =
            self.conn
                .query_row(
                    "SELECT COUNT(*), COALESCE(SUM(prompt_count), 0), COUNT(DISTINCT project_key),
                            COALESCE(MAX(last_at), 0),
                            SUM(CASE WHEN transcript_file IS NOT NULL AND project_exists = 1
                                     THEN 1 ELSE 0 END)
                     FROM history_sessions",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                        ))
                    },
                )
                .map_err(sql("read the history summary"))?;
        Ok(HistorySummary {
            sessions: to_u32(sessions),
            prompts: to_u32(prompts),
            projects: to_u32(projects),
            resumable: resumable.map_or(0, to_u32),
            latest_at: (latest > 0).then(|| to_u64(latest)),
            history_file: record.to_owned(),
            indexed_bytes: self.cursor(record)?,
            error: None,
        })
    }

    /// One session by id, whatever case it is asked with, or `None`.
    pub fn session(&self, session_id: &str) -> Result<Option<HistorySession>> {
        let found = self
            .conn
            .query_row(
                &format!(
                    "{SESSION_COLUMNS}, NULL AS matched
                     FROM history_sessions s {JOINS}
                     WHERE lower(s.session_id) = lower(?)
                     ORDER BY s.session_id = ? DESC
                     LIMIT 1"
                ),
                [session_id, session_id],
                |row| self.session_row(row),
            )
            .optional()
            .map_err(sql("read a history session"))?;
        let Some(mut session) = found else {
            return Ok(None);
        };
        session.last_reply = last_reply(self.conn, &session.session_id)?;
        Ok(Some(session))
    }

    /// Names a session by hand, or clears its name when `name` is null or
    /// only whitespace, so it reads with its derived title again. The name
    /// is kept apart from the derived rows, so a rebuild keeps it. Control
    /// and format characters become spaces: they are invisible in a field
    /// and reorder the row they land in. `None` for a session the index
    /// does not have, and nothing is written for it.
    pub fn rename(&self, session_id: &str, name: Option<&str>) -> Result<Option<HistorySession>> {
        if self.session(session_id)?.is_none() {
            return Ok(None);
        }
        let key = session_id.to_lowercase();
        let clean = clean_name(name.unwrap_or(""));
        if clean.is_empty() {
            self.conn
                .execute("DELETE FROM history_names WHERE session_id = ?", [&key])
                .map_err(sql("clear a history name"))?;
        } else {
            let kept: String = clean.chars().take(HISTORY_NAME_MAX).collect();
            self.conn
                .execute(
                    "INSERT INTO history_names (session_id, name, renamed_at)
                     VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%fZ','now'))
                     ON CONFLICT(session_id) DO UPDATE SET
                       name = excluded.name, renamed_at = excluded.renamed_at",
                    params![key, kept],
                )
                .map_err(sql("name a history session"))?;
        }
        self.session(session_id)
    }

    fn session_row(&self, row: &Row<'_>) -> rusqlite::Result<HistorySession> {
        let project: String = row.get("project")?;
        let first_prompt: String = row.get("first_prompt")?;
        let title_prompt: Option<String> = row.get("title_prompt")?;
        // Derived at read time from which prompt was chosen, so a change to
        // the rule reaches rows an older build indexed.
        let title = session_title_from(&[title_prompt.unwrap_or_else(|| first_prompt.clone())]);
        let archive = row
            .get::<_, Option<String>>("archive_state")?
            .and_then(|state| match state.as_str() {
                "archived" => Some(ArchiveSessionState::Archived),
                "evicted" => Some(ArchiveSessionState::Evicted),
                _ => None,
            });
        let ended_by = match row.get::<_, Option<String>>("row_status")? {
            Some(status) => crate::server::records::ended_by(
                &status,
                row.get::<_, Option<bool>>("row_stopped")?.unwrap_or(false),
                row.get::<_, Option<String>>("row_stopped_by")?.as_deref(),
            ),
            None => None,
        };
        Ok(HistorySession {
            session_id: row.get("session_id")?,
            backend: BackendId::new(row.get::<_, String>("backend")?),
            project_name: project_name(&project),
            project,
            prompt_count: to_u32(row.get("prompt_count")?),
            first_at: to_u64(row.get("first_at")?),
            last_at: to_u64(row.get("last_at")?),
            first_prompt,
            title: title.text,
            title_fallback: title.fallback,
            label: row.get("label")?,
            agent_title: row
                .get::<_, Option<String>>("agent_title")?
                .filter(|title| !title.trim().is_empty()),
            agent: row
                .get::<_, Option<String>>("agent")?
                .map(|agent| agent.trim().to_owned())
                .filter(|agent| !agent.is_empty()),
            permission_mode: row
                .get::<_, Option<String>>("permission_mode")?
                .as_deref()
                .and_then(crate::server::records::permission_mode_from_name),
            transcript_file: row.get("transcript_file")?,
            transcript_bytes: row.get::<_, Option<i64>>("transcript_bytes")?.map(to_u64),
            project_exists: row.get::<_, i64>("project_exists")? == 1,
            archive,
            archived_messages: row.get::<_, Option<i64>>("archived_messages")?.map(to_u32),
            matched: row.get("matched")?,
            parent: row.get("parent")?,
            children: row
                .get::<_, Option<i64>>("children")?
                .map(to_u32)
                .filter(|count| *count > 0),
            branch: row
                .get::<_, Option<String>>("branch")?
                .filter(|branch| !branch.trim().is_empty()),
            profile_id: row.get::<_, Option<i64>>("profile_id")?.map(to_u64),
            host_session_id: row.get::<_, Option<i64>>("host_session_id")?.map(to_u64),
            ended_by,
            exit_code: ended_by
                .and(row.get::<_, Option<i64>>("exit_code")?)
                .and_then(|code| i32::try_from(code).ok()),
            last_report: None,
            matches: None,
            match_count: None,
            last_reply: None,
        })
    }
}

/// The table [`AGENT_TITLES`] is, as a literal for `concat!`.
macro_rules! agent_titles {
    () => {
        "(SELECT conversation, title, MAX(id) AS newest FROM (
           SELECT lower(claude_session_id) AS conversation, title, id FROM sessions
            WHERE title IS NOT NULL AND claude_session_id IS NOT NULL
           UNION ALL
           SELECT lower(last_claude_session_id), title, id FROM sessions
            WHERE title IS NOT NULL AND last_claude_session_id IS NOT NULL
         ) GROUP BY conversation)"
    };
}

/// Each conversation with the title its agent last gave a session in it:
/// the newest session row that was in it, by the conversation it started in
/// or the one a cleared conversation moved it to, and has a title. Columns
/// `conversation` (lower-cased) and `title`. The title is kept on the
/// session's row, so a conversation whose transcript was reaped and that only
/// the archive still holds keeps it too.
pub(crate) const AGENT_TITLES: &str = agent_titles!();

/// The table [`CONVERSATION_AGENTS`] is, as a literal for `concat!`.
macro_rules! conversation_agents {
    () => {
        "(SELECT conversation, agent, permission_mode, parent, branch, profile_id, status,
           stopped, stopped_by, exit_code, held, MAX(id) AS newest FROM (
           SELECT lower(r.claude_session_id) AS conversation, r.agent, r.permission_mode,
             lower(coalesce(r.parent_conversation_id,
               (SELECT coalesce(p.last_claude_session_id, p.claude_session_id)
                 FROM sessions p WHERE p.id = r.parent_session_id))) AS parent,
             r.branch, r.profile_id, r.status, r.stopped, r.stopped_by, r.exit_code,
             CASE WHEN lower(coalesce(r.last_claude_session_id, r.claude_session_id))
               = lower(r.claude_session_id) THEN r.id END AS held, r.id
            FROM sessions r WHERE r.claude_session_id IS NOT NULL
           UNION ALL
           SELECT lower(r.last_claude_session_id), r.agent, r.permission_mode,
             lower(coalesce(r.parent_conversation_id,
               (SELECT coalesce(p.last_claude_session_id, p.claude_session_id)
                 FROM sessions p WHERE p.id = r.parent_session_id))),
             r.branch, r.profile_id, r.status, r.stopped, r.stopped_by, r.exit_code,
             r.id, r.id
            FROM sessions r WHERE r.last_claude_session_id IS NOT NULL
         ) GROUP BY conversation)"
    };
}

/// Each conversation with the agent its newest session row in Floti was
/// started as, and the permission mode that row ran with: what a resume from
/// History composes again, and the mode it keeps. Columns `conversation`
/// (lower-cased), `agent`, null for a session started as none, so a
/// conversation last resumed without its agent has none, and
/// `permission_mode`; then that row's `parent` (the lower-cased conversation
/// the session that started it was in when it did, as its row recorded, else
/// that session's conversation now; null for none), `branch`, `profile_id`,
/// how it ended (`status`, `stopped`, `stopped_by`, `exit_code`), and `held`,
/// its id while this is the conversation it is in, null once it moved on.
pub(crate) const CONVERSATION_AGENTS: &str = conversation_agents!();

/// The columns every session read takes, with what the archive holds for it
/// and the name given by hand joined on: which of those a row has is a
/// property of the row, read in the same query.
const SESSION_COLUMNS: &str =
    "SELECT s.session_id, s.backend, s.project, s.prompt_count, s.first_at, s.last_at,
        s.first_prompt, s.title_prompt, s.transcript_file, s.transcript_bytes, s.project_exists,
        a.state AS archive_state,
        CASE WHEN a.session_id IS NULL THEN NULL ELSE a.message_count END AS archived_messages,
        n.name AS label, t.title AS agent_title, g.agent AS agent,
        g.permission_mode AS permission_mode, g.parent AS parent, c.children AS children,
        g.branch AS branch, g.profile_id AS profile_id, g.held AS host_session_id, g.status AS row_status,
        g.stopped AS row_stopped, g.stopped_by AS row_stopped_by, g.exit_code AS exit_code";

const JOINS: &str = concat!(
    "LEFT JOIN transcript_sessions a ON a.session_id = lower(s.session_id)
     LEFT JOIN history_names n ON n.session_id = lower(s.session_id)
     LEFT JOIN ",
    agent_titles!(),
    " t ON t.conversation = lower(s.session_id)
     LEFT JOIN ",
    conversation_agents!(),
    " g ON g.conversation = lower(s.session_id)
     LEFT JOIN (SELECT k.parent, COUNT(*) AS children FROM ",
    conversation_agents!(),
    " k JOIN history_sessions kh ON lower(kh.session_id) = k.conversation
       WHERE k.parent IS NOT NULL GROUP BY k.parent) c ON c.parent = lower(s.session_id)"
);

/// Removes the prompts of `input.replaced` that their conversation no longer
/// says, and answers how many went and the lines still to add. The prompts a
/// conversation opens with as it did before stay where they are: one that
/// grew keeps all it had.
fn drop_replaced<'l>(
    tx: &Connection,
    backend: &str,
    input: &IndexInput<'l>,
) -> rusqlite::Result<(usize, Vec<&'l PromptLine>)> {
    let mut given: HashMap<&str, Vec<&PromptLine>> = HashMap::new();
    for line in input.lines {
        if input.replaced.contains(&line.session_id) {
            given.entry(&line.session_id).or_default().push(line);
        }
    }
    let mut held = tx.prepare(
        "SELECT seq, backend, project, at, text FROM history_prompts
         WHERE session_id = ? ORDER BY seq",
    )?;
    let mut drop_from =
        tx.prepare("DELETE FROM history_prompts WHERE session_id = ? AND seq >= ?")?;
    let mut removed = 0;
    // How many of each conversation's lines are already held.
    let mut kept: HashMap<&str, usize> = HashMap::new();
    for session in input.replaced {
        let lines = given.get(session.as_str()).map_or(&[][..], Vec::as_slice);
        let mut same = 0;
        let mut rows = held.query([session])?;
        let mut differs_from: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let holds = match lines.get(same) {
                Some(line) => {
                    row.get_ref(1)?.as_str()? == backend
                        && row.get_ref(2)?.as_str()? == line.project
                        && row.get::<_, i64>(3)? == to_i64(line.at)
                        && row.get_ref(4)?.as_str()? == line.text
                }
                None => false,
            };
            if !holds {
                differs_from = Some(row.get(0)?);
                break;
            }
            same += 1;
        }
        drop(rows);
        if let Some(seq) = differs_from {
            removed += drop_from.execute(params![session, seq])?;
        }
        kept.insert(session, same);
    }
    let lines = input
        .lines
        .iter()
        .filter(|line| match kept.get_mut(line.session_id.as_str()) {
            Some(held) if *held > 0 => {
                *held -= 1;
                false
            }
            _ => true,
        })
        .collect();
    Ok((removed, lines))
}

/// Ranks the prompts with no rank yet, and says how many there were.
fn rank_unranked(tx: &Connection) -> rusqlite::Result<usize> {
    let rows: Vec<(i64, String)> = tx
        .prepare("SELECT seq, text FROM history_prompts WHERE title_rank IS NULL")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut set = tx.prepare("UPDATE history_prompts SET title_rank = ? WHERE seq = ?")?;
    for (seq, text) in &rows {
        set.execute(params![title_rank(text), seq])?;
    }
    Ok(rows.len())
}

/// Every session row of `backend`'s computed again from its prompts, and
/// written where it is not what the row holds. `project` and
/// `first_prompt` are the earliest prompt's, joined back on its `seq`;
/// `title_prompt` is the earliest that says something, failing that the
/// earliest that is legible. The transcript columns are left alone, and so
/// is `history_names`.
fn rebuild_sessions(tx: &Connection, backend: &str) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO history_sessions (
           session_id, backend, project, project_key, prompt_count,
           first_at, last_at, first_prompt, title_prompt,
           transcript_file, transcript_bytes, project_exists
         )
         SELECT a.session_id, ?1, f.project, lower(f.project), a.n,
                a.first_at, a.last_at, f.text, COALESCE(t.text, f.text),
                NULL, NULL, 0
         FROM (
           SELECT session_id,
                  COUNT(*) AS n,
                  MIN(at)  AS first_at,
                  MAX(at)  AS last_at,
                  MIN(seq) AS first_seq,
                  COALESCE(
                    MIN(CASE WHEN title_rank = 0 THEN seq END),
                    MIN(CASE WHEN title_rank = 1 THEN seq END)
                  ) AS title_seq
           FROM history_prompts
           WHERE backend = ?1
           GROUP BY session_id
         ) a
         JOIN history_prompts f ON f.seq = a.first_seq
         LEFT JOIN history_prompts t ON t.seq = a.title_seq
         WHERE true
         ON CONFLICT(session_id) DO UPDATE SET
           backend      = excluded.backend,
           project      = excluded.project,
           project_key  = excluded.project_key,
           prompt_count = excluded.prompt_count,
           first_at     = excluded.first_at,
           last_at      = excluded.last_at,
           first_prompt = excluded.first_prompt,
           title_prompt = excluded.title_prompt
         WHERE backend      IS NOT excluded.backend
            OR project      IS NOT excluded.project
            OR project_key  IS NOT excluded.project_key
            OR prompt_count IS NOT excluded.prompt_count
            OR first_at     IS NOT excluded.first_at
            OR last_at      IS NOT excluded.last_at
            OR first_prompt IS NOT excluded.first_prompt
            OR title_prompt IS NOT excluded.title_prompt",
        [backend],
    )?;
    tx.execute(
        "DELETE FROM history_sessions
         WHERE backend = ?1
           AND session_id NOT IN (SELECT session_id FROM history_prompts WHERE backend = ?1)",
        [backend],
    )?;
    Ok(())
}

/// What is on disk now of `backend`'s transcripts, not what was when the
/// row was written: set on each session whose row says otherwise, and
/// cleared on each whose transcript has gone.
fn apply_transcripts(
    tx: &Connection,
    backend: &str,
    transcripts: &BTreeMap<String, TranscriptFile>,
) -> rusqlite::Result<()> {
    type Mark<'t> = (Option<&'t str>, Option<i64>);
    let on_disk: HashMap<String, Mark<'_>> = transcripts
        .iter()
        .map(|(id, transcript)| {
            let mark = (
                Some(transcript.file.as_str()),
                Some(to_i64(transcript.bytes)),
            );
            (id.to_lowercase(), mark)
        })
        .collect();
    let mut stale: Vec<(String, Mark<'_>)> = Vec::new();
    let mut held = tx.prepare(
        "SELECT session_id, lower(session_id), transcript_file, transcript_bytes
         FROM history_sessions WHERE backend = ?",
    )?;
    let mut rows = held.query([backend])?;
    while let Some(row) = rows.next()? {
        let now = on_disk
            .get(row.get_ref(1)?.as_str()?)
            .copied()
            .unwrap_or_default();
        if (row.get_ref(2)?.as_str_or_null()?, row.get(3)?) != now {
            stale.push((row.get(0)?, now));
        }
    }
    let mut mark = tx.prepare(
        "UPDATE history_sessions SET transcript_file = ?, transcript_bytes = ?
         WHERE session_id = ?",
    )?;
    for (session, (file, bytes)) in stale {
        mark.execute(params![file, bytes, session])?;
    }
    Ok(())
}

/// One look per distinct recorded folder, written on the sessions whose row
/// says otherwise. A project recorded under several
/// casings exists when any of them does: on a case-sensitive file system only
/// the spelling on disk answers.
fn apply_project_existence(tx: &Connection, exists: &dyn Fn(&str) -> bool) -> rusqlite::Result<()> {
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT DISTINCT project, project_key FROM history_sessions")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut found: HashMap<String, bool> = HashMap::new();
    for (project, key) in rows {
        if found.get(&key) == Some(&true) {
            continue;
        }
        found.insert(key, exists(&project));
    }
    let mut set = tx.prepare(
        "UPDATE history_sessions SET project_exists = ?1
         WHERE project_key = ?2 AND project_exists IS NOT ?1",
    )?;
    for (key, present) in found {
        set.execute(params![i64::from(present), key])?;
    }
    Ok(())
}

/// How usable a prompt is as a title: 0 says something, 1 is legible but
/// says nothing on its own (`/usage`), 2 has nothing left once cleaned.
///
/// The title rule is [`session_title_from`], which picks the first prompt
/// of rank 0, failing that of rank 1. Its rank is read back from it exactly:
/// a prompt has rank 2 when its own title is a stand-in; otherwise, put
/// before [`RANK_PROBE`] (rank 0), it is chosen over the probe only when it
/// is rank 0. Its title cannot equal the probe's when it is rank 1, because
/// the probe is short enough never to be cut and a prompt cleaned to the
/// probe's text has the probe's rank.
fn title_rank(text: &str) -> i64 {
    let alone = session_title_from(&[text.to_owned()]);
    if alone.fallback {
        return 2;
    }
    let before_probe = session_title_from(&[text.to_owned(), RANK_PROBE.to_owned()]);
    if before_probe.text == alone.text {
        0
    } else {
        1
    }
}

/// A prompt of rank 0, short enough never to be cut.
const RANK_PROBE: &str = "rank probe";

/// A search box's text as a LIKE pattern matching it anywhere, with LIKE's
/// own wildcards made literal.
fn like_pattern(search: &str) -> String {
    let mut escaped = String::with_capacity(search.len() + 2);
    escaped.push('%');
    for c in search.chars() {
        if matches!(c, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped.push('%');
    escaped
}

/// A name as typed, made safe for the row it lands in.
pub(crate) fn clean_name(name: &str) -> String {
    let spaced: String = name
        .chars()
        .map(|c| if is_other(c) { ' ' } else { c })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Unicode's "other" characters: control, format (zero-width and
/// direction marks among them) and private use.
fn is_other(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
            | '\u{E000}'..='\u{F8FF}'
            | '\u{F0000}'..='\u{FFFFD}'
            | '\u{100000}'..='\u{10FFFD}')
}

/// The last segment of a recorded folder, or the folder itself.
fn project_name(project: &str) -> String {
    Path::new(project)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(project)
        .to_owned()
}

pub(super) fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

pub(super) fn to_u32(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub(super) fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests;
