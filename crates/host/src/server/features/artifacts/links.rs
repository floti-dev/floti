//! The links artifacts are shared by (`artifact_links`): at most one on the
//! tailnet and one for anybody, each from when it is asked for until it is
//! stopped or the artifact is deleted, through any restart of the host.
//!
//! A link is named by an id nobody can guess, and one that was stopped is
//! gone: shared again, the artifact gets another, so an old address never
//! opens again.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use floti_protocol::channels::artifacts::ArtifactFileEntry;
use floti_protocol::channels::shares::ShareAsker;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{OptionalExtension as _, params};
use tokio::sync::watch;

use super::book::{ArtifactBook, lock, said};
use crate::agent_config::time::now_iso;
use crate::server::features::shares::Reach;

/// How many random bytes a link's id has.
const ID_BYTES: usize = 16;

/// One link of one artifact.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ArtifactLink {
    pub artifact: String,
    pub reach: Reach,
    /// What its address names it by. A secret from everybody it was not given
    /// to, so it is never logged.
    pub id: String,
    /// The port of its address.
    pub port: u16,
    pub by: ShareAsker,
}

impl fmt::Debug for ArtifactLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArtifactLink")
            .field("artifact", &self.artifact)
            .field("reach", &self.reach)
            .finish_non_exhaustive()
    }
}

/// One file a link leads to, in its artifact's newest version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Linked {
    pub artifact: String,
    pub version: u32,
    pub file: ArtifactFileEntry,
}

impl ToSql for Reach {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match self {
            Self::Tailnet => "tailnet",
            Self::Public => "public",
        }
        .into())
    }
}

impl FromSql for Reach {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "tailnet" => Ok(Self::Tailnet),
            "public" => Ok(Self::Public),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

impl ArtifactBook {
    /// Heard whenever the links may be others than before.
    pub(crate) fn links_moved(&self) -> watch::Receiver<()> {
        self.links_moved.subscribe()
    }

    /// Whether there is an artifact `id`, or the sentence saying there is not.
    pub(crate) fn has(&self, id: &str) -> Result<(), String> {
        self.newest(id).map(|_| ())
    }

    /// Whether anybody who has its link can open the artifact `id`.
    pub(crate) fn is_public(&self, id: &str) -> bool {
        self.links().is_ok_and(|links| {
            links
                .iter()
                .any(|link| link.artifact == id && link.reach == Reach::Public)
        })
    }

    /// Every link there is, the oldest first.
    pub(crate) fn links(&self) -> Result<Vec<ArtifactLink>, String> {
        let store = lock(&self.store);
        let mut select = store
            .connection()
            .prepare(
                "SELECT artifact, reach, id, port, asked_by FROM artifact_links ORDER BY rowid",
            )
            .map_err(said)?;
        select
            .query_map([], |row| {
                Ok(ArtifactLink {
                    artifact: row.get(0)?,
                    reach: row.get(1)?,
                    id: row.get(2)?,
                    port: row.get(3)?,
                    by: if row.get::<_, String>(4)? == "agent" {
                        ShareAsker::Agent
                    } else {
                        ShareAsker::User
                    },
                })
            })
            .and_then(Iterator::collect)
            .map_err(said)
    }

    /// Gives `artifact` a link for `reach` at `port`, unless it has one, which
    /// stays as it is.
    pub(crate) fn link(
        &self,
        artifact: &str,
        reach: Reach,
        port: u16,
        by: ShareAsker,
    ) -> Result<(), String> {
        self.has(artifact)?;
        let mut id = [0u8; ID_BYTES];
        crate::agent::fill_random(&mut id);
        let by = match by {
            ShareAsker::User => "user",
            ShareAsker::Agent => "agent",
        };
        lock(&self.store)
            .connection()
            .execute(
                "INSERT INTO artifact_links (artifact, reach, id, port, asked_by, made_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (artifact, reach) DO NOTHING",
                params![
                    artifact,
                    reach,
                    URL_SAFE_NO_PAD.encode(id),
                    port,
                    by,
                    now_iso()
                ],
            )
            .map_err(said)?;
        self.links_moved.send_replace(());
        Ok(())
    }

    /// Ends the link of `artifact` for `reach`, or both, for good, and says
    /// whether there was one.
    ///
    /// # Errors
    ///
    /// There is no such artifact, or the link could not be ended and still
    /// opens, as one sentence.
    pub(crate) fn unlink(&self, artifact: &str, reach: Option<Reach>) -> Result<bool, String> {
        let ended = lock(&self.store)
            .connection()
            .execute(
                "DELETE FROM artifact_links WHERE artifact = ?1 AND reach = coalesce(?2, reach)",
                params![artifact, reach],
            )
            .map_err(|err| {
                format!(
                    "The link could not be stopped, and still opens. {}",
                    said(err)
                )
            })?;
        if ended == 0 {
            self.has(artifact)?;
            return Ok(false);
        }
        self.links_moved.send_replace(());
        Ok(true)
    }

    /// The file at `path` behind the link `id` for `reach`, in the artifact's
    /// newest version: its page where `path` is empty. The Markdown a page was
    /// made from is not one of them.
    pub(super) fn linked(
        &self,
        reach: Reach,
        id: &str,
        path: &str,
    ) -> Result<Option<Linked>, String> {
        let found = lock(&self.store)
            .connection()
            .query_row(
                "SELECT v.artifact, v.number, v.entry, v.source, v.files
                 FROM artifact_links l
                 JOIN artifacts a ON a.id = l.artifact
                 JOIN artifact_versions v ON v.artifact = a.id AND v.number = a.version
                 WHERE l.id = ?1 AND l.reach = ?2",
                params![id, reach],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, u32>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(said)?;
        let Some((artifact, version, entry, source, files)) = found else {
            return Ok(None);
        };
        let path = if path.is_empty() { &entry } else { path };
        if path == source && source != entry {
            return Ok(None);
        }
        let files: Vec<ArtifactFileEntry> = serde_json::from_str(&files).map_err(said)?;
        Ok(files
            .into_iter()
            .find(|file| file.path == path)
            .map(|file| Linked {
                artifact,
                version,
                file,
            }))
    }
}
