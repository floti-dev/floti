//! Where a session's row is written: on spawn, and again when it ends.
//!
//! The rows have the shape of desktop.db's `sessions` table
//! (`packages/core/src/store/schema.ts`): a row is `running` from the spawn,
//! naming the agent backend it runs on, and `exited` with its code, end time
//! and duration once the program ends. The end is written only over a row
//! still running, so an exit reported twice keeps the first code.

use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use floti_protocol::BackendId;
use floti_protocol::channels::common::LaunchedAs;
use rusqlite::{OptionalExtension, params};

use super::SessionExit;
use crate::store::Store;
use crate::{Error, Result};

/// A session's id: its row in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub i64);

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// What the row of a new session records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionRow {
    /// The name the session was started with.
    pub name: String,
    /// The folder it runs in.
    pub cwd: PathBuf,
    /// Its program's arguments.
    pub argv: Vec<String>,
    /// The agent's own id for the conversation, when the launch chose one.
    pub conversation_id: Option<String>,
    /// The agent backend it runs on, which a restore reopens it through.
    pub backend: BackendId,
    /// Where the launch came from.
    pub origin: SessionOrigin,
}

/// What a launch came from, recorded in its row and nowhere else.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionOrigin {
    /// The discovered project it is, when it is one.
    pub project_path: Option<String>,
    /// The saved profile it was launched from.
    pub profile_id: Option<i64>,
    /// The permission mode it was launched with, as the agent spells it, so
    /// a restore reopens it in the mode it had.
    pub permission_mode: Option<String>,
    /// The branch its folder had checked out when it was launched, read
    /// before the spawn: what a session's detail calls the branch at spawn.
    pub branch: Option<String>,
    /// The session that started it with an agent tool, when one did.
    pub parent: Option<ParentLink>,
    /// The agent it was started as: the one its parent started it as, or the
    /// one a person picked when starting it. `None` for no agent.
    pub agent: Option<String>,
    /// What it was launched with beyond its agent, profile and permission
    /// mode, for the session's Details. `None` for a plain command
    /// line.
    pub launched: Option<LaunchedAs>,
    /// The name it runs with Remote Control under, when it runs with it. Its
    /// children are launched with Remote Control under "<this name> ›
    /// <their name>".
    pub remote_control_name: Option<String>,
    /// The ended session whose work this one goes on with, when the launch
    /// brings one back. A resume from History names only the conversation.
    pub goes_on: Option<SessionId>,
    /// The session whose agent started or resumed this one for the user. It is
    /// no parent: nothing of this session is that one's to read, wait on or
    /// stop, and the agent limits alone read it. The row that brings a lost
    /// session back ([`Self::goes_on`]) keeps that one's.
    pub started_by: Option<SessionId>,
    /// Its name was made from what was first typed into its conversation, so
    /// the user sees it and no agent is told it. The row that goes on with
    /// another's work keeps what that one's says.
    pub name_from_prompt: bool,
}

/// What a child's row keeps of the session that started it, so the link
/// outlives both processes: a host restart restores it with the sessions, and
/// a child that outlived its parent is found again by the parent's
/// conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentLink {
    /// The parent's row.
    pub session: SessionId,
    /// The conversation the parent was in when it started this child.
    pub conversation_id: Option<String>,
    /// What the parent calls this child, unique among its children.
    pub name: String,
    /// The command line it runs, for a command child; null for every other
    /// session.
    pub command: Option<String>,
    /// Whether it keeps running when its parent ends.
    pub outlive: bool,
    /// Whether it may start children of its own.
    pub can_start: bool,
    /// Whether it works in a worktree Floti made for it.
    pub worktree: bool,
}

/// The record of sessions: a row on spawn, its end when the program ends.
pub trait SessionLedger: Send + Sync {
    /// Writes the row of a session that has just been spawned.
    fn started(&self, row: &NewSessionRow) -> Result<SessionId>;

    /// Records that session `id` ended with `exit`. A row that is no longer
    /// running is left as it is. The host no longer lists the session by
    /// then.
    fn finished(&self, id: SessionId, exit: &SessionExit) -> Result<()>;

    /// Hands the ledger the last lines of text on session `id`'s screen, just
    /// before its end is recorded and the screen goes: a command child's
    /// parent is told them with its exit. A ledger that keeps none does
    /// nothing.
    fn screen_ended(&self, _id: SessionId, _last_lines: Vec<String>) {}

    /// Records that the host is about to end session `id` itself - a close, a
    /// stop, its parent ending, a quit - before its program exits, so the
    /// exit that follows reads as stopped and not as the program finishing
    /// on its own. A row that is no longer running is left as it is. Nothing
    /// to record is not a failure: a ledger with no row to mark does nothing.
    fn ending(&self, _id: SessionId) {}

    /// Records that session `id` was lost: the session keeper holding it went
    /// away, and how it ended is not known. Where nothing tells the two
    /// apart, it ended with code 1.
    fn lost(&self, id: SessionId) -> Result<()> {
        self.finished(
            id,
            &SessionExit {
                code: 1,
                signal: None,
            },
        )
    }
}

/// The SQL for "now" in the store's timestamp format, as today's app writes.
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";

impl SessionLedger for Mutex<Store> {
    fn started(&self, row: &NewSessionRow) -> Result<SessionId> {
        let argv = serde_json::to_string(&row.argv)
            .map_err(|err| Error::io("record the session's arguments", io::Error::other(err)))?;
        let store = self.lock().unwrap_or_else(PoisonError::into_inner);
        let parent = row.origin.parent.as_ref();
        let launched = row
            .origin
            .launched
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|err| {
                Error::io(
                    "record what the session was launched with",
                    io::Error::other(err),
                )
            })?;
        // A session that resumes a conversation starts with the title the
        // newest row in that conversation had, and is told of on phones as
        // that one was: it is the same work. So it has that one's lasting id
        // too, unless a session that runs has it: the newest row now in the
        // conversation before one that has left it. A command has none.
        let id = store
            .connection()
            .query_row(
                "INSERT INTO sessions (name, cwd, argv, claude_session_id, backend, \
                 project_path, profile_id, permission_mode, branch, parent_session_id, \
                 parent_conversation_id, child_name, agent, command, outlive, can_start, \
                 child_worktree, remote_control_name, launched_as, title, notify_level, \
                 thread, started_by, name_from_prompt, status) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, \
                 ?16, ?17, ?18, ?19, \
                 (SELECT title FROM sessions AS earlier WHERE ?4 IS NOT NULL \
                  AND earlier.title IS NOT NULL \
                  AND (earlier.claude_session_id = ?4 OR earlier.last_claude_session_id = ?4) \
                  ORDER BY earlier.id DESC LIMIT 1), \
                 (SELECT notify_level FROM sessions AS earlier WHERE ?4 IS NOT NULL \
                  AND (earlier.claude_session_id = ?4 OR earlier.last_claude_session_id = ?4) \
                  ORDER BY earlier.id DESC LIMIT 1), \
                 CASE WHEN ?14 IS NULL THEN coalesce( \
                  (SELECT thread FROM sessions AS earlier WHERE earlier.thread IS NOT NULL \
                   AND (earlier.id = ?20 OR earlier.claude_session_id = ?4 \
                    OR earlier.last_claude_session_id = ?4) \
                   AND NOT EXISTS (SELECT 1 FROM sessions AS live \
                    WHERE live.thread = earlier.thread AND live.status = 'running') \
                   ORDER BY earlier.id = ?20 DESC, \
                    coalesce(earlier.last_claude_session_id, earlier.claude_session_id) = ?4 DESC, \
                    earlier.id DESC LIMIT 1), \
                  lower(hex(randomblob(8)))) END, \
                 coalesce(?21, (SELECT started_by FROM sessions AS earlier \
                  WHERE earlier.id = ?20 AND earlier.status = 'lost')), \
                 ?22 OR coalesce((SELECT name_from_prompt FROM sessions AS earlier \
                  WHERE earlier.id = ?20), 0), \
                 'running') RETURNING id",
                params![
                    row.name,
                    row.cwd.to_string_lossy(),
                    argv,
                    row.conversation_id,
                    row.backend.as_str(),
                    row.origin.project_path,
                    row.origin.profile_id,
                    row.origin.permission_mode,
                    row.origin.branch,
                    parent.map(|link| link.session.0),
                    parent.and_then(|link| link.conversation_id.as_deref()),
                    parent.map(|link| link.name.as_str()),
                    row.origin.agent.as_deref(),
                    parent.and_then(|link| link.command.as_deref()),
                    parent.is_some_and(|link| link.outlive),
                    parent.is_some_and(|link| link.can_start),
                    parent.is_some_and(|link| link.worktree),
                    row.origin.remote_control_name,
                    launched,
                    row.origin.goes_on.map(|earlier| earlier.0),
                    row.origin.started_by.map(|by| by.0),
                    row.origin.name_from_prompt,
                ],
                |found| found.get(0),
            )
            .map_err(sql("record the session's start"))?;
        Ok(SessionId(id))
    }

    fn finished(&self, id: SessionId, exit: &SessionExit) -> Result<()> {
        let store = self.lock().unwrap_or_else(PoisonError::into_inner);
        store
            .connection()
            .query_row(
                &format!(
                    "UPDATE sessions SET status = 'exited', exit_code = ?2, ended_at = {NOW}, \
                     duration_ms = CAST((julianday({NOW}) - julianday(started_at)) * 86400000 AS INTEGER) \
                     WHERE id = ?1 AND status = 'running' RETURNING id"
                ),
                params![id.0, i64::from(exit.code)],
                |found| found.get::<_, i64>(0),
            )
            .optional()
            .map_err(sql("record the session's end"))?;
        Ok(())
    }

    fn ending(&self, id: SessionId) {
        let store = self.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(err) = store.connection().execute(
            "UPDATE sessions SET stopped = 1 WHERE id = ?1 AND status = 'running'",
            params![id.0],
        ) {
            log_line!(
                "floti host: {}",
                sql("record that the session is ending")(err)
            );
        }
    }
}

/// The name session `id` runs with Remote Control under, or `None` for a
/// session that runs without it or has no row.
pub fn remote_control_name(store: &Store, id: SessionId) -> Result<Option<String>> {
    store
        .connection()
        .query_row(
            "SELECT remote_control_name FROM sessions WHERE id = ?1",
            [id.0],
            |found| found.get(0),
        )
        .optional()
        .map(Option::flatten)
        .map_err(sql("read a session's Remote Control name"))
}

/// How many starts beyond the starts setting session `id` has been allowed,
/// or 0 for a session with none or no row.
pub fn extra_starts(store: &Store, id: SessionId) -> Result<u32> {
    let extra: Option<i64> = store
        .connection()
        .query_row(
            "SELECT extra_starts FROM sessions WHERE id = ?1",
            [id.0],
            |found| found.get(0),
        )
        .optional()
        .map_err(sql("read a session's extra starts"))?;
    Ok(extra.map_or(0, |extra| u32::try_from(extra).unwrap_or(u32::MAX)))
}

/// Allows session `id` `more` starts beyond the setting, on top of any it was
/// allowed before, and answers the allowance now. Another session's allowance
/// is never touched. `None` when there is no such row.
pub fn allow_starts(store: &Store, id: SessionId, more: u32) -> Result<Option<u32>> {
    let now: Option<i64> = store
        .connection()
        .query_row(
            "UPDATE sessions SET extra_starts = extra_starts + ?2 WHERE id = ?1 \
             RETURNING extra_starts",
            params![id.0, i64::from(more)],
            |found| found.get(0),
        )
        .optional()
        .map_err(sql("allow a session more starts"))?;
    Ok(now.map(|now| u32::try_from(now).unwrap_or(u32::MAX)))
}

fn sql(action: &'static str) -> impl FnOnce(rusqlite::Error) -> Error {
    move |err| Error::io(action, io::Error::other(err))
}

#[cfg(test)]
mod tests;
