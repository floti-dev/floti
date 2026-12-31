//! OpenCode's past conversations, as copies in Floti's data folder.
//!
//! OpenCode keeps them in one database, which Floti never opens. Its own
//! server tells what is in it ([`super::server`]), and what it says of a
//! conversation is kept in a file of its own, the lines of [`super::record`],
//! which History, the archive, a search and a reopened session's chat read
//! from then on. A copy has the time OpenCode last changed the conversation,
//! so that one that is not older is not read again, and of a copy and the file
//! a running session writes the later is the later. That file is the copy once
//! the session has ended, until OpenCode is asked. The copies are readable by
//! this user alone, and one goes once OpenCode no longer has its conversation.
//!
//! The server is some 290 MB for the second or two a look takes, so there is
//! one only when it is worth it: History was looked at or a session ended
//! ([`Past::ask`]), and the database is not as the last look left it, by its
//! size and time. It is ended with the look. Between looks the copies are what
//! there is, and with no server that starts they stay as they are.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufRead as _, BufReader, BufWriter, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use floti_protocol::channels::sessions::{ArchiveMessage, ArchiveRole, BlockBody};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::record::{Reader, message_line};
use super::server::Server;
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::launch_folder::{KEPT_DIR, LAUNCHES_DIR};
use crate::agent::live::{BlockChange, RecordReader as _};
use crate::agent::transcript::session_title_from;
use crate::agent::{Conversation, Transcript};
use crate::platform::private_files::{Native as PrivateNative, PrivateFiles as _};
use crate::{Error, Result};

/// The folder of what Floti keeps for OpenCode, under its data folder, and in
/// it that of the copies.
const FOLDER: &str = "opencode";
const COPIES: &str = "conversations";

/// How long one look may read conversations. The rest is for the next one.
const LOOKS_FOR: Duration = Duration::from_secs(10);

/// How often a look lists the sessions again, for what changed meanwhile.
const LISTS: usize = 3;

/// The most of a first prompt kept for a title.
const PROMPT_BYTES: usize = 2 * 1024;

/// The most of a copy read for its first line.
const MAX_HEADER: u64 = 64 * 1024;

/// How OpenCode is run, and where its database is.
pub(super) struct Source {
    pub program: OsString,
    pub env: Vec<(OsString, OsString)>,
    pub database: PathBuf,
}

/// The sizes and times of the database and of what is still to go in it.
type Stamp = [Option<(u64, Option<SystemTime>)>; 2];

/// Where the copies are under Floti's data folder, and a running session's
/// under what its launch folder keeps.
pub(super) fn place() -> PathBuf {
    Path::new(FOLDER).join(COPIES)
}

fn stamp_of(database: &Path) -> Stamp {
    let mut beside = database.as_os_str().to_owned();
    beside.push("-wal");
    [database.as_os_str().to_owned(), beside].map(|file| {
        let meta = std::fs::metadata(file).ok()?;
        Some((meta.len(), meta.modified().ok()))
    })
}

/// What the first line of a copy says of its conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Header {
    id: String,
    title: Option<String>,
    directory: Option<String>,
    created: Option<u64>,
    updated: u64,
    /// The first thing the user said: none where nothing was.
    prompt: Option<String>,
    /// The first message undone, from which on none is in the copy.
    undone: Option<String>,
}

#[derive(Deserialize)]
struct FirstLine {
    session: Header,
}

impl Header {
    /// What OpenCode's server says of a session, but for its first prompt:
    /// `None` for a subagent's, and for one Floti cannot name a file for.
    fn of(session: &Value) -> Option<Self> {
        let text = |pointer: &str| session.pointer(pointer)?.as_str().map(str::to_owned);
        let time = |pointer: &str| session.pointer(pointer)?.as_u64();
        let id = text("/id").filter(|id| is_name(id))?;
        if text("/parentID").is_some() {
            return None;
        }
        Some(Self {
            id,
            title: text("/title"),
            directory: text("/location/directory"),
            created: time("/time/created"),
            updated: time("/time/updated")?,
            prompt: None,
            undone: text("/revert/messageID"),
        })
    }

    /// Whether a copy with this first line is one of `now`.
    fn is(&self, now: &Self) -> bool {
        let known = Self {
            prompt: None,
            ..self.clone()
        };
        known == *now
    }

    fn conversation(&self, file: PathBuf) -> Option<Conversation> {
        let prompt = self.prompt.clone()?;
        // What OpenCode calls one it has made no title for.
        let named = self.title.as_deref().map(str::trim);
        let named = named.filter(|title| !title.is_empty() && !title.starts_with("New session"));
        let (title, title_fallback) = match named {
            Some(title) => (title.to_owned(), false),
            None => {
                let derived = session_title_from(&[prompt]);
                (derived.text, derived.fallback)
            }
        };
        Some(Conversation {
            id: self.id.clone(),
            folder: self.directory.clone().filter(|folder| !folder.is_empty()),
            title,
            title_fallback,
            first_at_ms: self.created,
            last_at_ms: Some(self.updated),
            file,
        })
    }
}

/// Whether `id` is nothing but a name, and so safe as a file's.
fn is_name(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

#[derive(Default)]
struct Looked {
    /// The copies' first lines, by their conversations' ids: `None` before
    /// they were read.
    copies: Option<HashMap<String, Header>>,
    /// The database as the last look that read all of it left it.
    stamp: Option<Stamp>,
}

/// The copies, and what is known of them.
#[derive(Default)]
pub(super) struct Past {
    /// Floti's data folder, once the host has told it.
    data: OnceLock<PathBuf>,
    asked: AtomicBool,
    looked: Mutex<Looked>,
}

impl Past {
    pub fn use_data_folder(&self, data: &Path) {
        // Given once, as the host starts.
        let _ = self.data.set(data.to_path_buf());
    }

    /// The folder of the copies.
    pub fn copies(&self) -> Option<PathBuf> {
        Some(self.data.get()?.join(place()))
    }

    /// The folder every running session's file is under.
    pub fn launches(&self) -> Option<PathBuf> {
        Some(self.data.get()?.join(LAUNCHES_DIR))
    }

    /// The next [`conversations`](Self::conversations) may start OpenCode.
    pub fn ask(&self) {
        self.asked.store(true, Ordering::SeqCst);
    }

    pub fn is_asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst)
    }

    fn looked(&self) -> MutexGuard<'_, Looked> {
        self.looked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The files conversation `id` is in: those of running sessions, and its
    /// copy.
    pub fn records(&self, id: &str) -> Result<Vec<PathBuf>> {
        let (Some(launches), Some(copies)) = (self.launches(), self.copies()) else {
            return Ok(Vec::new());
        };
        if !is_name(id) {
            return Ok(Vec::new());
        }
        let copy = file_of(&copies, id);
        let live = Path::new(KEPT_DIR).join(place());
        let mut files: Vec<PathBuf> = match std::fs::read_dir(&launches) {
            Ok(folders) => folders
                .flatten()
                .map(|folder| file_of(&folder.path().join(&live), id))
                .collect(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(_) if copy.is_file() => Vec::new(),
            Err(source) => return Err(Error::path("list", &launches, source)),
        };
        files.push(copy);
        files.retain(|file| file.is_file());
        Ok(files)
    }

    /// Every conversation, most recent first: those of the copies, which are
    /// brought up to date first where that was asked for and `source` can.
    ///
    /// # Errors
    ///
    /// OpenCode was to be asked and could not be.
    pub fn conversations(&self, source: Option<&Source>) -> Result<Vec<Conversation>> {
        let Some(folder) = self.copies() else {
            return Ok(Vec::new());
        };
        let mut looked = self.looked();
        if let Some(source) = source
            && self.asked.swap(false, Ordering::SeqCst)
            && looked.stamp != Some(stamp_of(&source.database))
        {
            looked.stamp = None;
            let held = &mut *looked;
            match apart(|| self.look(source, &folder, held)) {
                Ok(true) => looked.stamp = Some(stamp_of(&source.database)),
                Ok(false) => self.ask(),
                // What was read before stays indexed.
                Err(err) => return Err(err),
            }
        }
        let copies = looked.known(&folder)?;
        let mut found: Vec<Conversation> = copies
            .values()
            .filter_map(|header| header.conversation(file_of(&folder, &header.id)))
            .collect();
        found.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
        Ok(found)
    }

    /// Reads every session that changed: whether all of them were.
    fn look(&self, source: &Source, folder: &Path, looked: &mut Looked) -> Result<bool> {
        let until = Instant::now() + LOOKS_FOR;
        // Starting it where there is none would make one.
        if !source.database.is_file() {
            looked.known(folder)?.clear();
            leave_only(folder, &HashSet::new());
            return Ok(true);
        }
        let server = self.server(source)?;
        for _ in 0..LISTS {
            let mut there = HashSet::new();
            let mut changed = Vec::new();
            let mut cursor = None;
            loop {
                let page = server.sessions(cursor.as_deref())?;
                for now in page.items.iter().filter_map(Header::of) {
                    let known = looked.known(folder)?.get(&now.id);
                    if there.insert(now.id.clone()) && !known.is_some_and(|known| known.is(&now)) {
                        changed.push(now);
                    }
                }
                if page.next.is_none() || page.next == cursor {
                    break;
                }
                cursor = page.next;
            }
            let copies = looked.known(folder)?;
            copies.retain(|id, _| there.contains(id));
            leave_only(folder, &there);
            if changed.is_empty() {
                break;
            }
            for now in changed {
                if Instant::now() >= until {
                    return Ok(false);
                }
                if let Some(header) = copy(&server, folder, now)? {
                    copies.insert(header.id.clone(), header);
                }
            }
        }
        Ok(true)
    }

    fn server(&self, source: &Source) -> Result<Server> {
        let data = self.data.get().map(|data| data.join(FOLDER));
        let folder = data.ok_or_else(|| Error::Refused("Floti has no folder yet.".into()))?;
        PrivateNative.private_folder(&folder)?;
        Server::start(&source.program, &source.env, &folder)
    }

    /// Whether OpenCode has conversation `id` now, whose copy is then brought
    /// up to date.
    pub fn holds(&self, id: &str, source: Option<&Source>) -> Result<bool> {
        let (Some(folder), Some(source)) = (self.copies(), source) else {
            return Ok(self.records(id)?.iter().any(|file| file.is_file()));
        };
        if !is_name(id) || !source.database.is_file() {
            return Ok(false);
        }
        let mut looked = self.looked();
        if looked.stamp == Some(stamp_of(&source.database)) {
            return Ok(looked.known(&folder)?.contains_key(id));
        }
        let held = &mut *looked;
        apart(|| {
            let server = self.server(source)?;
            let Some(session) = server.session(id)? else {
                return Ok(false);
            };
            let copies = held.known(&folder)?;
            if let Some(now) = Header::of(&session)
                && !copies.get(id).is_some_and(|known| known.is(&now))
                && let Some(header) = copy(&server, &folder, now)?
            {
                copies.insert(header.id.clone(), header);
            }
            Ok(true)
        })
    }

    /// The messages of the copy of conversation `id`.
    pub fn transcript(&self, id: &str) -> Result<Option<Transcript>> {
        let Some(folder) = self.copies().filter(|_| is_name(id)) else {
            return Ok(None);
        };
        let file = file_of(&folder, id);
        let Some(header) = header_in(&file) else {
            return Ok(None);
        };
        let Some(conversation) = header.conversation(file.clone()) else {
            return Ok(None);
        };
        Ok(Some(Transcript {
            conversation,
            messages: messages_in(&file).map_err(|err| Error::path("read", &file, err))?,
        }))
    }
}

impl Looked {
    /// The copies in `folder`, read once.
    fn known(&mut self, folder: &Path) -> Result<&mut HashMap<String, Header>> {
        let copies = match self.copies.take() {
            Some(copies) => copies,
            None => match std::fs::read_dir(folder) {
                Ok(files) => files
                    .flatten()
                    .filter_map(|file| header_in(&file.path()))
                    .map(|header| (header.id.clone(), header))
                    .collect(),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
                Err(source) => return Err(Error::path("list", folder, source)),
            },
        };
        Ok(self.copies.insert(copies))
    }
}

/// Runs `work` on a thread of its own: what asks a server waits for it, which
/// a thread that runs async work must not.
fn apart<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| match scope.spawn(work).join() {
        Ok(done) => done,
        Err(panic) => std::panic::resume_unwind(panic),
    })
}

/// Removes every file in `folder` that is not the copy of one of `ids`.
fn leave_only(folder: &Path, ids: &HashSet<String>) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        let id = name.to_str().and_then(|name| name.strip_suffix(".jsonl"));
        if !id.is_some_and(|id| ids.contains(id)) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

fn file_of(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.jsonl"))
}

/// The first line of the copy `file`: `None` for one that is not whole.
fn header_in(file: &Path) -> Option<Header> {
    if file.extension()? != "jsonl" {
        return None;
    }
    let mut line = Vec::new();
    BufReader::new(File::open(file).ok()?.take(MAX_HEADER))
        .read_until(b'\n', &mut line)
        .ok()?;
    let first: FirstLine = serde_json::from_slice(&line).ok()?;
    (file.file_stem()?.to_str()? == first.session.id).then_some(first.session)
}

/// Copies the messages of `session`, whole or not at all, and answers the
/// copy's first line. `None` where the session has gone meanwhile.
fn copy(server: &Server, folder: &Path, mut session: Header) -> Result<Option<Header>> {
    let Some(mut page) = server.messages(&session.id, None)? else {
        return Ok(None);
    };
    session.prompt = page.items.iter().find_map(|message| {
        let said = message.get("text")?.as_str()?.trim();
        let is_users = message.get("type").and_then(Value::as_str) == Some("user");
        // A picture alone is something said.
        is_users.then(|| said[..said.floor_char_boundary(PROMPT_BYTES)].to_owned())
    });
    let file = file_of(folder, &session.id);
    let temporary = file.with_extension("jsonl.tmp");
    let failed = |source| Error::path("write", &file, source);
    std::fs::create_dir_all(folder).map_err(failed)?;
    let mut out = BufWriter::new(File::create(&temporary).map_err(failed)?);
    writeln!(out, "{}", json!({ "session": session })).map_err(failed)?;
    'pages: loop {
        for message in page.items {
            let id = message.get("id").and_then(Value::as_str);
            if id.is_some() && id == session.undone.as_deref() {
                break 'pages;
            }
            writeln!(out, "{}", message_line(message)).map_err(failed)?;
        }
        let Some(cursor) = page.next else { break };
        match server.messages(&session.id, Some(&cursor))? {
            // One that gives the same place again would never end.
            Some(next) if next.next.as_ref() != Some(&cursor) => page = next,
            Some(_) => break,
            None => return Ok(None),
        }
    }
    let out = out.into_inner().map_err(|err| failed(err.into_error()))?;
    out.set_modified(UNIX_EPOCH + Duration::from_millis(session.updated))
        .map_err(failed)?;
    drop(out);
    std::fs::rename(&temporary, &file).map_err(failed)?;
    Ok(Some(session))
}

/// The turns somebody took in `file`, by the blocks a chat shows of it: what
/// was said, and a marker for each tool called.
fn messages_in(file: &Path) -> std::io::Result<Vec<ArchiveMessage>> {
    let mut reader = Reader::default();
    let mut changes = Vec::new();
    lines::for_each_line_from(file, Encoding::Plain, Default::default(), |at, line| {
        reader.line(at, line, &mut changes);
        std::ops::ControlFlow::Continue(())
    })?;
    let messages = changes.into_iter().filter_map(|change| {
        let BlockChange::New(block) = change else {
            return None;
        };
        let tags = (1..=block.pictures.len()).map(|n| format!("[Image #{n}]"));
        let (role, text) = match block.body {
            BlockBody::User { text } => {
                let words = Some(text).filter(|text| !text.is_empty());
                let parts: Vec<String> = tags.chain(words).collect();
                (ArchiveRole::User, parts.join(" "))
            }
            BlockBody::Assistant { text } => (ArchiveRole::Assistant, text),
            // A row that is no part of an answer is a notice.
            BlockBody::Tool { name, .. } if block.id.contains('.') && name != "Error" => {
                (ArchiveRole::Assistant, format!("[tool: {name}]"))
            }
            BlockBody::Tool { .. } | BlockBody::Thinking { .. } => return None,
        };
        Some(ArchiveMessage {
            uuid: block.id,
            role,
            at: block.at,
            text,
            thinking: false,
        })
    });
    Ok(messages.collect())
}

#[cfg(test)]
mod tests;
