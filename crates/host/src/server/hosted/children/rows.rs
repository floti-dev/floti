//! What a child's row says, read and written: the links a start records, the
//! children of a session by row and by conversation, and the sessions a
//! lifetime rule ends. A row is an agent-started child when it has a
//! `child_name`; a session a person started never has one, so it counts
//! toward no limit. One an agent started for the user has none either, and
//! says in `started_by` whose start it was, which the limits count.

use std::io;

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::Profile;
use rusqlite::{OptionalExtension, Row, params};

use crate::server::records::{self, PROFILE_COLUMNS, profile_row};
use crate::session::SessionId;
use crate::store::Store;
use crate::{Error, Result};

/// How far up a chain of parents a depth is counted: past this the chain is a
/// loop, which no start makes, and is read as that deep.
const MAX_DEPTH: u32 = 32;

/// What a start needs to know about the session making it.
pub(super) struct ParentFacts {
    /// The folder it runs in.
    pub cwd: String,
    /// The mode it runs in; none counts as manual.
    pub permission_mode: Option<PermissionMode>,
    /// The conversation it is in now, when its row knows.
    pub conversation_id: Option<String>,
    /// Steps between it and the person's session at the top of its chain: 0
    /// for a person's own session.
    pub depth: u32,
    /// Whether it may start children. A person's session always may.
    pub can_start: bool,
    /// How its own parent calls it, when it is a child.
    pub child_name: Option<String>,
    /// How many starts beyond the starts setting it was allowed.
    pub extra_starts: u32,
    /// The name it runs Remote Control under, when Floti launched it with
    /// Remote Control.
    pub remote_control_name: Option<String>,
}

pub(super) fn parent_facts(store: &Store, id: SessionId) -> Result<ParentFacts> {
    let found = store
        .connection()
        .query_row(
            "SELECT cwd, permission_mode, coalesce(last_claude_session_id, claude_session_id), \
             child_name, can_start, extra_starts, remote_control_name FROM sessions WHERE id = ?1",
            [id.0],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, bool>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, Option<String>>(6)?,
                ))
            },
        )
        .optional()
        .map_err(sql("read the session that is starting an agent"))?;
    let Some((
        cwd,
        mode,
        conversation_id,
        child_name,
        can_start,
        extra_starts,
        remote_control_name,
    )) = found
    else {
        return Err(Error::Refused(
            "Your session is not in this host's record.".to_owned(),
        ));
    };
    Ok(ParentFacts {
        cwd,
        permission_mode: mode.as_deref().and_then(records::permission_mode_from_name),
        conversation_id,
        depth: depth_of(store, id)?,
        can_start: child_name.is_none() || can_start,
        child_name,
        extra_starts: u32::try_from(extra_starts).unwrap_or(0),
        remote_control_name: remote_control_name.filter(|name| !name.trim().is_empty()),
    })
}

/// Steps between session `id` and the top of its chain of parents.
fn depth_of(store: &Store, id: SessionId) -> Result<u32> {
    let mut depth = 0;
    let mut at = id.0;
    while depth < MAX_DEPTH {
        let parent: Option<i64> = store
            .connection()
            .query_row(
                "SELECT parent_session_id FROM sessions WHERE id = ?1 AND child_name IS NOT NULL",
                [at],
                |row| row.get(0),
            )
            .optional()
            .map(Option::flatten)
            .map_err(sql("read a session's depth"))?;
        match parent {
            Some(parent) => {
                depth += 1;
                at = parent;
            }
            None => break,
        }
    }
    // A child whose parent's row is gone is still a child: its depth counts
    // its own step.
    if depth == 0 && is_child(store, id)? {
        depth = 1;
    }
    Ok(depth)
}

fn is_child(store: &Store, id: SessionId) -> Result<bool> {
    store
        .connection()
        .query_row(
            "SELECT child_name IS NOT NULL FROM sessions WHERE id = ?1",
            [id.0],
            |row| row.get(0),
        )
        .optional()
        .map(|found| found.unwrap_or(false))
        .map_err(sql("read a session's depth"))
}

/// One child's row.
pub(super) struct ChildRow {
    pub id: SessionId,
    pub name: String,
    pub agent: Option<String>,
    pub backend: String,
    pub cwd: String,
    pub branch: Option<String>,
    pub started_at: String,
    pub outlive: bool,
    pub can_start: bool,
    /// Whether the row says it is running.
    pub running: bool,
    /// Whether it was lost, with the computer or with what held it.
    pub lost: bool,
    /// Whether it works in a worktree Floti made for it.
    pub worktree: bool,
    /// The conversation it is in now, when its row knows: what a resume
    /// reopens.
    pub conversation_id: Option<String>,
    /// The mode it ran in.
    pub permission_mode: Option<PermissionMode>,
    /// The profile it ran under.
    pub profile_id: Option<i64>,
    /// The command line it runs, for a command child; none for an agent.
    pub command: Option<String>,
}

impl ChildRow {
    /// Whether it is a command child: a plain command its parent watches, not
    /// an agent. It counts toward none of the agent limits.
    pub fn is_command(&self) -> bool {
        self.command.is_some()
    }
}

const CHILD_COLUMNS: &str = "id, child_name, agent, backend, cwd, branch, started_at, outlive, \
     can_start, status, child_worktree, \
     coalesce(last_claude_session_id, claude_session_id), permission_mode, profile_id, command";

fn child_row(row: &Row<'_>) -> rusqlite::Result<ChildRow> {
    let status: String = row.get(9)?;
    Ok(ChildRow {
        id: SessionId(row.get(0)?),
        name: row.get(1)?,
        agent: row.get(2)?,
        backend: row
            .get::<_, Option<String>>(3)?
            .filter(|backend| !backend.trim().is_empty())
            .unwrap_or_default(),
        cwd: row.get(4)?,
        branch: row.get(5)?,
        started_at: row.get(6)?,
        outlive: row.get(7)?,
        can_start: row.get(8)?,
        running: status == "running",
        lost: status == "lost",
        worktree: row.get(10)?,
        conversation_id: row
            .get::<_, Option<String>>(11)?
            .filter(|id| !id.trim().is_empty()),
        permission_mode: row
            .get::<_, Option<String>>(12)?
            .as_deref()
            .and_then(records::permission_mode_from_name),
        profile_id: row.get(13)?,
        command: row.get(14)?,
    })
}

/// Every child `parent` has started, running or not, oldest first: the rows
/// that name its row and, when its conversation is known, the rows that name
/// that conversation, which are the ones an earlier session in it started.
pub(super) fn children_of(
    store: &Store,
    parent: SessionId,
    conversation: Option<&str>,
) -> Result<Vec<ChildRow>> {
    let mut select = store
        .connection()
        .prepare(&format!(
            "SELECT {CHILD_COLUMNS} FROM sessions WHERE child_name IS NOT NULL \
             AND (parent_session_id = ?1 \
                  OR (?2 IS NOT NULL AND parent_conversation_id = ?2)) \
             ORDER BY id"
        ))
        .map_err(sql("read an agent's children"))?;
    select
        .query_map(params![parent.0, conversation], child_row)
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read an agent's children"))
}

/// The starts a session has made, from its agent children's rows `made`,
/// oldest first: all of them but each lost one that a later row of its name
/// goes on from, since bringing back what a crash took uses up no start.
pub(super) fn starts_of<'a>(made: &[&'a ChildRow]) -> Vec<&'a ChildRow> {
    made.iter()
        .enumerate()
        .filter(|(at, child)| {
            !(child.lost
                && made[at + 1..]
                    .iter()
                    .any(|later| later.name.eq_ignore_ascii_case(&child.name)))
        })
        .map(|(_, child)| *child)
        .collect()
}

/// The sessions the user has as their own that `parent`'s agent started or
/// resumed, running or not, oldest first: by its row or, when its
/// conversation is known, by an earlier session in it. A lost one and the row
/// it came back as are one start, as a child's are.
pub(super) fn started_for_the_user(
    store: &Store,
    parent: SessionId,
    conversation: Option<&str>,
) -> Result<Vec<SessionId>> {
    let mut select = store
        .connection()
        .prepare(
            "SELECT id FROM sessions AS own WHERE (started_by = ?1 \
             OR (?2 IS NOT NULL AND started_by IN (SELECT by.id FROM sessions AS by \
                 WHERE coalesce(by.last_claude_session_id, by.claude_session_id) = ?2))) \
             AND NOT (status = 'lost' AND EXISTS (SELECT 1 FROM sessions AS later \
                 WHERE later.id > own.id AND later.thread = own.thread \
                 AND later.started_by = own.started_by)) \
             ORDER BY id",
        )
        .map_err(sql("read the sessions an agent started for the user"))?;
    select
        .query_map(params![parent.0, conversation], |row| {
            row.get(0).map(SessionId)
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the sessions an agent started for the user"))
}

/// Calls `parent`'s child `from` by the name `to`, on every row of that name,
/// in its news and in its notices, so that a wait, a resume and the user's
/// window all know it by the new one. The running session `session` takes
/// `session_name` as what the user's window calls it.
pub(super) fn rename_child(
    store: &Store,
    parent: SessionId,
    conversation: Option<&str>,
    from: &str,
    to: &str,
    (session, session_name): (SessionId, &str),
) -> Result<()> {
    const ACTION: &str = "rename an agent";
    let tx = store
        .connection()
        .unchecked_transaction()
        .map_err(sql(ACTION))?;
    let of_parent = "(parent_session_id = ?1 OR (?2 IS NOT NULL AND parent_conversation_id = ?2))";
    tx.execute(
        &format!(
            "UPDATE sessions SET child_name = ?4 \
             WHERE child_name = ?3 COLLATE NOCASE AND {of_parent}"
        ),
        params![parent.0, conversation, from, to],
    )
    .and_then(|_| {
        tx.execute(
            "UPDATE sessions SET name = ?2 WHERE id = ?1",
            params![session.0, session_name],
        )
    })
    .and_then(|_| {
        tx.execute(
            &format!(
                "UPDATE agent_inbox SET child_name = ?4 \
                 WHERE child_name = ?3 COLLATE NOCASE AND {of_parent}"
            ),
            params![parent.0, conversation, from, to],
        )
    })
    .and_then(|_| {
        tx.execute(
            "UPDATE notices SET child_name = ?3 \
             WHERE child_name = ?2 COLLATE NOCASE AND parent_session_id = ?1",
            params![parent.0, from, to],
        )
    })
    .and_then(|_| tx.commit())
    .map_err(sql(ACTION))
}

/// Every session an agent started that the rows say is running, a child or
/// one it started for the user. A command child is not an agent: it is left
/// out, so it fills no agent limit.
pub(super) fn agent_sessions_running(store: &Store) -> Result<Vec<SessionId>> {
    let mut select = store
        .connection()
        .prepare(
            "SELECT id FROM sessions WHERE (child_name IS NOT NULL OR started_by IS NOT NULL) \
             AND command IS NULL AND status = 'running'",
        )
        .map_err(sql("read the agent sessions running"))?;
    select
        .query_map([], |row| row.get(0).map(SessionId))
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the agent sessions running"))
}

/// A session the rows say is running, and where.
pub(super) struct RunningSession {
    pub id: SessionId,
    pub cwd: String,
    /// What to call it: its agent name when an agent started it, else its
    /// session name.
    pub label: String,
}

/// Every session the rows say is running, agent-started or not.
pub(super) fn running_sessions(store: &Store) -> Result<Vec<RunningSession>> {
    let mut select = store
        .connection()
        .prepare(&format!(
            "SELECT id, cwd, COALESCE(child_name, {NAME_FOR_AGENTS}) FROM sessions \
                 WHERE status = 'running'"
        ))
        .map_err(sql("read the sessions running"))?;
    select
        .query_map([], |row| {
            Ok(RunningSession {
                id: SessionId(row.get(0)?),
                cwd: row.get(1)?,
                label: row.get(2)?,
            })
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the sessions running"))
}

/// The agent-started rows below `root`, nearest first, however deep.
pub(super) fn descendants(store: &Store, root: SessionId) -> Result<Vec<ChildRow>> {
    let mut select = store
        .connection()
        .prepare(&format!(
            "WITH RECURSIVE tree(id) AS ( \
               SELECT id FROM sessions WHERE parent_session_id = ?1 AND child_name IS NOT NULL \
               UNION \
               SELECT s.id FROM sessions s JOIN tree t ON s.parent_session_id = t.id \
               WHERE s.child_name IS NOT NULL) \
             SELECT {CHILD_COLUMNS} FROM sessions WHERE id IN (SELECT id FROM tree) ORDER BY id"
        ))
        .map_err(sql("read the agents below a session"))?;
    select
        .query_map([root.0], child_row)
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the agents below a session"))
}

/// The running children of `parent` that end when it does: the ones not
/// started to outlive it.
pub(super) fn ending_with(store: &Store, parent: SessionId) -> Result<Vec<SessionId>> {
    let mut select = store
        .connection()
        .prepare(
            "SELECT id FROM sessions WHERE parent_session_id = ?1 AND child_name IS NOT NULL \
             AND outlive = 0 AND status = 'running' ORDER BY id",
        )
        .map_err(sql("read the agents that end with a session"))?;
    select
        .query_map([parent.0], |row| row.get(0).map(SessionId))
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the agents that end with a session"))
}

/// What closing a running session ends beyond itself and leaves running.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ClosePlan {
    /// The running agent-started sessions that end with it, nearest first,
    /// each with the name its parent calls it: its children not started to
    /// outlive it, and theirs the same way.
    pub ending: Vec<(SessionId, String)>,
    /// The running agent-started sessions below it that were started to
    /// outlive their parent, reached through the sessions that end. What such
    /// a session started goes on with it.
    pub outliving: Vec<(SessionId, String)>,
}

/// What closing session `root` ends and what keeps running.
pub(super) fn close_plan(store: &Store, root: SessionId) -> Result<ClosePlan> {
    let mut select = store
        .connection()
        .prepare(
            "SELECT id, parent_session_id, child_name, outlive FROM sessions \
             WHERE child_name IS NOT NULL AND status = 'running' ORDER BY id",
        )
        .map_err(sql("read the agents running"))?;
    let running = select
        .query_map([], |row| {
            Ok((
                SessionId(row.get(0)?),
                row.get::<_, Option<i64>>(1)?.map(SessionId),
                row.get::<_, String>(2)?,
                row.get::<_, bool>(3)?,
            ))
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the agents running"))?;
    let mut plan = ClosePlan::default();
    let mut level = vec![root];
    // A chain is bounded by the depth limit; the cap only guards a loop.
    for _ in 0..MAX_DEPTH {
        let mut next = Vec::new();
        for (id, parent, name, outlive) in &running {
            if !parent.is_some_and(|parent| level.contains(&parent)) || *id == root {
                continue;
            }
            if *outlive {
                plan.outliving.push((*id, name.clone()));
            } else {
                plan.ending.push((*id, name.clone()));
                next.push(*id);
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    Ok(plan)
}

/// The running children that were not started to outlive their parent and
/// whose parent is not running: what is left of a parent that ended while
/// nobody was ending its children.
pub(super) fn orphans(store: &Store) -> Result<Vec<SessionId>> {
    let mut select = store
        .connection()
        .prepare(
            "SELECT s.id FROM sessions s WHERE s.status = 'running' \
             AND s.child_name IS NOT NULL AND s.outlive = 0 \
             AND s.parent_session_id IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM sessions p WHERE p.id = s.parent_session_id \
                             AND p.status = 'running')",
        )
        .map_err(sql("read the agents whose parent has ended"))?;
    select
        .query_map([], |row| row.get(0).map(SessionId))
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the agents whose parent has ended"))
}

/// Whether session `id`'s row says it is running.
pub(super) fn is_running(store: &Store, id: SessionId) -> Result<bool> {
    store
        .connection()
        .query_row(
            "SELECT status = 'running' FROM sessions WHERE id = ?1",
            [id.0],
            |row| row.get(0),
        )
        .optional()
        .map(|found| found.unwrap_or(false))
        .map_err(sql("read whether a session runs"))
}

/// A child's place among its parent's agents: what the parent calls it and
/// whose it is. Read when an event is written, never kept: a child may be
/// handed to a resumed parent in between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Link {
    pub name: String,
    pub parent: SessionId,
    pub conversation: Option<String>,
}

const LINK_COLUMNS: &str = "child_name, parent_session_id, parent_conversation_id";

fn link_row(row: &Row<'_>) -> rusqlite::Result<Link> {
    Ok(Link {
        name: row.get(0)?,
        parent: SessionId(row.get(1)?),
        conversation: row.get(2)?,
    })
}

/// The link of session `id`, when it is a child with a parent.
pub(super) fn link_of(store: &Store, id: SessionId) -> Result<Option<Link>> {
    store
        .connection()
        .query_row(
            &format!(
                "SELECT {LINK_COLUMNS} FROM sessions WHERE id = ?1 \
                 AND child_name IS NOT NULL AND parent_session_id IS NOT NULL"
            ),
            [id.0],
            link_row,
        )
        .optional()
        .map_err(sql("read an agent's parent"))
}

/// How a child's session ended, as its row says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Ended {
    pub link: Link,
    pub exit_code: Option<i32>,
    /// Who ended it, when the host did rather than its program finishing on
    /// its own.
    pub stopped_by: Option<records::StoppedBy>,
    /// Whether it is a command child, not an agent.
    pub command: bool,
    /// Whether it was lost: what held it went away, and how it ended is not
    /// known.
    pub lost: bool,
}

/// The link and ending of child `id`, when it is a child with a parent.
pub(super) fn ended_of(store: &Store, id: SessionId) -> Result<Option<Ended>> {
    store
        .connection()
        .query_row(
            &format!(
                "SELECT {LINK_COLUMNS}, exit_code, stopped, stopped_by, command IS NOT NULL, \
                 status = 'lost' FROM sessions WHERE id = ?1 \
                 AND child_name IS NOT NULL AND parent_session_id IS NOT NULL"
            ),
            [id.0],
            |row| {
                let stopped: bool = row.get(4)?;
                let stopped_by: Option<String> = row.get(5)?;
                Ok(Ended {
                    command: row.get(6)?,
                    lost: row.get(7)?,
                    link: link_row(row)?,
                    // The column holds the code as the OS gave it (a `u32`).
                    // Windows reports an NTSTATUS such as 0xC0000005 that
                    // way; the signed value (-1073741819) is what
                    // PowerShell's `$LASTEXITCODE` says, so keep the low 32
                    // bits and never drop or clamp it.
                    exit_code: row.get::<_, Option<i64>>(3)?.map(|code| code as i32),
                    stopped_by: stopped.then(|| records::stopped_by_of(stopped_by.as_deref())),
                })
            },
        )
        .optional()
        .map_err(sql("read how an agent ended"))
}

/// What an agent is told a session is called: the name the user gave it, or
/// the one it was started with. One whose name was made from what was first
/// typed into it goes by its agent's title, or is "untitled": that text is a
/// part of its conversation.
const NAME_FOR_AGENTS: &str = "CASE WHEN name_from_prompt \
     THEN coalesce(nullif(trim(title), ''), 'untitled') ELSE name END";

/// What an agent is told session `id` is called ([`NAME_FOR_AGENTS`]).
/// Whatever goes into an answer, or into what is typed for an agent, names a
/// session by this and never by [`label_of`].
pub(super) fn name_for_agents(store: &Store, id: SessionId) -> Result<Option<String>> {
    store
        .connection()
        .query_row(
            &format!(
                "SELECT coalesce(nullif(label, ''), {NAME_FOR_AGENTS}) FROM sessions WHERE id = ?1"
            ),
            [id.0],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql("read a session's name"))
}

/// What the user's window calls session `id`: its label, or its name when it
/// has none.
pub(super) fn label_of(store: &Store, id: SessionId) -> Result<Option<String>> {
    store
        .connection()
        .query_row(
            "SELECT coalesce(nullif(label, ''), name) FROM sessions WHERE id = ?1",
            [id.0],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql("read a session's name"))
}

/// Whether the child in the row `sessions` was started to outlive its parent,
/// as the first row of its name says. A child brought back while no parent of
/// its runs is marked to outlive the one it lost ([`outlive_as_started`] says
/// what it was), so its own row may not say.
const OUTLIVE_AS_STARTED: &str = "(SELECT first.outlive FROM sessions AS first \
     WHERE first.child_name = sessions.child_name \
     AND (first.parent_session_id = sessions.parent_session_id \
          OR first.parent_conversation_id = sessions.parent_conversation_id) \
     ORDER BY first.id LIMIT 1)";

/// Whether child `id` was started to outlive its parent, whatever was made of
/// it since.
pub(super) fn outlive_as_started(store: &Store, id: SessionId) -> Result<bool> {
    store
        .connection()
        .query_row(
            &format!("SELECT {OUTLIVE_AS_STARTED} FROM sessions WHERE id = ?1"),
            [id.0],
            |row| row.get::<_, Option<bool>>(0),
        )
        .map(Option::unwrap_or_default)
        .map_err(sql("read whether an agent outlives its parent"))
}

/// Makes the running children of the sessions that were in `conversation_id`
/// the children of `session`, which is now in it: the ones whose parent is
/// not running any more, and so would be nobody's. Theirs are those that name
/// the conversation, and those that name the row of a session last in it,
/// which had cleared its conversation since it started them. Each outlives
/// `session` or not as it was started to. The ids re-adopted.
pub(super) fn readopt(
    store: &Store,
    session: SessionId,
    conversation_id: &str,
) -> Result<Vec<SessionId>> {
    let mut update = store
        .connection()
        .prepare(&format!(
            "UPDATE sessions SET parent_session_id = ?1, parent_conversation_id = ?2, \
                 outlive = {OUTLIVE_AS_STARTED} \
                 WHERE child_name IS NOT NULL AND status = 'running' \
                 AND (parent_conversation_id = ?2 OR parent_session_id IN ( \
                      SELECT id FROM sessions \
                      WHERE coalesce(last_claude_session_id, claude_session_id) = ?2)) \
                 AND id != ?1 AND parent_session_id IS NOT ?1 \
                 AND NOT EXISTS (SELECT 1 FROM sessions p \
                                 WHERE p.id = sessions.parent_session_id \
                                 AND p.status = 'running') \
                 RETURNING id"
        ))
        .map_err(sql("re-adopt an agent's children"))?;
    update
        .query_map(params![session.0, conversation_id], |row| {
            row.get(0).map(SessionId)
        })
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("re-adopt an agent's children"))
}

/// Every saved profile, oldest first.
pub(super) fn profiles(store: &Store) -> Result<Vec<Profile>> {
    let mut select = store
        .connection()
        .prepare(&format!(
            "SELECT {PROFILE_COLUMNS} FROM profiles ORDER BY id"
        ))
        .map_err(sql("read the profiles"))?;
    select
        .query_map([], profile_row)
        .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
        .map_err(sql("read the profiles"))
}

fn sql(action: &'static str) -> impl Fn(rusqlite::Error) -> Error {
    move |err| Error::io(action, io::Error::other(err))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use floti_protocol::BackendId;

    use super::*;
    use crate::session::{NewSessionRow, ParentLink, SessionExit, SessionLedger, SessionOrigin};
    use crate::testkit::TestDirs;

    /// A parent and its command child in a store, the child ended with `code`.
    fn ended_child(code: u32) -> (TestDirs, Mutex<Store>, SessionId) {
        let dirs = TestDirs::new();
        let store = Mutex::new(Store::open(&dirs.data).unwrap());
        let row = |name: &str, parent: Option<ParentLink>| NewSessionRow {
            name: name.to_owned(),
            cwd: dirs.folder("work"),
            argv: Vec::new(),
            conversation_id: None,
            backend: BackendId::claude_code(),
            origin: SessionOrigin {
                parent,
                ..SessionOrigin::default()
            },
        };
        let parent = store.started(&row("lead", None)).unwrap();
        let link = ParentLink {
            session: parent,
            conversation_id: None,
            name: "tests".to_owned(),
            command: Some("pnpm test".to_owned()),
            outlive: false,
            can_start: false,
            worktree: false,
        };
        let child = store.started(&row("lead-tests", Some(link))).unwrap();
        store
            .finished(child, &SessionExit { code, signal: None })
            .unwrap();
        (dirs, store, child)
    }

    /// A store with sessions in it, each in a conversation of its own.
    struct Family {
        store: Mutex<Store>,
        /// Last: fields drop in order.
        dirs: TestDirs,
    }

    impl Family {
        fn new() -> Self {
            let dirs = TestDirs::new();
            let store = Mutex::new(Store::open(&dirs.data).unwrap());
            Self { store, dirs }
        }

        fn start(&self, conversation: &str, parent: Option<ParentLink>) -> SessionId {
            self.start_as(
                conversation,
                SessionOrigin {
                    parent,
                    ..SessionOrigin::default()
                },
            )
        }

        fn start_as(&self, conversation: &str, origin: SessionOrigin) -> SessionId {
            self.store
                .started(&NewSessionRow {
                    name: conversation.to_owned(),
                    cwd: self.dirs.folder("work"),
                    argv: Vec::new(),
                    conversation_id: Some(conversation.to_owned()),
                    backend: BackendId::claude_code(),
                    origin,
                })
                .unwrap()
        }

        /// Everything that runs is lost.
        fn crash(&self) {
            records::reconcile_running(&self.store.lock().unwrap(), &[]).unwrap();
        }

        fn child(&self, parent: SessionId, id: SessionId) -> ChildRow {
            children_of(&self.store.lock().unwrap(), parent, None)
                .unwrap()
                .into_iter()
                .find(|child| child.id == id)
                .expect("a child of its parent")
        }
    }

    fn builder(parent: SessionId, conversation: &str, outlive: bool) -> ParentLink {
        ParentLink {
            session: parent,
            conversation_id: Some(conversation.to_owned()),
            name: "builder".to_owned(),
            command: None,
            outlive,
            can_start: false,
            worktree: false,
        }
    }

    #[test]
    fn a_child_brought_back_alone_is_its_parents_again_and_outlives_it_as_it_was_started_to() {
        for outlive in [false, true] {
            let family = Family::new();
            let lead = family.start("lead", None);
            family.start("building", Some(builder(lead, "lead", outlive)));
            family.crash();
            // Alone, it is marked to outlive the parent it lost.
            let alone = family.start("building", Some(builder(lead, "lead", true)));
            let again = family.start("lead", None);
            {
                let store = family.store.lock().unwrap();
                assert_eq!(outlive_as_started(&store, alone).unwrap(), outlive);
                assert_eq!(readopt(&store, again, "lead").unwrap(), [alone]);
            }
            assert_eq!(family.child(again, alone).outlive, outlive);
        }
    }

    #[test]
    fn a_parent_that_had_cleared_its_conversation_gets_its_children_back_and_a_running_one_keeps_its_own()
     {
        let family = Family::new();
        let lead = family.start("before", None);
        let child = family.start("building", Some(builder(lead, "before", true)));
        records::record_conversation(&family.store.lock().unwrap(), lead, "after").unwrap();
        // While its parent runs, it is nobody else's.
        let second = family.start("after", None);
        assert!(
            readopt(&family.store.lock().unwrap(), second, "after")
                .unwrap()
                .is_empty()
        );
        records::record_lost(&family.store.lock().unwrap(), lead).unwrap();
        assert_eq!(
            readopt(&family.store.lock().unwrap(), second, "after").unwrap(),
            [child]
        );
        assert_eq!(
            parent_conversation(&family, child).as_deref(),
            Some("after")
        );
    }

    fn parent_conversation(family: &Family, child: SessionId) -> Option<String> {
        family
            .store
            .lock()
            .unwrap()
            .connection()
            .query_row(
                "SELECT parent_conversation_id FROM sessions WHERE id = ?1",
                [child.0],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn a_lost_child_and_the_row_it_came_back_as_are_one_start_and_a_resume_is_one_more() {
        let family = Family::new();
        let lead = family.start("lead", None);
        let link = || Some(builder(lead, "lead", false));
        let starts = || {
            let made = children_of(&family.store.lock().unwrap(), lead, None).unwrap();
            starts_of(&made.iter().collect::<Vec<_>>()).len()
        };
        let first = family.start("building", link());
        records::record_lost(&family.store.lock().unwrap(), first).unwrap();
        assert_eq!(starts(), 1);
        let restored = family.start("building", link());
        assert_eq!(starts(), 1);
        family
            .store
            .finished(
                restored,
                &SessionExit {
                    code: 0,
                    signal: None,
                },
            )
            .unwrap();
        family.start("building", link());
        assert_eq!(starts(), 2);
    }

    #[test]
    fn a_session_named_after_its_first_prompt_is_untitled_to_agents_until_it_is_named() {
        let family = Family::new();
        let resumed = family.start_as(
            "delete the staging database",
            SessionOrigin {
                name_from_prompt: true,
                ..SessionOrigin::default()
            },
        );
        let plain = family.start("work", None);
        let told = |id| {
            let store = family.store.lock().unwrap();
            name_for_agents(&store, id).unwrap().unwrap()
        };
        assert_eq!(told(plain), "work");
        assert_eq!(told(resumed), "untitled");
        // The session that brings it back is no more told of.
        family.crash();
        let again = family.start_as(
            "delete the staging database",
            SessionOrigin {
                goes_on: Some(resumed),
                ..SessionOrigin::default()
            },
        );
        assert_eq!(told(again), "untitled");
        assert_eq!(
            running_sessions(&family.store.lock().unwrap()).unwrap()[0].label,
            "untitled"
        );
        records::set_title(&family.store.lock().unwrap(), again, "Staging").unwrap();
        assert_eq!(told(again), "Staging");
        family
            .store
            .lock()
            .unwrap()
            .connection()
            .execute(
                "UPDATE sessions SET label = 'Mine' WHERE id = ?1",
                [again.0],
            )
            .unwrap();
        assert_eq!(told(again), "Mine");
    }

    #[test]
    fn a_session_of_the_users_that_is_restored_still_counts_for_who_started_it_and_once() {
        let family = Family::new();
        let lead = family.start("lead", None);
        let own = |goes_on, started_by| SessionOrigin {
            goes_on,
            started_by,
            ..SessionOrigin::default()
        };
        let first = family.start_as("own", own(None, Some(lead)));
        let of_lead = || started_for_the_user(&family.store.lock().unwrap(), lead, None).unwrap();
        let on_host = || agent_sessions_running(&family.store.lock().unwrap()).unwrap();
        assert_eq!((of_lead(), on_host()), (vec![first], vec![first]));
        family.crash();
        assert_eq!((of_lead(), on_host()), (vec![first], Vec::new()));
        let restored = family.start_as("own", own(Some(first), None));
        assert_eq!((of_lead(), on_host()), (vec![restored], vec![restored]));
        // One that ended, which the user then resumes, is the user's start.
        family
            .store
            .finished(
                restored,
                &SessionExit {
                    code: 0,
                    signal: None,
                },
            )
            .unwrap();
        family.start_as("own", own(Some(restored), None));
        assert_eq!((of_lead(), on_host()), (vec![restored], Vec::new()));
    }

    #[test]
    fn a_command_that_exited_above_i32_reads_as_the_signed_code_powershell_says() {
        // 0xC0000005, which Windows reports as a u32; PowerShell's
        // $LASTEXITCODE says -1073741819.
        let (_dirs, store, child) = ended_child(0xC000_0005);
        let ended = ended_of(&store.lock().unwrap(), child).unwrap().unwrap();
        assert_eq!(ended.exit_code, Some(-1_073_741_819));
        assert_eq!(ended.stopped_by, None);
        assert!(ended.command, "a command child reads as one");
    }

    #[test]
    fn a_code_that_fits_i32_reads_as_it_was_and_the_largest_u32_reads_minus_one() {
        for (code, read) in [(0, 0), (3, 3), (i32::MAX as u32, i32::MAX), (u32::MAX, -1)] {
            let (_dirs, store, child) = ended_child(code);
            let ended = ended_of(&store.lock().unwrap(), child).unwrap().unwrap();
            assert_eq!(ended.exit_code, Some(read), "{code}");
        }
    }
}
