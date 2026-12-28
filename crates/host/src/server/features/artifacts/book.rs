//! The artifacts the host keeps, and their versions.
//!
//! What is said of them is in the store (`artifacts`, `artifact_versions`)
//! and their files are in `artifacts/<id>/<number>/` under the data folder. A
//! publish copies its files into a folder of its own first, moves that folder
//! to its number and only then writes the version's row. So a version there
//! is a row for has every file, and a publish cut short leaves a folder with
//! no row, which the next start removes.

use std::collections::{BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use floti_protocol::channels::artifacts::{
    ARTIFACT_PICTURE_MAX, ArtifactFile, ArtifactFileEntry, ArtifactFiles, ArtifactPicture,
    ArtifactVersion, KeptArtifact, KeptArtifactKind, KeptArtifacts,
};
use floti_protocol::{BackendId, Bytes};
use rusqlite::{Connection, OptionalExtension as _, Row, params};
use tokio::sync::watch;

use super::deleted::Held;
use super::page::{READ_MAX, Section, cut, line};
use super::source::{self, Problems, Reach, Refuses, Taken, under};
use super::{HEADERS, shipped};
use crate::agent::pictures::Format;
use crate::agent_config::time::now_iso;
use crate::platform::links::{Native, is_link, remove_tree};
use crate::plugins::pages::{PLAIN, piece};
use crate::sha256::hex_digest;
use crate::store::Store;
use crate::workspace::content::artifact::content_type_of;
use crate::workspace::files::paths::resolves_inside;
use crate::{Error, Result as HostResult};

/// The folder of the data folder they are kept in.
const FOLDER: &str = "artifacts";

/// What a folder a publish copies into is called until it is a version's.
const INCOMING: &str = ".incoming-";

/// The most characters a title and a summary have.
const TITLE_MAX: usize = 120;
const SUMMARY_MAX: usize = 300;

/// How many artifacts one search answers.
pub const FOUND_MAX: usize = 20;

/// The most bytes of source one answer to an agent holds.
const SOURCE_MAX: usize = 2 * READ_MAX;

/// Who makes a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maker {
    /// The session's row id.
    pub session: Option<u64>,
    /// What it is called.
    pub title: Option<String>,
    pub backend: BackendId,
}

/// A page to keep.
#[derive(Debug, Clone)]
pub struct Publish<'a> {
    /// The whole path of the page's file or folder.
    pub path: &'a Path,
    /// What it is called. Absent, a new artifact is called what its page is,
    /// and one that is there keeps its title. The summary likewise.
    pub title: Option<&'a str>,
    pub summary: Option<&'a str>,
    /// The artifact this is a new version of. Absent, it is a new one.
    pub id: Option<&'a str>,
    /// The version it was made from, which must still be the newest.
    pub from: Option<u32>,
    pub by: Maker,
}

/// A version just made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub id: String,
    pub version: u32,
    pub title: String,
    pub problems: Problems,
}

/// One artifact a search found.
pub type Found = KeptArtifact;

/// What an agent asks to read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadAsk<'a> {
    pub id: &'a str,
    /// Absent, the newest.
    pub version: Option<u32>,
    /// A section, by its title or its number in the outline.
    pub section: Option<&'a str>,
    /// Its source instead of its text, from this byte on.
    pub source: Option<usize>,
}

/// One section in an outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionLine {
    /// Its number, from 1, which [`ReadAsk::section`] takes.
    pub number: usize,
    pub depth: u8,
    pub title: String,
    /// The bytes of text in it and under it.
    pub bytes: usize,
}

/// What was read, never longer than an agent can take at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// All the page says.
    Whole(String),
    /// The page is long: its sections.
    Outline(Vec<SectionLine>),
    /// One section, and the ones under it that did not fit with it.
    Section {
        text: String,
        under: Vec<SectionLine>,
    },
    /// Part of the file it was written as, and where the next part starts.
    Source {
        path: String,
        text: String,
        next: Option<usize>,
    },
}

/// A version as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub title: String,
    pub summary: String,
    pub version: u32,
    pub newest: u32,
    pub read: Read,
}

/// A copy of an artifact's newest version, to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditCopy {
    /// What to change and to publish again: the page's file, or its folder.
    pub path: PathBuf,
    pub version: u32,
}

type Told = Box<dyn Fn(&KeptArtifacts) + Send + Sync>;

/// The artifacts kept in one data folder.
pub struct ArtifactBook {
    pub(super) folder: PathBuf,
    pub(super) store: Arc<Mutex<Store>>,
    reach: Reach,
    /// Held over each change and telling it, so changes are told in order.
    pub(super) changes: Mutex<()>,
    told: Mutex<Option<Told>>,
    /// What agents deleted, the oldest first.
    pub(super) deleted: Mutex<Vec<Held>>,
    /// Told whenever the links of the artifacts may have changed.
    pub(super) links_moved: watch::Sender<()>,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(err: rusqlite::Error) -> Error {
    Error::io("read the artifacts", io::Error::other(err))
}

pub(super) fn said(err: impl std::fmt::Display) -> String {
    format!("Floti could not reach its artifacts: {err}")
}

pub(super) fn no_artifact(id: &str) -> String {
    format!("There is no artifact {id}.")
}

fn no_version(id: &str, version: u32) -> String {
    format!("There is no version {version} of the artifact {id}.")
}

/// One file of a version, on the disk.
pub(super) struct Standing {
    pub at: PathBuf,
    pub len: u64,
    pub content_type: &'static str,
}

/// One version's row, without its text and picture.
struct Kept {
    entry: String,
    source: String,
    files: Vec<ArtifactFileEntry>,
}

impl ArtifactBook {
    /// The artifacts kept in `data` and `store`, with what a publish cut
    /// short left there removed.
    pub fn open(data: &Path, store: Arc<Mutex<Store>>, reach: Reach) -> HostResult<Self> {
        let book = Self {
            folder: data.join(FOLDER),
            store,
            reach,
            changes: Mutex::new(()),
            told: Mutex::new(None),
            deleted: Mutex::new(Vec::new()),
            links_moved: watch::Sender::new(()),
        };
        let kept = book.numbers()?;
        if let Err(err) = book.sweep(&kept) {
            log_line!("floti host: what a cut publish left stays: {err}");
        }
        Ok(book)
    }

    /// Tells `told` the whole list after every change.
    pub fn on_change(&self, told: impl Fn(&KeptArtifacts) + Send + Sync + 'static) {
        *lock(&self.told) = Some(Box::new(told));
    }

    /// Every version there is a row for.
    fn numbers(&self) -> HostResult<HashSet<(String, String)>> {
        let store = lock(&self.store);
        let mut select = store
            .connection()
            .prepare("SELECT artifact, number FROM artifact_versions")
            .map_err(failed)?;
        select
            .query_map([], |row| {
                Ok((row.get(0)?, row.get::<_, u32>(1)?.to_string()))
            })
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    /// Removes every folder that is no version's. What a link leads to is
    /// somebody's own, so nothing is removed through one.
    fn sweep(&self, kept: &HashSet<(String, String)>) -> HostResult<()> {
        let artifacts: BTreeSet<&str> = kept.iter().map(|(id, _)| id.as_str()).collect();
        for (name, path) in entries(&self.folder)? {
            if !artifacts.contains(name.as_str()) {
                remove_tree(&Native, &path)?;
                continue;
            }
            for (number, path) in entries(&path)? {
                if !kept.contains(&(name.clone(), number)) {
                    remove_tree(&Native, &path)?;
                }
            }
        }
        Ok(())
    }

    fn version_folder(&self, id: &str, version: u32) -> PathBuf {
        self.folder.join(id).join(version.to_string())
    }

    /// The newest version of `id`.
    pub(super) fn newest(&self, id: &str) -> Result<u32, String> {
        lock(&self.store)
            .connection()
            .query_row("SELECT version FROM artifacts WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(said)?
            .ok_or_else(|| no_artifact(id))
    }

    /// Keeps a page as a new artifact, or as the next version of one, unless
    /// `refuses` names a file of it the session may not read.
    ///
    /// # Errors
    ///
    /// Why it was not kept, as one sentence. Nothing is left of it.
    pub fn publish(
        &self,
        publish: &Publish<'_>,
        refuses: &Refuses<'_>,
    ) -> Result<Published, String> {
        if let Some(id) = publish.id {
            still_newest(publish.from, self.newest(id)?)?;
        }
        let incoming = Incoming::new(&self.folder)?;
        let taken = source::take(&self.reach, publish.path, refuses, &incoming.0)?;
        self.keep(publish, taken, &incoming)
    }

    /// Makes what `incoming` holds the next version.
    fn keep(
        &self,
        publish: &Publish<'_>,
        taken: Taken,
        incoming: &Incoming,
    ) -> Result<Published, String> {
        let _turn = lock(&self.changes);
        let (id, version) = match publish.id {
            Some(id) => {
                let newest = self.newest(id)?;
                still_newest(publish.from, newest)?;
                (id.to_owned(), newest + 1)
            }
            None => (self.new_id()?, 1),
        };
        let folder = self.version_folder(&id, version);
        // A version that could not be written and whose folder could not be
        // removed after.
        remove_tree(&Native, &folder).map_err(said)?;
        std::fs::create_dir_all(self.folder.join(&id))
            .and_then(|()| move_folder(&incoming.0, &folder))
            .map_err(said)?;
        match self.write(publish, &taken, &id, version) {
            Ok(title) => {
                self.tell();
                Ok(Published {
                    id,
                    version,
                    title,
                    problems: taken.problems,
                })
            }
            Err(err) => {
                let left = if version == 1 {
                    self.folder.join(&id)
                } else {
                    folder
                };
                // The next start removes what stays.
                let _ = remove_tree(&Native, &left);
                Err(said(err))
            }
        }
    }

    /// Writes the version's rows and answers the artifact's title.
    fn write(
        &self,
        publish: &Publish<'_>,
        taken: &Taken,
        id: &str,
        version: u32,
    ) -> rusqlite::Result<String> {
        let json = |value: serde_json::Result<String>| {
            value.map_err(|err| rusqlite::Error::ToSqlConversionFailure(Box::new(err)))
        };
        let title = publish.title.and_then(line);
        let summary = publish.summary.and_then(line);
        let now = now_iso();
        let mut store = lock(&self.store);
        let tx = store.connection_mut().transaction()?;
        if version == 1 {
            let title = title
                .or_else(|| taken.page.title.clone())
                .or_else(|| {
                    let page = &taken.page.text;
                    let first = page.sections.iter().find(|section| {
                        section.depth == 1 && page.text[section.start..].starts_with('#')
                    });
                    first.map(|section| section.title.clone())
                })
                .unwrap_or_else(|| named(publish.path));
            let summary = summary
                .or_else(|| taken.page.description.clone())
                .unwrap_or_default();
            tx.execute(
                "INSERT INTO artifacts (id, title, summary, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 1, ?4, ?4)",
                params![
                    id,
                    short(&title, TITLE_MAX),
                    short(&summary, SUMMARY_MAX),
                    now
                ],
            )?;
        } else {
            tx.execute(
                "UPDATE artifacts SET version = ?2, updated_at = ?3,
                    title = coalesce(?4, title), summary = coalesce(?5, summary)
                 WHERE id = ?1",
                params![
                    id,
                    version,
                    now,
                    title.map(|title| short(&title, TITLE_MAX)),
                    summary.map(|summary| short(&summary, SUMMARY_MAX)),
                ],
            )?;
        }
        tx.execute(
            "INSERT INTO artifact_versions
                (artifact, number, kind, entry, source, files, outline, session_id,
                 session_title, backend, made_at, text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                version,
                if taken.markdown { "markdown" } else { "html" },
                taken.entry,
                taken.source,
                json(serde_json::to_string(&taken.files))?,
                json(serde_json::to_string(&taken.page.text.sections))?,
                publish.by.session.and_then(|id| i64::try_from(id).ok()),
                publish.by.title,
                publish.by.backend.as_str(),
                now,
                taken.page.text.text,
            ],
        )?;
        let title = tx.query_row("SELECT title FROM artifacts WHERE id = ?1", [id], |row| {
            row.get(0)
        })?;
        tx.commit()?;
        Ok(title)
    }

    /// An id no artifact has: short, since agents write it.
    fn new_id(&self) -> Result<String, String> {
        loop {
            let mut bytes = [0u8; 5];
            crate::agent::fill_random(&mut bytes);
            let id = crate::agent::hex(&bytes);
            if self.newest(&id) == Err(no_artifact(&id)) {
                return Ok(id);
            }
            // A store that cannot be read says so.
            self.list().map_err(said)?;
        }
    }

    pub(super) fn tell(&self) {
        match self.list() {
            Ok(list) => {
                if let Some(told) = &*lock(&self.told) {
                    told(&list);
                }
            }
            Err(err) => log_line!("floti host: its artifacts could not be read: {err}"),
        }
    }

    /// Every artifact, the one changed last first.
    pub fn list(&self) -> HostResult<KeptArtifacts> {
        let store = lock(&self.store);
        rows(store.connection())
            .map(|artifacts| KeptArtifacts { artifacts })
            .map_err(failed)
    }

    /// The artifacts whose title, summary or text has every word of `text`,
    /// at most [`FOUND_MAX`]: the ones whose title or summary has them first,
    /// then the ones changed last. With no text, the ones changed last.
    pub fn find(&self, text: Option<&str>) -> Result<Vec<Found>, String> {
        let words: Vec<String> = text
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let named = |found: &Found| {
            let told = format!("{} {}", found.title, found.summary).to_lowercase();
            words.iter().all(|word| told.contains(word))
        };
        let (mut found, rest): (Vec<Found>, Vec<Found>) = self
            .list()
            .map_err(said)?
            .artifacts
            .into_iter()
            .partition(named);
        found.truncate(FOUND_MAX);
        let store = lock(&self.store);
        let mut select = store
            .connection()
            .prepare("SELECT text FROM artifact_versions WHERE artifact = ?1 AND number = ?2")
            .map_err(said)?;
        for artifact in rest {
            if found.len() == FOUND_MAX {
                break;
            }
            let text: String = select
                .query_row(params![artifact.id, artifact.version], |row| row.get(0))
                .map_err(said)?;
            let all = format!("{} {} {text}", artifact.title, artifact.summary).to_lowercase();
            if words.iter().all(|word| all.contains(word)) {
                found.push(artifact);
            }
        }
        Ok(found)
    }

    /// Reads a version as text: a short page whole, a long one by its
    /// outline and then by section. Or its source, in parts.
    pub fn read(&self, ask: &ReadAsk<'_>) -> Result<Reading, String> {
        let newest = self.newest(ask.id)?;
        let version = ask.version.unwrap_or(newest);
        let (title, summary, text, outline) = lock(&self.store)
            .connection()
            .query_row(
                "SELECT a.title, a.summary, v.text, v.outline
                 FROM artifacts a JOIN artifact_versions v ON v.artifact = a.id
                 WHERE a.id = ?1 AND v.number = ?2",
                params![ask.id, version],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(said)?
            .ok_or_else(|| no_version(ask.id, version))?;
        let read = if let Some(from) = ask.source {
            self.read_source(ask.id, version, from)?
        } else {
            let sections: Vec<Section> = serde_json::from_str(&outline).map_err(said)?;
            match ask.section {
                Some(wanted) => read_section(&text, &sections, wanted)?,
                None if text.len() <= READ_MAX => Read::Whole(text),
                None => Read::Outline(lines(&sections, 0..sections.len())),
            }
        };
        Ok(Reading {
            title,
            summary,
            version,
            newest,
            read,
        })
    }

    fn read_source(&self, id: &str, version: u32, from: usize) -> Result<Read, String> {
        let kept = self.kept(id, version)?;
        let content =
            std::fs::read(under(&self.version_folder(id, version), &kept.source)).map_err(said)?;
        let source = String::from_utf8_lossy(&content);
        let boundary = |mut at: usize| {
            at = at.min(source.len());
            while !source.is_char_boundary(at) {
                at -= 1;
            }
            at
        };
        let from = boundary(from);
        let to = boundary(from + SOURCE_MAX);
        Ok(Read::Source {
            path: kept.source,
            text: source[from..to].to_owned(),
            next: (to < source.len()).then_some(to),
        })
    }

    fn kept(&self, id: &str, version: u32) -> Result<Kept, String> {
        let (entry, source, files) = lock(&self.store)
            .connection()
            .query_row(
                "SELECT entry, source, files FROM artifact_versions
                 WHERE artifact = ?1 AND number = ?2",
                params![id, version],
                |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, String>(2)?)),
            )
            .optional()
            .map_err(said)?
            .ok_or_else(|| no_version(id, version))?;
        Ok(Kept {
            entry,
            source,
            files: serde_json::from_str(&files).map_err(said)?,
        })
    }

    /// Puts a copy of the newest version, as it was written, in
    /// `.floti/artifacts/<id>/` of `folder`, for an agent to change and
    /// publish again. The host's own files are left out: a publish puts them
    /// back.
    ///
    /// # Errors
    ///
    /// Why there is none: a copy already there was changed and never
    /// published, or the folder leads elsewhere.
    pub fn edit_copy(&self, id: &str, folder: &Path) -> Result<EditCopy, String> {
        let version = self.newest(id)?;
        let kept = self.kept(id, version)?;
        let copies = folder.join(".floti").join(FOLDER);
        let to = copies.join(id);
        if !resolves_inside(folder, &to) {
            return Err(format!(
                "{} leads out of the session's folder.",
                to.display()
            ));
        }
        let mut known = BTreeSet::new();
        for number in 1..=version {
            known.extend(
                self.kept(id, number)?
                    .files
                    .into_iter()
                    .map(|file| file.sha256),
            );
        }
        if let Some(changed) = unpublished(&to, &known).map_err(said)? {
            return Err(format!(
                "{} was changed and never published. Publish it, or remove the folder, to get a new copy.",
                changed.display()
            ));
        }
        remove_tree(&Native, &to).map_err(said)?;
        let from = self.version_folder(id, version);
        for file in &kept.files {
            let made = file.path == kept.entry && kept.entry != kept.source;
            if made || shipped(&file.path).is_some() {
                continue;
            }
            let to = under(&to, &file.path);
            to.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::copy(under(&from, &file.path), &to))
                .map_err(said)?;
        }
        // No repository shows the copies as its own files.
        let ignore = copies.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n").map_err(said)?;
        }
        let whole = kept.source == "index.html";
        Ok(EditCopy {
            path: if whole { to } else { to.join(&kept.source) },
            version,
        })
    }

    /// Deletes an artifact with every version.
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let _turn = lock(&self.changes);
        self.remove_rows(id)?;
        self.links_moved.send_replace(());
        self.tell();
        if let Err(err) = remove_tree(&Native, &self.folder.join(id)) {
            log_line!("floti host: a deleted artifact's files stay until the next start: {err}");
        }
        Ok(())
    }

    /// Removes the rows of `id`, its versions' and links' with them.
    pub(super) fn remove_rows(&self, id: &str) -> Result<(), String> {
        let deleted = lock(&self.store)
            .connection()
            .execute("DELETE FROM artifacts WHERE id = ?1", [id])
            .map_err(said)?;
        if deleted == 0 {
            return Err(no_artifact(id));
        }
        Ok(())
    }

    /// The versions of `id`, the newest first. A session resumed goes on
    /// under a row of its own, so each names the newest one with the
    /// conversation of the one that made it: whom to ask for changes.
    pub fn versions(&self, id: &str) -> Result<Vec<ArtifactVersion>, String> {
        self.newest(id)?;
        let store = lock(&self.store);
        let mut select = store
            .connection()
            .prepare(
                "SELECT number, kind,
                    coalesce((
                        SELECT max(n.id) FROM sessions m JOIN sessions n
                            ON n.backend = m.backend
                            AND lower(coalesce(n.last_claude_session_id, n.claude_session_id))
                                = lower(coalesce(m.last_claude_session_id, m.claude_session_id))
                        WHERE m.id = v.session_id
                    ), session_id),
                    session_title, v.backend, made_at, picture_type IS NOT NULL
                 FROM artifact_versions v WHERE artifact = ?1 ORDER BY number DESC",
            )
            .map_err(said)?;
        select
            .query_map([id], |row| {
                Ok(ArtifactVersion {
                    number: row.get(0)?,
                    kind: kind(&row.get::<_, String>(1)?),
                    session: session(row, 2)?,
                    session_title: row.get(3)?,
                    backend: BackendId::new(row.get::<_, String>(4)?),
                    made_at: row.get(5)?,
                    picture: row.get(6)?,
                })
            })
            .and_then(Iterator::collect)
            .map_err(said)
    }

    /// What a version is made of, and how it is shown.
    pub fn files(&self, id: &str, version: u32) -> Result<ArtifactFiles, String> {
        let kept = self.kept(id, version)?;
        Ok(ArtifactFiles {
            entry: kept.entry,
            headers: HEADERS
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            files: kept.files,
        })
    }

    /// One of a version's files from `offset` on, or the refusal. Only a path
    /// the version lists is read, so none leads out of it.
    pub fn file(&self, id: &str, version: u32, path: &str, offset: u64) -> ArtifactFile {
        let read = || {
            let kept = self.kept(id, version).ok()?;
            kept.files.iter().find(|file| file.path == path)?;
            let target = under(&self.version_folder(id, version), path);
            let (body, total_bytes) = piece(&target, offset).ok()?;
            Some(ArtifactFile {
                status: 200,
                content_type: content_type_of(&target).to_owned(),
                total_bytes,
                body: Bytes(body),
            })
        };
        read().unwrap_or_else(|| {
            let text = b"Not found";
            ArtifactFile {
                status: 404,
                content_type: PLAIN.to_owned(),
                total_bytes: text.len() as u64,
                body: Bytes(text.to_vec()),
            }
        })
    }

    /// Where a file a version lists is, how long, and what it is served as.
    pub(super) fn stands(&self, id: &str, version: u32, path: &str) -> io::Result<Standing> {
        let at = under(&self.version_folder(id, version), path);
        Ok(Standing {
            len: std::fs::metadata(&at)?.len(),
            content_type: content_type_of(&at),
            at,
        })
    }

    /// The picture a client drew of a version.
    pub fn picture(&self, id: &str, version: u32) -> Result<Option<ArtifactPicture>, String> {
        lock(&self.store)
            .connection()
            .query_row(
                "SELECT picture_type, picture FROM artifact_versions
                 WHERE artifact = ?1 AND number = ?2",
                params![id, version],
                |row| {
                    let content_type: Option<String> = row.get(0)?;
                    let body: Option<Vec<u8>> = row.get(1)?;
                    Ok(content_type
                        .zip(body)
                        .map(|(content_type, body)| ArtifactPicture {
                            content_type,
                            body: Bytes(body),
                        }))
                },
            )
            .optional()
            .map_err(said)?
            .ok_or_else(|| no_version(id, version))
    }

    /// Keeps `picture` as a version's, unless it has one.
    pub fn draw(&self, id: &str, version: u32, picture: &[u8]) -> Result<(), String> {
        if picture.len() > ARTIFACT_PICTURE_MAX {
            return Err("The picture is over 2 MB.".to_owned());
        }
        let media_type = Format::of(picture)
            .filter(|format| *format != Format::Gif)
            .ok_or("The picture is not a PNG, JPEG or WebP.")?
            .media_type();
        let _turn = lock(&self.changes);
        self.kept(id, version)?;
        let drawn = lock(&self.store)
            .connection()
            .execute(
                "UPDATE artifact_versions SET picture_type = ?3, picture = ?4
                 WHERE artifact = ?1 AND number = ?2 AND picture_type IS NULL",
                params![id, version, media_type, picture],
            )
            .map_err(said)?;
        if drawn > 0 {
            self.tell();
        }
        Ok(())
    }
}

/// `from` is the newest version, when a publish says which it was made from.
fn still_newest(from: Option<u32>, newest: u32) -> Result<(), String> {
    match from {
        Some(from) if from != newest => Err(format!(
            "The newest version is {newest}, not {from}. Read it, and publish again from it."
        )),
        _ => Ok(()),
    }
}

/// Every artifact by its newest version, the one changed last first.
fn rows(conn: &Connection) -> rusqlite::Result<Vec<KeptArtifact>> {
    let mut select = conn.prepare(
        "SELECT a.id, a.title, a.summary, v.kind, a.version, v.session_id, v.session_title,
            v.backend, a.created_at, a.updated_at, v.picture_type IS NOT NULL,
            (SELECT s.thread FROM sessions s WHERE s.id = v.session_id)
         FROM artifacts a
         JOIN artifact_versions v ON v.artifact = a.id AND v.number = a.version
         ORDER BY a.updated_at DESC, a.rowid DESC",
    )?;
    select
        .query_map([], |row| {
            Ok(KeptArtifact {
                id: row.get(0)?,
                title: row.get(1)?,
                summary: row.get(2)?,
                kind: kind(&row.get::<_, String>(3)?),
                version: row.get(4)?,
                session: session(row, 5)?,
                thread: row.get(11)?,
                session_title: row.get(6)?,
                backend: BackendId::new(row.get::<_, String>(7)?),
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
                picture: row.get(10)?,
            })
        })?
        .collect()
}

fn kind(kept: &str) -> KeptArtifactKind {
    if kept == "markdown" {
        KeptArtifactKind::Markdown
    } else {
        KeptArtifactKind::Html
    }
}

fn session(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<u64>> {
    Ok(row
        .get::<_, Option<i64>>(column)?
        .and_then(|id| u64::try_from(id).ok()))
}

/// What a page that does not say is called: its file's name, or its folder's.
fn named(path: &Path) -> String {
    let name = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    };
    name.map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// `text` in at most `most` characters.
fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().take(most - 1).collect();
    format!("{}…", kept.trim_end())
}

fn lines(sections: &[Section], which: std::ops::Range<usize>) -> Vec<SectionLine> {
    which
        .map(|at| {
            let section = &sections[at];
            SectionLine {
                number: at + 1,
                depth: section.depth,
                title: section.title.clone(),
                bytes: section.whole - section.start,
            }
        })
        .collect()
}

fn read_section(text: &str, sections: &[Section], wanted: &str) -> Result<Read, String> {
    let wanted = wanted.trim().trim_start_matches('#').trim();
    let at = sections
        .iter()
        .position(|section| section.title.to_lowercase() == wanted.to_lowercase())
        .or_else(|| {
            let number: usize = wanted.parse().ok()?;
            (1..=sections.len()).contains(&number).then(|| number - 1)
        })
        .ok_or_else(|| {
            format!("The page has no section {wanted}. Read it without a section for its outline.")
        })?;
    let section = &sections[at];
    let to = cut(text, section.start, section.whole);
    if to == section.whole {
        return Ok(Read::Section {
            text: text[section.start..to].trim_end().to_owned(),
            under: Vec::new(),
        });
    }
    let last = sections[at + 1..]
        .iter()
        .take_while(|below| below.start < section.whole)
        .count();
    Ok(Read::Section {
        text: text[section.start..section.end].trim_end().to_owned(),
        under: lines(sections, at + 1..at + 1 + last),
    })
}

/// What is in `folder`, by name. One that is not there holds nothing, and
/// neither does a link, which is never walked.
fn entries(folder: &Path) -> HostResult<Vec<(String, PathBuf)>> {
    if is_link(folder) {
        return Ok(Vec::new());
    }
    let read = match std::fs::read_dir(folder) {
        Ok(read) => read,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::path("list", folder, err)),
    };
    read.map(|entry| {
        let entry = entry.map_err(|err| Error::path("list", folder, err))?;
        Ok((
            entry.file_name().to_string_lossy().into_owned(),
            entry.path(),
        ))
    })
    .collect()
}

/// A file under `folder` whose content is in no version, by `known`, their
/// hashes. A link is one: nothing published is.
fn unpublished(folder: &Path, known: &BTreeSet<String>) -> io::Result<Option<PathBuf>> {
    let read = match std::fs::read_dir(folder) {
        Ok(read) => read,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    for entry in read {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if let Some(changed) = unpublished(&path, known)? {
                return Ok(Some(changed));
            }
        } else if !kind.is_file() || !known.contains(&hex_digest(&std::fs::read(&path)?)) {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// A folder a publish copies into, gone with it unless it became a version.
struct Incoming(PathBuf);

impl Incoming {
    fn new(folder: &Path) -> Result<Self, String> {
        let mut bytes = [0u8; 8];
        crate::agent::fill_random(&mut bytes);
        let path = folder.join(format!("{INCOMING}{}", crate::agent::hex(&bytes)));
        std::fs::create_dir_all(&path).map_err(said)?;
        Ok(Self(path))
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        // The next start removes what stays.
        let _ = remove_tree(&Native, &self.0);
    }
}

/// How often a folder is tried again, and how long apart: a virus scanner
/// holds a file just written for a moment, and Windows moves no folder with
/// an open file in it.
const MOVES: usize = 20;
const MOVE_AGAIN: Duration = Duration::from_millis(50);

fn move_folder(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 1..MOVES {
        match std::fs::rename(from, to) {
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(MOVE_AGAIN);
            }
            moved => return moved,
        }
    }
    std::fs::rename(from, to)
}
