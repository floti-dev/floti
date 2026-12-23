//! `floti.db` in Floti's data folder, which only the host opens.
//!
//! It keeps today's schema: the migrations are embedded from
//! `packages/core/drizzle` and recorded in today's `__floti_migrations` table,
//! so a database today's app migrated opens with nothing applied again.
//! It opens with today's pragmas (`packages/core/src/store/db.ts`).
//!
//! `fixtures/migrated-by-today.db` is a database today's app made: core's own
//! `migrate()` run through better-sqlite3, then one settings row and one
//! session row added. The tests open copies of it and never the file itself.

pub mod migrations;
pub mod projects;

#[cfg(test)]
mod tests;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

pub use migrations::{MIGRATIONS, Migration, MigrationOutcome};

use crate::{Error, Result};

/// The database's file name in the data folder.
pub const DB_FILE: &str = "floti.db";

/// How long a statement waits for another connection's write lock.
const BUSY_TIMEOUT: Duration = Duration::from_millis(5000);

/// The open store.
#[derive(Debug)]
pub struct Store {
    conn: Connection,
    file: PathBuf,
    migrations: MigrationOutcome,
    prompts_taken: Arc<AtomicU64>,
}

impl Store {
    /// Opens `floti.db` in `data_dir`, creating the folder and the file when
    /// they are not there, and migrates it to today's schema.
    pub fn open(data_dir: &Path) -> Result<Self> {
        Self::open_with(data_dir, MIGRATIONS)
    }

    fn open_with(data_dir: &Path, set: &[Migration]) -> Result<Self> {
        std::fs::create_dir_all(data_dir)
            .map_err(|source| Error::path("create the data folder", data_dir, source))?;
        let file = data_dir.join(DB_FILE);
        let mut conn = Connection::open(&file)
            .map_err(|err| Error::path("open", &file, io::Error::other(err)))?;
        configure(&conn)?;
        let migrations = migrations::migrate(&mut conn, set)?;
        Ok(Self {
            conn,
            file,
            migrations,
            prompts_taken: Arc::default(),
        })
    }

    /// The database file.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// What opening it applied.
    pub fn migrations(&self) -> &MigrationOutcome {
        &self.migrations
    }

    /// How many times prompts were taken out of the history index since it
    /// opened: until this moves, the index has only gained rows.
    pub fn prompts_taken(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.prompts_taken)
    }

    /// Prompts were taken out of the history index.
    pub fn took_prompts(&self) {
        self.prompts_taken.fetch_add(1, Ordering::SeqCst);
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn connection_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Closes the database, reporting a failure to finish writing it.
    pub fn close(self) -> Result<()> {
        self.conn
            .close()
            .map_err(|(_, err)| sql_error("close the store")(err))
    }
}

/// How often [`close_when_released`] looks whether the store's other holders
/// have let go of it.
const RELEASE_LOOK: Duration = Duration::from_millis(10);

/// What became of a store shared between threads once it was to be closed.
#[derive(Debug)]
pub enum Released {
    /// Every other holder let go, and it was closed here, with what closing
    /// it said.
    Closed(Result<()>),
    /// Something still held it when the wait ran out. It closes when that
    /// lets go of it.
    StillHeld,
}

/// Closes `store` once every other holder has let go of it, waiting up to
/// `within`.
///
/// It closes the database itself rather than leaving that to whichever
/// holder lets go last: an `Arc`'s count reaches zero before its value is
/// dropped, so a wait on the count alone returns while that holder is still
/// closing, checkpointing under an exclusive lock. Whoever opens the database
/// next meets "database is locked", and a process that exits partway through
/// leaves the lock for the OS to release in its own time.
pub async fn close_when_released(mut store: Arc<Mutex<Store>>, within: Duration) -> Released {
    let deadline = tokio::time::Instant::now() + within;
    let store = loop {
        match Arc::try_unwrap(store) {
            Ok(store) => break store.into_inner().unwrap_or_else(PoisonError::into_inner),
            Err(held) => store = held,
        }
        if tokio::time::Instant::now() >= deadline {
            return Released::StillHeld;
        }
        tokio::time::sleep(RELEASE_LOOK).await;
    };
    Released::Closed(
        tokio::task::spawn_blocking(move || store.close())
            .await
            .unwrap_or_else(|err| Err(Error::io("close the store", io::Error::other(err)))),
    )
}

/// Today's pragmas. WAL lets a read go ahead while a write is in flight;
/// NORMAL syncs at checkpoints, where losing the last transaction to a power
/// cut costs one rescan.
/// A connection of its own to the open store's `file`, to read what may take
/// long without holding the store.
pub fn reader(file: &Path) -> Result<Connection> {
    Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .and_then(|conn| conn.busy_timeout(BUSY_TIMEOUT).map(|()| conn))
    .map_err(|err| Error::path("read", file, io::Error::other(err)))
}

fn configure(conn: &Connection) -> Result<()> {
    let mode: String = conn
        .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))
        .map_err(sql_error("set the store's journal mode"))?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(Error::io(
            "set the store's journal mode",
            io::Error::other(format!("SQLite kept journal mode {mode}")),
        ));
    }
    conn.pragma_update(None, "synchronous", "NORMAL")
        .and_then(|()| conn.pragma_update(None, "foreign_keys", "ON"))
        .and_then(|()| conn.busy_timeout(BUSY_TIMEOUT))
        .map_err(sql_error("set the store's pragmas"))
}

/// Turns a SQLite error into the host's error while doing `action`.
fn sql_error(action: impl Into<String>) -> impl FnOnce(rusqlite::Error) -> Error {
    let action = action.into();
    move |err| Error::io(action, io::Error::other(err))
}
