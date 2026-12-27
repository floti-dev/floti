//! The rows of the panels and groups: the `panels` and `groups` tables, read
//! and written in one transaction each.
//!
//! A session is named by its `thread` and never by a row's id. A refusal is
//! an [`Error::Refused`], whose sentence the client that asked is told.

use std::collections::{BTreeSet, HashSet};
use std::io;
use std::path::Path;

use floti_protocol::BackendId;
use floti_protocol::channels::panels::{
    GROUP_NAME_MAX, GROUPS_MAX, GroupAddRequest, KeptGroup, KeptGroups, KeptPanel, KeptPanels,
    OwnerPanels, PANELS_PER_OWNER_MAX, PanelAddRequest, PanelOwner, PanelSession, PanelShows,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use url::Url;

use crate::{Error, Result};

/// A plain terminal as a panel names it: its number, and when it started.
pub(super) type TerminalName = (u64, u64);

/// The panels of every group, in the groups' order, and of every session that
/// runs, oldest first.
pub(super) fn panels(conn: &Connection) -> Result<KeptPanels> {
    let read = || -> rusqlite::Result<KeptPanels> {
        let mut owners = Vec::new();
        for group in read_groups(conn)? {
            owners.push(PanelOwner::Group { group: group.id });
        }
        let mut running = conn.prepare(
            "SELECT thread FROM sessions WHERE status = 'running' AND thread IS NOT NULL \
             ORDER BY id",
        )?;
        let threads = running.query_map([], |row| row.get(0))?;
        for session in threads {
            owners.push(PanelOwner::Session { session: session? });
        }
        owners
            .into_iter()
            .map(|owner| {
                Ok(OwnerPanels {
                    panels: panels_of(conn, &owner)?,
                    owner,
                })
            })
            .collect::<rusqlite::Result<_>>()
            .map(|owners| KeptPanels { owners })
    };
    read().map_err(sql("read the panels"))
}

/// Every group, in the person's order.
pub(super) fn groups(conn: &Connection) -> Result<KeptGroups> {
    read_groups(conn)
        .map(|groups| KeptGroups { groups })
        .map_err(sql("read the groups"))
}

/// Adds a panel, or answers the one that shows the same thing there already.
/// `terminals` are the ones that run.
pub(super) fn add(
    conn: &mut Connection,
    request: &PanelAddRequest,
    terminals: &BTreeSet<TerminalName>,
) -> Result<KeptPanel> {
    const ACTION: &str = "add a panel";
    let shows = Shown::checked(&request.shows, terminals)?;
    if let (PanelOwner::Session { session: owner }, PanelShows::Session { session }) =
        (&request.owner, &request.shows)
        && owner == session
    {
        return Err(refused("A session cannot be put beside itself."));
    }
    let tx = conn.transaction().map_err(sql(ACTION))?;
    known_owner(&tx, &request.owner)?;
    if let PanelShows::Session { session } = &request.shows {
        known_session(&tx, session)?;
    }
    if let Some(maker) = &request.maker {
        known_session(&tx, maker)?;
    }
    let (owner_kind, owner) = owner_columns(&request.owner);
    let there: Option<i64> = tx
        .query_row(
            "SELECT id FROM panels WHERE owner_kind = ?1 AND owner = ?2 AND kind = ?3 AND ref = ?4",
            params![owner_kind, owner, shows.kind, shows.named],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql(ACTION))?;
    let id = match there {
        Some(id) => {
            tx.execute(
                "UPDATE panels SET kept = 1 WHERE id = ?1 AND ?2",
                params![id, request.kept],
            )
            .map_err(sql(ACTION))?;
            id
        }
        None => {
            let place: Option<i64> = request
                .replaces
                .map(|old| {
                    tx.query_row(
                        "DELETE FROM panels WHERE id = ?1 AND owner_kind = ?2 AND owner = ?3 \
                         AND kept = 0 RETURNING position",
                        params![signed(old), owner_kind, owner],
                        |row| row.get(0),
                    )
                    .optional()
                })
                .transpose()
                .map_err(sql(ACTION))?
                .flatten();
            add_row(&tx, &request.owner, &shows, request, place)?
        }
    };
    let panel = tx
        .query_row(
            &format!("SELECT {PANEL_COLUMNS} FROM panels WHERE id = ?1"),
            [id],
            |row| panel_from(&tx, row),
        )
        .map_err(sql(ACTION))?
        .ok_or_else(|| refused(GONE))?;
    tx.commit().map_err(sql(ACTION))?;
    Ok(panel)
}

/// Writes a new panel's row at `place`, or last.
fn add_row(
    tx: &Connection,
    owner: &PanelOwner,
    shows: &Shown,
    request: &PanelAddRequest,
    place: Option<i64>,
) -> Result<i64> {
    const ACTION: &str = "add a panel";
    let (owner_kind, owner) = owner_columns(owner);
    let (count, last): (u32, i64) = tx
        .query_row(
            "SELECT count(*), coalesce(max(position), 0) FROM panels \
             WHERE owner_kind = ?1 AND owner = ?2",
            params![owner_kind, owner],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(sql(ACTION))?;
    if count as usize >= PANELS_PER_OWNER_MAX {
        return Err(refused(format!(
            "There are {PANELS_PER_OWNER_MAX} panels here already, the most there can be."
        )));
    }
    tx.query_row(
        "INSERT INTO panels (owner_kind, owner, kind, ref, maker, kept, position) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
        params![
            owner_kind,
            owner,
            shows.kind,
            shows.named,
            request.maker,
            request.kept,
            place.unwrap_or(last + 1),
        ],
        |row| row.get(0),
    )
    .map_err(sql(ACTION))
}

/// Keeps panel `id`.
pub(super) fn keep(conn: &Connection, id: u64) -> Result<()> {
    let changed = conn
        .execute("UPDATE panels SET kept = 1 WHERE id = ?1", [signed(id)])
        .map_err(sql("keep a panel"))?;
    if changed == 0 {
        return Err(refused(GONE));
    }
    Ok(())
}

/// Takes panel `id` away. One that is gone is done.
pub(super) fn remove(conn: &Connection, id: u64) -> Result<()> {
    conn.execute("DELETE FROM panels WHERE id = ?1", [signed(id)])
        .map(drop)
        .map_err(sql("remove a panel"))
}

/// Puts `owner`'s panels in the order of `wanted`.
pub(super) fn order(conn: &mut Connection, owner: &PanelOwner, wanted: &[u64]) -> Result<()> {
    let mut run = || -> rusqlite::Result<()> {
        let tx = conn.transaction()?;
        let (owner_kind, owner) = owner_columns(owner);
        let there: Vec<i64> = tx
            .prepare(
                "SELECT id FROM panels WHERE owner_kind = ?1 AND owner = ?2 ORDER BY position, id",
            )?
            .query_map(params![owner_kind, owner], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let wanted: Vec<i64> = wanted.iter().map(|id| signed(*id)).collect();
        for (position, id) in (1_i64..).zip(in_order(there, &wanted)) {
            tx.execute(
                "UPDATE panels SET position = ?2 WHERE id = ?1",
                params![id, position],
            )?;
        }
        tx.commit()
    };
    run().map_err(sql("order the panels"))
}

/// Takes away every panel of a terminal that is not one of `running`.
pub(super) fn end_terminals(conn: &mut Connection, running: &BTreeSet<TerminalName>) -> Result<()> {
    let mut run = || -> rusqlite::Result<()> {
        let tx = conn.transaction()?;
        let named: Vec<String> = tx
            .prepare("SELECT DISTINCT ref FROM panels WHERE kind = 'terminal'")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for named in named {
            if !terminal_named(&named).is_some_and(|terminal| running.contains(&terminal)) {
                tx.execute(
                    "DELETE FROM panels WHERE kind = 'terminal' AND ref = ?1",
                    [named],
                )?;
            }
        }
        tx.commit()
    };
    run().map_err(sql("remove the panels of terminals that ended"))
}

/// Makes a group with the sessions given in it, kept, in their order.
pub(super) fn add_group(conn: &mut Connection, request: &GroupAddRequest) -> Result<KeptGroup> {
    const ACTION: &str = "make a group";
    let name = group_name(&request.name)?;
    let mut seen = HashSet::new();
    let sessions: Vec<&String> = request
        .sessions
        .iter()
        .filter(|session| seen.insert(session.as_str()))
        .collect();
    if sessions.len() > PANELS_PER_OWNER_MAX {
        return Err(refused(format!(
            "A group has at most {PANELS_PER_OWNER_MAX} panels."
        )));
    }
    let tx = conn.transaction().map_err(sql(ACTION))?;
    let count: u32 = tx
        .query_row("SELECT count(*) FROM \"groups\"", [], |row| row.get(0))
        .map_err(sql(ACTION))?;
    if count as usize >= GROUPS_MAX {
        return Err(refused(format!(
            "There are {GROUPS_MAX} groups already, the most there can be."
        )));
    }
    let group = tx
        .query_row(
            &format!(
                "INSERT INTO \"groups\" (id, name, position) VALUES (lower(hex(randomblob(8))), \
                 ?1, (SELECT coalesce(max(position), 0) + 1 FROM \"groups\")) \
                 RETURNING {GROUP_COLUMNS}"
            ),
            [name],
            group_from,
        )
        .map_err(sql(ACTION))?;
    for (position, session) in (1_i64..).zip(sessions) {
        known_session(&tx, session)?;
        tx.execute(
            "INSERT INTO panels (owner_kind, owner, kind, ref, kept, position) \
             VALUES ('group', ?1, 'session', ?2, 1, ?3)",
            params![group.id, session, position],
        )
        .map_err(sql(ACTION))?;
    }
    tx.commit().map_err(sql(ACTION))?;
    Ok(group)
}

/// Names group `id`.
pub(super) fn rename_group(conn: &Connection, id: &str, name: &str) -> Result<()> {
    let changed = conn
        .execute(
            "UPDATE \"groups\" SET name = ?2 WHERE id = ?1",
            params![id, group_name(name)?],
        )
        .map_err(sql("name a group"))?;
    if changed == 0 {
        return Err(refused(NO_GROUP));
    }
    Ok(())
}

/// Removes group `id` and its panels, and nothing they show.
pub(super) fn remove_group(conn: &mut Connection, id: &str) -> Result<()> {
    let mut run = || -> rusqlite::Result<()> {
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM panels WHERE owner_kind = 'group' AND owner = ?1",
            [id],
        )?;
        tx.execute("DELETE FROM \"groups\" WHERE id = ?1", [id])?;
        tx.commit()
    };
    run().map_err(sql("remove a group"))
}

/// Puts the groups in the order of `wanted`.
pub(super) fn order_groups(conn: &mut Connection, wanted: &[String]) -> Result<()> {
    let mut run = || -> rusqlite::Result<()> {
        let tx = conn.transaction()?;
        let there = read_groups(&tx)?.into_iter().map(|group| group.id);
        for (position, id) in (1_i64..).zip(in_order(there.collect(), wanted)) {
            tx.execute(
                "UPDATE \"groups\" SET position = ?2 WHERE id = ?1",
                params![id, position],
            )?;
        }
        tx.commit()
    };
    run().map_err(sql("order the groups"))
}

/// How many characters a file's path or a page's address has at most: a list
/// carries every panel, and a client takes one message of so many bytes.
pub(super) const SHOWN_MAX: usize = 4_096;

const GONE: &str = "That panel is gone.";
const NO_GROUP: &str = "There is no such group on this host.";

const PANEL_COLUMNS: &str = "id, kind, ref, maker, kept, opened_at";
const GROUP_COLUMNS: &str = "id, name, created_at";

/// What a panel shows, as its row has it.
struct Shown {
    kind: &'static str,
    named: String,
}

impl Shown {
    /// `shows` as it is kept, or why it is refused.
    fn checked(shows: &PanelShows, terminals: &BTreeSet<TerminalName>) -> Result<Self> {
        let (kind, named) = match shows {
            PanelShows::File { path } => {
                short_enough("path", path)?;
                if !Path::new(path).is_absolute() {
                    return Err(refused(format!("“{path}” is not a whole path.")));
                }
                ("file", path.clone())
            }
            PanelShows::Page { address } => ("page", page_address(address)?),
            PanelShows::Terminal { id, started_at_ms } => {
                if !terminals.contains(&(*id, *started_at_ms)) {
                    return Err(refused(format!("Terminal {id} is not open on this host.")));
                }
                ("terminal", format!("{id}@{started_at_ms}"))
            }
            PanelShows::Session { session } => ("session", session.clone()),
        };
        Ok(Self { kind, named })
    }
}

/// A web page's address without a name or password in it.
fn page_address(address: &str) -> Result<String> {
    // The address is not repeated: it may hold a password.
    let not_a_page = || refused("That is not the address of a web page.");
    let mut url = Url::parse(address.trim()).map_err(|_| not_a_page())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(not_a_page());
    }
    url.set_username("").map_err(|()| not_a_page())?;
    url.set_password(None).map_err(|()| not_a_page())?;
    short_enough("address", url.as_str())?;
    Ok(url.into())
}

fn short_enough(what: &str, said: &str) -> Result<()> {
    if said.chars().count() > SHOWN_MAX {
        return Err(refused(format!(
            "That {what} is too long: a panel's has at most {SHOWN_MAX} characters."
        )));
    }
    Ok(())
}

fn terminal_named(named: &str) -> Option<TerminalName> {
    let (id, started) = named.split_once('@')?;
    Some((id.parse().ok()?, started.parse().ok()?))
}

fn group_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(refused("A group needs a name."));
    }
    if name.chars().count() > GROUP_NAME_MAX {
        return Err(refused(format!(
            "A group's name has at most {GROUP_NAME_MAX} characters."
        )));
    }
    Ok(name)
}

fn known_owner(conn: &Connection, owner: &PanelOwner) -> Result<()> {
    match owner {
        PanelOwner::Session { session } => known_session(conn, session),
        PanelOwner::Group { group } => {
            let there = conn
                .prepare_cached("SELECT 1 FROM \"groups\" WHERE id = ?1")
                .and_then(|mut found| found.exists([group]))
                .map_err(sql("look for a group"))?;
            there.then_some(()).ok_or_else(|| refused(NO_GROUP))
        }
    }
}

fn known_session(conn: &Connection, thread: &str) -> Result<()> {
    let there = conn
        .prepare_cached("SELECT 1 FROM sessions WHERE thread = ?1")
        .and_then(|mut found| found.exists([thread]))
        .map_err(sql("look for a session"))?;
    there
        .then_some(())
        .ok_or_else(|| refused("This host does not know that session."))
}

fn owner_columns(owner: &PanelOwner) -> (&'static str, &str) {
    match owner {
        PanelOwner::Session { session } => ("session", session),
        PanelOwner::Group { group } => ("group", group),
    }
}

fn read_groups(conn: &Connection) -> rusqlite::Result<Vec<KeptGroup>> {
    conn.prepare_cached(&format!(
        "SELECT {GROUP_COLUMNS} FROM \"groups\" ORDER BY position, id"
    ))?
    .query_map([], group_from)?
    .collect()
}

fn group_from(row: &Row<'_>) -> rusqlite::Result<KeptGroup> {
    Ok(KeptGroup {
        id: row.get(0)?,
        name: row.get(1)?,
        created_at: row.get(2)?,
    })
}

fn panels_of(conn: &Connection, owner: &PanelOwner) -> rusqlite::Result<Vec<KeptPanel>> {
    let (owner_kind, owner) = owner_columns(owner);
    let mut select = conn.prepare_cached(&format!(
        "SELECT {PANEL_COLUMNS} FROM panels WHERE owner_kind = ?1 AND owner = ?2 \
         ORDER BY position, id"
    ))?;
    let rows = select.query_map(params![owner_kind, owner], |row| panel_from(conn, row))?;
    // A kind this host cannot read is left out.
    rows.filter_map(rusqlite::Result::transpose).collect()
}

/// A panel's row, or `None` for one that shows what this host cannot read.
fn panel_from(conn: &Connection, row: &Row<'_>) -> rusqlite::Result<Option<KeptPanel>> {
    let named: String = row.get(2)?;
    let mut session = None;
    let shows = match row.get::<_, String>(1)?.as_str() {
        "file" => PanelShows::File { path: named },
        "page" => PanelShows::Page { address: named },
        "terminal" => match terminal_named(&named) {
            Some((id, started_at_ms)) => PanelShows::Terminal { id, started_at_ms },
            None => return Ok(None),
        },
        "session" => {
            session = session_shown(conn, &named)?;
            PanelShows::Session { session: named }
        }
        _ => return Ok(None),
    };
    Ok(Some(KeptPanel {
        id: u64::try_from(row.get::<_, i64>(0)?).unwrap_or(0),
        shows,
        maker: row.get(3)?,
        kept: row.get(4)?,
        opened_at: row.get(5)?,
        session,
    }))
}

/// The session `thread` names, by its newest row.
fn session_shown(conn: &Connection, thread: &str) -> rusqlite::Result<Option<PanelSession>> {
    conn.prepare_cached(
        "SELECT id, coalesce(nullif(label, ''), name), \
         coalesce(last_claude_session_id, claude_session_id), backend \
         FROM sessions WHERE thread = ?1 ORDER BY id DESC LIMIT 1",
    )?
    .query_row([thread], |row| {
        Ok(PanelSession {
            id: u64::try_from(row.get::<_, i64>(0)?).unwrap_or(0),
            name: row.get(1)?,
            conversation_id: row.get(2)?,
            backend: row
                .get::<_, Option<String>>(3)?
                .filter(|id| !id.trim().is_empty())
                .map_or_else(BackendId::claude_code, BackendId::new),
        })
    })
    .optional()
}

/// `there` in the order of `wanted`, each once: what `wanted` does not name
/// follows as it was, and what is not `there` is passed over.
fn in_order<T: PartialEq + Clone>(mut there: Vec<T>, wanted: &[T]) -> Vec<T> {
    let mut ordered = Vec::with_capacity(there.len());
    for id in wanted {
        if let Some(at) = there.iter().position(|other| other == id) {
            ordered.push(there.remove(at));
        }
    }
    ordered.append(&mut there);
    ordered
}

/// An id as its row has it; one past what a row can hold names none.
fn signed(id: u64) -> i64 {
    i64::try_from(id).unwrap_or(-1)
}

fn refused(why: impl Into<String>) -> Error {
    Error::Refused(why.into())
}

fn sql(action: &'static str) -> impl FnOnce(rusqlite::Error) -> Error {
    move |err| Error::io(action, io::Error::other(err))
}
