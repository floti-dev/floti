//! Profile rows in today's `profiles` table.
//!
//! A profile is edited and launched whole and never queried by its parts, so
//! its lists are JSON columns, and this is a straight mapping both ways.

use std::io;

use floti_protocol::channels::sessions::{PiOptions, Profile, ProfileDraft};
use rusqlite::{Connection, OptionalExtension, ToSql, params};
use serde::Serialize;

use super::choices::{saved_choices, to_column};
use super::document::profile_draft;
use crate::server::records::{PROFILE_COLUMNS, profile_row};
use crate::{Error, Result};

/// "Now" in the store's timestamp format, as today's app writes it.
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";

/// Pinned first in their order, then the rest by name without case. The
/// pin is null for an unpinned profile and SQLite sorts nulls first, so the
/// order is a computed key rather than the plain column.
pub fn list(conn: &Connection) -> Result<Vec<Profile>> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT {PROFILE_COLUMNS} FROM profiles ORDER BY \
             CASE WHEN pinned_order IS NULL THEN 1 ELSE 0 END, pinned_order, \
             name COLLATE NOCASE"
        ))
        .map_err(sql("list the profiles"))?;
    statement
        .query_map([], profile_row)
        .and_then(Iterator::collect)
        .map_err(sql("list the profiles"))
}

/// Profile `id`, or `None` when it has been deleted.
pub fn read(conn: &Connection, id: u64) -> Result<Option<Profile>> {
    let Ok(id) = i64::try_from(id) else {
        return Ok(None);
    };
    conn.query_row(
        &format!("SELECT {PROFILE_COLUMNS} FROM profiles WHERE id = ?1"),
        [id],
        profile_row,
    )
    .optional()
    .map_err(sql("read a profile"))
}

/// The profile called `name`, compared without case the way a person types
/// it.
pub fn find_by_name(conn: &Connection, name: &str) -> Result<Option<Profile>> {
    conn.query_row(
        &format!("SELECT {PROFILE_COLUMNS} FROM profiles WHERE name = ?1 COLLATE NOCASE"),
        [name.trim()],
        profile_row,
    )
    .optional()
    .map_err(sql("find a profile by name"))
}

/// `base`, or the first of `base (2)`, `base (3)`, ... no profile has. The
/// suffix is parenthesised because these are read side by side in a list,
/// where `Acme (2)` reads as a copy and `Acme 2` as a second version.
pub fn unique_name(conn: &Connection, base: &str) -> Result<String> {
    let trimmed = base.trim();
    let root = if trimmed.is_empty() {
        "Profile"
    } else {
        trimmed
    };
    if find_by_name(conn, root)?.is_none() {
        return Ok(root.to_owned());
    }
    for n in 2u64.. {
        let candidate = format!("{root} ({n})");
        if find_by_name(conn, &candidate)?.is_none() {
            return Ok(candidate);
        }
    }
    unreachable!("an unbounded range always finds a free name")
}

/// The columns a draft fills, in the order of [`Values::params`].
const CHOICES: &str = "name, root, overlays, access, models, efforts, \
     permission_mode, agent, mcp, opening_prompt, pinned_order, session_agents, \
     remote_control, backend, pi";

/// Adds a profile. A name another profile has is refused by the table's
/// unique index. A draft that sends no choices by backend gives its own
/// backend's model and effort.
pub fn create(conn: &Connection, draft: &ProfileDraft) -> Result<Profile> {
    conn.query_row(
        &format!(
            "INSERT INTO profiles ({CHOICES}) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15) \
             RETURNING {PROFILE_COLUMNS}"
        ),
        &Values::of(draft).params(draft)[..],
        profile_row,
    )
    .map_err(sql("save a profile"))
}

/// Adds `profile`, which was deleted, under the id and with the times it had,
/// or `None` for an id no profile ever had.
pub fn put_back(conn: &Connection, profile: &Profile) -> Result<Option<Profile>> {
    let Ok(id) = i64::try_from(profile.id) else {
        return Ok(None);
    };
    let draft = profile_draft(profile);
    let values = Values::of(&draft);
    let mut params = values.params(&draft).to_vec();
    params.extend([&id as &dyn ToSql, &profile.created_at, &profile.updated_at]);
    conn.query_row(
        &format!(
            "INSERT INTO profiles ({CHOICES}, id, created_at, updated_at) \
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18 \
             WHERE EXISTS (SELECT 1 FROM sqlite_sequence WHERE name = 'profiles' AND seq >= ?16) \
             RETURNING {PROFILE_COLUMNS}"
        ),
        &params[..],
        profile_row,
    )
    .optional()
    .map_err(sql("put back a profile"))
}

/// Rewrites profile `id` from `draft` and stamps `updated_at`, or `None`
/// when it has been deleted in the meantime. The draft's choices by backend
/// are the whole set ([`super::save`] fills them from the stored profile for
/// a draft that sends none).
pub fn update(conn: &Connection, id: u64, draft: &ProfileDraft) -> Result<Option<Profile>> {
    let Ok(id) = i64::try_from(id) else {
        return Ok(None);
    };
    let values = Values::of(draft);
    let mut params = values.params(draft).to_vec();
    params.push(&id);
    conn.query_row(
        &format!(
            "UPDATE profiles SET ({CHOICES}) = \
             (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15), \
             updated_at = ({NOW}) \
             WHERE id = ?16 RETURNING {PROFILE_COLUMNS}"
        ),
        &params[..],
        profile_row,
    )
    .optional()
    .map_err(sql("save a profile"))
}

/// Removes profile `id`; whether there was one to remove.
pub fn delete(conn: &Connection, id: u64) -> Result<bool> {
    let Ok(id) = i64::try_from(id) else {
        return Ok(false);
    };
    conn.execute("DELETE FROM profiles WHERE id = ?1", [id])
        .map(|removed| removed > 0)
        .map_err(sql("delete a profile"))
}

/// Pins `ids` in that order and unpins every other profile, in one
/// transaction: a half-applied reorder is an order nobody asked for.
pub fn set_pinned(conn: &mut Connection, ids: &[u64]) -> Result<()> {
    let transaction = conn.transaction().map_err(sql("pin profiles"))?;
    transaction
        .execute("UPDATE profiles SET pinned_order = NULL", [])
        .map_err(sql("pin profiles"))?;
    for (order, id) in ids.iter().enumerate() {
        let Ok(id) = i64::try_from(*id) else {
            continue;
        };
        transaction
            .execute(
                "UPDATE profiles SET pinned_order = ?1 WHERE id = ?2",
                params![order as i64, id],
            )
            .map_err(sql("pin profiles"))?;
    }
    transaction.commit().map_err(sql("pin profiles"))
}

/// A draft's values as the columns hold them.
struct Values {
    name: String,
    overlays: String,
    access: String,
    mcp: String,
    /// Each backend's model, as a JSON object by backend id.
    models: String,
    /// Each backend's effort, as a JSON object by backend id.
    efforts: String,
    permission_mode: Option<String>,
    /// Null follows the host's setting; false turns the agents tools off.
    /// The one choice a profile makes is to turn them off, so a draft that
    /// says on is stored as following the setting.
    session_agents: Option<bool>,
    /// Null is off; true runs the profile's sessions with Remote Control. The
    /// one choice a profile makes is to turn it on, so a draft that says off
    /// is stored as off.
    remote_control: Option<bool>,
    /// Null runs on the launcher's default.
    backend: Option<String>,
    /// Pi's options as a JSON object, or null for none.
    pi: Option<String>,
}

impl Values {
    fn of(draft: &ProfileDraft) -> Self {
        let json = |list: &[String]| serde_json::to_string(list).unwrap_or_else(|_| "[]".into());
        let (models, efforts) = saved_choices(draft, None);
        Self {
            name: draft.name.trim().to_owned(),
            overlays: json(&draft.overlays),
            access: json(&draft.access),
            mcp: json(&draft.mcp),
            models: to_column(&models),
            efforts: to_column(&efforts),
            permission_mode: draft.permission_mode.map(protocol_name),
            session_agents: draft.session_agents.filter(|on| !on),
            remote_control: draft.remote_control.filter(|on| *on),
            backend: draft
                .backend
                .as_ref()
                .map(|id| id.as_str().trim().to_owned())
                .filter(|id| !id.is_empty()),
            pi: draft
                .pi
                .as_ref()
                .and_then(PiOptions::given)
                .and_then(|options| serde_json::to_string(&options).ok()),
        }
    }

    /// The values of `draft`, which these were read from, in the order of
    /// [`CHOICES`].
    fn params<'a>(&'a self, draft: &'a ProfileDraft) -> [&'a dyn ToSql; 15] {
        [
            &self.name,
            &draft.root,
            &self.overlays,
            &self.access,
            &self.models,
            &self.efforts,
            &self.permission_mode,
            &draft.agent,
            &self.mcp,
            &draft.opening_prompt,
            &draft.pinned_order,
            &self.session_agents,
            &self.remote_control,
            &self.backend,
            &self.pi,
        ]
    }
}

/// How an enum is stored: by its protocol name, such as `acceptEdits`.
fn protocol_name<T: Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn sql(action: &'static str) -> impl Fn(rusqlite::Error) -> Error {
    move |err| Error::io(action, io::Error::other(err))
}
