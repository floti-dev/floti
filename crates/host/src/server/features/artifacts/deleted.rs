//! Artifacts an agent deleted, held for its user's Undo.
//!
//! The user's own Delete is asked about first and removes everything at once.
//! An agent's is not, so what it deleted is held until the host stops, the
//! last [`HELD_MAX`]: its rows here, and its files in a folder beside the
//! others that no row names, which the next start removes.

use std::path::PathBuf;

use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use super::book::{ArtifactBook, lock, no_artifact, said};
use crate::platform::links::{Native, remove_tree};

/// How many deleted artifacts are held.
const HELD_MAX: usize = 10;

/// What a held artifact's folder starts with: no artifact's id does.
const HELD: &str = ".deleted-";

/// The tables an artifact has rows in and the column naming it, its own first:
/// the others refer to it.
const TABLES: [(&str, &str); 3] = [
    ("artifacts", "id"),
    ("artifact_versions", "artifact"),
    ("artifact_links", "artifact"),
];

/// One table's rows, by its columns' names.
struct Rows {
    table: &'static str,
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

/// An artifact that was deleted, whole.
pub(super) struct Held {
    id: String,
    tables: Vec<Rows>,
}

fn rows_of(
    conn: &Connection,
    table: &'static str,
    column: &str,
    id: &str,
) -> rusqlite::Result<Rows> {
    let mut select = conn.prepare(&format!("SELECT * FROM {table} WHERE {column} = ?1"))?;
    let columns: Vec<String> = select.column_names().map(str::to_owned).collect();
    let rows = select
        .query_map([id], |row| {
            (0..columns.len()).map(|at| row.get(at)).collect()
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Rows {
        table,
        columns,
        rows,
    })
}

impl ArtifactBook {
    fn held_folder(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{HELD}{id}"))
    }

    /// Deletes an artifact with every version as [`Self::delete`] does, and
    /// holds it for [`Self::restore`]. Answers its title.
    pub fn delete_held(&self, id: &str) -> Result<String, String> {
        let _turn = lock(&self.changes);
        let (title, tables) = {
            let store = lock(&self.store);
            let conn = store.connection();
            let title = conn
                .query_row("SELECT title FROM artifacts WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .map_err(|err| match err {
                    rusqlite::Error::QueryReturnedNoRows => no_artifact(id),
                    err => said(err),
                })?;
            let tables = TABLES
                .iter()
                .map(|(table, column)| rows_of(conn, table, column, id))
                .collect::<rusqlite::Result<_>>()
                .map_err(said)?;
            (title, tables)
        };
        // Its files first: with its rows gone and its files not held, there
        // would be nothing to bring back.
        let (at, held) = (self.folder.join(id), self.held_folder(id));
        std::fs::rename(&at, &held).map_err(said)?;
        if let Err(why) = self.remove_rows(id) {
            let _ = std::fs::rename(&held, &at);
            return Err(why);
        }
        let dropped = {
            let mut deleted = lock(&self.deleted);
            deleted.push(Held {
                id: id.to_owned(),
                tables,
            });
            (deleted.len() > HELD_MAX).then(|| deleted.remove(0))
        };
        if let Some(dropped) = dropped
            && let Err(err) = remove_tree(&Native, &self.held_folder(&dropped.id))
        {
            log_line!("floti host: a deleted artifact's files stay until the next start: {err}");
        }
        self.links_moved.send_replace(());
        self.tell();
        Ok(title)
    }

    /// Brings back an artifact [`Self::delete_held`] deleted, with its
    /// versions and its links.
    pub fn restore(&self, id: &str) -> Result<(), String> {
        let _turn = lock(&self.changes);
        let mut deleted = lock(&self.deleted);
        let at = deleted
            .iter()
            .position(|held| held.id == id)
            .ok_or("That artifact is no longer held, so it cannot be brought back.")?;
        let (held, folder) = (self.held_folder(id), self.folder.join(id));
        std::fs::rename(&held, &folder).map_err(said)?;
        if let Err(err) = self.put_back(&deleted[at]) {
            let _ = std::fs::rename(&folder, &held);
            return Err(said(err));
        }
        deleted.remove(at);
        drop(deleted);
        self.links_moved.send_replace(());
        self.tell();
        Ok(())
    }

    fn put_back(&self, held: &Held) -> rusqlite::Result<()> {
        let mut store = lock(&self.store);
        let tx = store.connection_mut().transaction()?;
        for Rows {
            table,
            columns,
            rows,
        } in &held.tables
        {
            let places = vec!["?"; columns.len()].join(", ");
            let insert = format!(
                "INSERT INTO {table} ({}) VALUES ({places})",
                columns.join(", ")
            );
            for row in rows {
                tx.execute(&insert, params_from_iter(row))?;
            }
        }
        tx.commit()
    }
}
