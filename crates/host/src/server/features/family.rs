//! A session and every session below it, as the host's rows tell: what
//! [`super::changed_files`] and [`super::links`] list one session's with.

use std::collections::HashSet;
use std::path::PathBuf;

use floti_protocol::BackendId;
use rusqlite::{Connection, params};

use crate::server::hosted::{NAME_SHOWN, session_id};
use crate::workspace::worktrees::in_repository;

/// The most sessions above one another that are looked at: a guard against a
/// row that names itself somewhere above.
const DEEPEST: usize = 32;

/// One session's row, as far as this needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Member {
    pub session: u64,
    pub backend: BackendId,
    /// Its lasting id. None for a row from before sessions had one.
    pub thread: Option<String>,
    /// The conversations it was in, the one it is in now last.
    pub conversations: Vec<String>,
    pub cwd: PathBuf,
    /// What it is called on screen.
    pub name: String,
    /// Whether it is below the session asked about.
    pub is_below: bool,
    pub running: bool,
}

/// A session, in all its runs, and every session below it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Family {
    /// The project's folder, never a worktree of it.
    pub project: PathBuf,
    /// Oldest first, but for the session itself, which comes before them all.
    pub members: Vec<Member>,
}

/// The rows [`family`] reads, up to which of them.
fn members_where(which: &str) -> String {
    format!(
        "SELECT id, backend, claude_session_id, last_claude_session_id, cwd, {NAME_SHOWN}, \
         status = 'running', project_path, thread FROM sessions WHERE {which} ORDER BY id"
    )
}

/// Session `session` in every run it had, and every session below it, or
/// `None` where there is no such session. A command an agent started changes
/// nothing by a record, and is not among them.
pub(super) fn family(conn: &Connection, session: u64) -> rusqlite::Result<Option<Family>> {
    let Some(id) = session_id(session) else {
        return Ok(None);
    };
    let read = |row: &rusqlite::Row<'_>, is_below: bool| {
        let backend: Option<String> = row.get(1)?;
        let mut conversations: Vec<String> = Vec::new();
        for conversation in [row.get(2)?, row.get::<_, Option<String>>(3)?] {
            conversations.extend(conversation);
        }
        conversations.dedup();
        let cwd: String = row.get(4)?;
        Ok((
            Member {
                session: row.get::<_, i64>(0)?.unsigned_abs(),
                backend: backend
                    .filter(|id| !id.trim().is_empty())
                    .map_or_else(BackendId::claude_code, BackendId::new),
                conversations,
                cwd: cwd.into(),
                name: row.get(5)?,
                is_below,
                running: row.get(6)?,
                thread: row.get(8)?,
            },
            row.get::<_, Option<String>>(7)?,
        ))
    };
    let mut own = conn.prepare_cached(&members_where(
        "id = ?1 OR thread = (SELECT thread FROM sessions WHERE id = ?1)",
    ))?;
    let own: Vec<(Member, Option<String>)> = own
        .query_map([id.0], |row| read(row, false))?
        .collect::<rusqlite::Result<_>>()?;
    let Some((asked, project)) = own.iter().find(|(member, _)| member.session == session) else {
        return Ok(None);
    };
    let project = project.as_ref().map_or(asked.cwd.clone(), PathBuf::from);
    let project = in_repository(&project).map_or(project, |(project, _)| project);
    let mut members: Vec<Member> = own.into_iter().map(|(member, _)| member).collect();
    let mut seen: HashSet<u64> = members.iter().map(|member| member.session).collect();
    let mut below = conn.prepare_cached(&members_where(
        "child_name IS NOT NULL AND command IS NULL \
         AND (parent_session_id IN (SELECT value FROM json_each(?1)) \
              OR parent_conversation_id IN (SELECT value FROM json_each(?2)))",
    ))?;
    let mut above = 0..members.len();
    for _ in 0..DEEPEST {
        let parents = &members[above.clone()];
        let sessions: Vec<u64> = parents.iter().map(|parent| parent.session).collect();
        let conversations: Vec<&String> = parents
            .iter()
            .flat_map(|parent| &parent.conversations)
            .collect();
        let found: Vec<Member> = below
            .query_map(
                params![
                    serde_json::json!(sessions).to_string(),
                    serde_json::json!(conversations).to_string()
                ],
                |row| read(row, true).map(|(member, _)| member),
            )?
            .collect::<rusqlite::Result<_>>()?;
        let from = members.len();
        members.extend(found.into_iter().filter(|child| seen.insert(child.session)));
        if members.len() == from {
            break;
        }
        above = from..members.len();
    }
    members.sort_by_key(|member| (member.is_below, member.session));
    Ok(Some(Family { project, members }))
}
