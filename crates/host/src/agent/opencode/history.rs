//! OpenCode's past conversations, as copies in Floti's data folder.
//!
//! OpenCode keeps them in one database, which Floti never opens. Its own
//! server tells what is in it ([`super::server`]), and what it says of a
//! conversation is kept in a file of its own, the lines of [`super::record`],
//! which History, the archive, a search and a reopened session's chat read
//! from then on. A copy has the time OpenCode last changed the conversation,
//! so that one that is not older is not read again, and of a copy and the file
//! a running session writes the later is the later. Once the session has ended
//! that file becomes the copy, where it is whole and says more than the copy
//! ([`Past::take`]), until OpenCode is asked. The copies are readable by this
//! user alone, and one goes once OpenCode no longer has its conversation.
//!
//! A look that cannot finish knows nothing of what it did not see: a copy goes
//! only by a list read to its end, and stays as it was where its conversation
//! could not be read whole.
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

use super::record::{Reader, message_line, moment, said_in};
use super::server::{Page, Server, unread};
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::launch_folder::{LAUNCHES_DIR, read_status};
use crate::agent::live::{BlockChange, RecordReader as _};
use crate::agent::transcript::session_title_from;
use crate::agent::{Conversation, Transcript};
use crate::platform::links;
use crate::platform::private_files::{Native as PrivateNative, PrivateFiles as _};
use crate::platform::process_tree;
use crate::{Error, Result};

/// The folder of what Floti keeps for OpenCode, under its data folder, and in
/// it that of the copies.
const FOLDER: &str = "opencode";
const COPIES: &str = "conversations";

/// The folder of the files a running session's conversations are in, in its
/// launch folder.
pub(super) const LIVE_DIR: &str = "conversations";

/// The most of such a file read: more than the plugin lets one grow to.
const MAX_LIVE: u64 = 64 * 1024 * 1024;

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
    /// How long one look, or one question, may take in all.
    pub within: Duration,
}

/// The sizes and times of the database and of what is still to go in it.
type Stamp = [Option<(u64, Option<SystemTime>)>; 2];

/// Where the copies are under Floti's data folder.
fn place() -> PathBuf {
    Path::new(FOLDER).join(COPIES)
}

/// The database's sizes and times, those of a file that is not there as none.
///
/// # Errors
///
/// The OS would not say.
fn stamp_of(database: &Path) -> Result<Stamp> {
    let mut beside = database.as_os_str().to_owned();
    beside.push("-wal");
    let of = |file: &Path| match std::fs::metadata(file) {
        Ok(meta) => Ok(Some((meta.len(), meta.modified().ok()))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::path("look at", file, source)),
    };
    Ok([of(database)?, of(Path::new(&beside))?])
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
    /// The first message undone. From it on the copy's lines are undone ones.
    undone: Option<String>,
}

#[derive(Deserialize)]
struct FirstLine {
    session: Header,
}

impl Header {
    /// What OpenCode's server says of a session, but for its first prompt:
    /// `None` for a subagent's, and for one Floti cannot name a file for.
    ///
    /// # Errors
    ///
    /// It is not a session as Floti knows one.
    fn of(session: &Value) -> Result<Option<Self>> {
        let text = |pointer: &str| session.pointer(pointer)?.as_str().map(str::to_owned);
        let time = |pointer: &str| session.pointer(pointer)?.as_u64();
        let strange = || unread("it has a session Floti cannot read");
        let id = text("/id").ok_or_else(strange)?;
        if text("/parentID").is_some() || !is_name(&id) {
            return Ok(None);
        }
        Ok(Some(Self {
            id,
            title: text("/title"),
            directory: text("/location/directory"),
            created: time("/time/created"),
            updated: time("/time/updated").ok_or_else(strange)?,
            prompt: None,
            undone: text("/revert/messageID"),
        }))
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
        let mut files: Vec<PathBuf> = match std::fs::read_dir(&launches) {
            Ok(folders) => folders
                .flatten()
                .map(|folder| file_of(&folder.path().join(LIVE_DIR), id))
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
            && looked.stamp != Some(stamp_of(&source.database)?)
        {
            looked.stamp = None;
            let held = &mut *looked;
            match apart(|| self.look(source, &folder, held)) {
                Ok(true) => looked.stamp = stamp_of(&source.database).ok(),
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

    /// Reads every session that changed: whether all there is was read.
    ///
    /// # Errors
    ///
    /// The list of them could not be read to its end. No copy has gone.
    fn look(&self, source: &Source, folder: &Path, looked: &mut Looked) -> Result<bool> {
        let until = Instant::now() + source.within;
        // Starting it where there is none would make one.
        if stamp_of(&source.database)?[0].is_none() {
            return Ok(true);
        }
        let server = self.server(source, until)?;
        let mut is_whole = true;
        for _ in 0..LISTS {
            let mut there = HashSet::new();
            let mut changed = Vec::new();
            let mut can_read_each = true;
            each_page(
                |cursor| server.sessions(cursor).map(Some),
                |session| {
                    let now = match Header::of(&session) {
                        Ok(Some(now)) => now,
                        Ok(None) => return Ok(()),
                        Err(_) => {
                            can_read_each = false;
                            return Ok(());
                        }
                    };
                    let known = looked.known(folder)?.get(&now.id);
                    if there.insert(now.id.clone()) && !known.is_some_and(|known| known.is(&now)) {
                        changed.push(now);
                    }
                    Ok(())
                },
            )?;
            let copies = looked.known(folder)?;
            if can_read_each {
                copies.retain(|id, _| there.contains(id));
                leave_only(folder, &there);
            }
            is_whole &= can_read_each;
            if changed.is_empty() {
                break;
            }
            for now in changed {
                if Instant::now() >= until {
                    return Ok(false);
                }
                match copy(&server, folder, now) {
                    Ok(Some(header)) => drop(copies.insert(header.id.clone(), header)),
                    Ok(None) => {}
                    // The others may be read all the same.
                    Err(_) => is_whole = false,
                }
            }
        }
        Ok(is_whole)
    }

    fn server(&self, source: &Source, until: Instant) -> Result<Server> {
        let folder = self.private_folder()?;
        let tree = &process_tree::Native;
        Server::start(&source.program, &source.env, &folder, until, tree)
    }

    /// The folder of what Floti keeps for OpenCode, there and this user's alone.
    fn private_folder(&self) -> Result<PathBuf> {
        let data = self.data.get().map(|data| data.join(FOLDER));
        let folder = data.ok_or_else(|| Error::Refused("Floti has no folder yet.".into()))?;
        PrivateNative.private_folder(&folder)?;
        Ok(folder)
    }

    /// Whether OpenCode has conversation `id`, by what it says now: true as
    /// well where it cannot be asked, as a launch that reopens one finds out.
    /// Its copy is brought up to date.
    ///
    /// # Errors
    ///
    /// OpenCode answered with something else.
    pub fn holds(&self, id: &str, source: Option<&Source>) -> Result<bool> {
        if !is_name(id) {
            return Ok(false);
        }
        let (Some(folder), Some(source)) = (self.copies(), source) else {
            return Ok(true);
        };
        match stamp_of(&source.database) {
            Ok([None, _]) => return Ok(false),
            Ok(_) => {}
            Err(_) => return Ok(true),
        }
        let until = Instant::now() + source.within;
        apart(|| {
            let Ok(server) = self.server(source, until) else {
                return Ok(true);
            };
            let session = match server.session(id) {
                Ok(Some(session)) => session,
                Ok(None) => return Ok(false),
                Err(_) => return Ok(true),
            };
            if session.get("id").and_then(Value::as_str) != Some(id) {
                return Err(unread("it answered with another one"));
            }
            // A look under way brings the copy up to date itself.
            if let Ok(mut looked) = self.looked.try_lock()
                && let Ok(copies) = looked.known(&folder)
                && let Ok(Some(now)) = Header::of(&session)
                && !copies.get(id).is_some_and(|known| known.is(&now))
                && let Ok(Some(header)) = copy(&server, &folder, now)
            {
                copies.insert(header.id.clone(), header);
            }
            Ok(true)
        })
    }

    /// The launch whose folder is `launch` is over: the file of the
    /// conversation it was in last becomes the copy, where it is the whole
    /// conversation and goes on past the copy there is.
    pub fn take(&self, launch: &Path) {
        // Most launches are another agent's.
        let live = launch.join(LIVE_DIR);
        if !live.is_dir() {
            return;
        }
        let Some(id) = read_status(launch).and_then(|status| status.conversation_id) else {
            return;
        };
        let Some(folder) = self.copies().filter(|_| is_name(&id)) else {
            return;
        };
        let mut looked = self.looked();
        let Some((header, text)) = live_in(launch, &id) else {
            return;
        };
        let Ok(copies) = looked.known(&folder) else {
            return;
        };
        if copies
            .get(&id)
            .is_some_and(|known| known.updated >= header.updated)
        {
            return;
        }
        let file = file_of(&folder, &id);
        let written = self.private_folder().and_then(|_| {
            std::fs::create_dir_all(&folder)
                .map_err(|source| Error::path("create", &folder, source))?;
            PrivateNative.write(&file, text.as_bytes())
        });
        match written {
            Ok(()) => {
                let _ = File::options()
                    .write(true)
                    .open(&file)
                    .and_then(|copy| copy.set_modified(time_of(&header)));
                copies.insert(id, header);
                // It is OpenCode that has the conversation as it is.
                looked.stamp = None;
                self.ask();
            }
            Err(err) => log_line!("floti host: {err}"),
        }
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

/// Gives `each` item of the list `page` answers from a cursor on, to its end:
/// whether there is such a list.
///
/// # Errors
///
/// A page could not be read, or the list comes back to where it was.
fn each_page(
    page: impl Fn(Option<&str>) -> Result<Option<Page>>,
    mut each: impl FnMut(Value) -> Result<()>,
) -> Result<bool> {
    let mut seen = HashSet::new();
    let mut cursor = None;
    loop {
        let Some(Page { items, next }) = page(cursor.as_deref())? else {
            return Ok(false);
        };
        for item in items {
            each(item)?;
        }
        let Some(next) = next else { return Ok(true) };
        if !seen.insert(next.clone()) {
            return Err(unread("its list has no end"));
        }
        cursor = Some(next);
    }
}

/// When OpenCode last changed the conversation of `header`.
fn time_of(header: &Header) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(header.updated)
}

/// The file of conversation `id` in the launch folder `launch` as a copy of it,
/// with its first line as that is now. `None` for one that is not the whole
/// conversation, has nothing said in it, or is reached through a link.
fn live_in(launch: &Path, id: &str) -> Option<(Header, String)> {
    let folder = launch.join(LIVE_DIR);
    let file = file_of(&folder, id);
    if [launch, &folder, &file].into_iter().any(links::is_link) {
        return None;
    }
    let meta = std::fs::symlink_metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > MAX_LIVE {
        return None;
    }
    let text = std::fs::read_to_string(&file).ok()?;
    // What was being written as the program ended is half a line.
    let text = &text[..=text.rfind('\n')?];
    let (first, rest) = text.split_once('\n')?;
    let FirstLine { session } = serde_json::from_str(first).ok()?;
    if session.id != id {
        return None;
    }
    let (mut prompt, mut undone, mut updated) = (None, None, 0);
    for line in rest.lines() {
        let line: Value = serde_json::from_str(line).ok()?;
        // The rest is where OpenCode has it.
        if line.get("earlier").is_some() {
            return None;
        }
        if let Some(line) = line.get("undone") {
            let id = line.pointer("/message/id").and_then(Value::as_str);
            undone = undone.or(id.map(str::to_owned));
        } else if prompt.is_none() {
            prompt = said_in(&line).map(prompt_of);
        }
        let times = ["/at", "/message/time/created", "/message/time/completed"];
        let last = times.iter().filter_map(|at| moment(line.pointer(at))).max();
        updated = updated.max(last.unwrap_or_default());
    }
    let header = Header {
        prompt: Some(prompt?),
        undone,
        updated,
        ..session
    };
    let text = format!("{}\n{rest}", json!({ "session": header }));
    Some((header, text))
}

/// As much of the first thing `said` as a title is made of.
fn prompt_of(said: &str) -> String {
    let said = said.trim();
    said[..said.floor_char_boundary(PROMPT_BYTES)].to_owned()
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
///
/// # Errors
///
/// One of its pages could not be read, or the copy not written. The copy there
/// was stays.
fn copy(server: &Server, folder: &Path, session: Header) -> Result<Option<Header>> {
    let file = file_of(folder, &session.id);
    let temporary = file.with_extension("jsonl.tmp");
    let copied = copy_to(&temporary, server, session).and_then(|copied| {
        if copied.is_some() {
            std::fs::rename(&temporary, &file)
                .map_err(|source| Error::path("write", &file, source))?;
        }
        Ok(copied)
    });
    if !matches!(copied, Ok(Some(_))) {
        let _ = std::fs::remove_file(&temporary);
    }
    copied
}

fn copy_to(file: &Path, server: &Server, mut session: Header) -> Result<Option<Header>> {
    let failed = |source| Error::path("write", file, source);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let mut out = BufWriter::new(File::create(file).map_err(failed)?);
    // The first line has the first prompt, so what comes before that waits.
    let mut waiting = Some(String::new());
    let mut is_undone = false;
    let id = session.id.clone();
    let is_there = each_page(
        |cursor| server.messages(&id, cursor),
        |message| {
            let of = message.get("id").and_then(Value::as_str);
            is_undone |= of.is_some() && of == session.undone.as_deref();
            let line = message_line(message);
            if is_undone {
                let line = format!("{{\"undone\":{line}}}\n");
                return match &mut waiting {
                    Some(waiting) => {
                        waiting.push_str(&line);
                        Ok(())
                    }
                    None => out.write_all(line.as_bytes()).map_err(failed),
                };
            }
            let Some(lines) = &mut waiting else {
                return writeln!(out, "{line}").map_err(failed);
            };
            lines.push_str(&line);
            lines.push('\n');
            let said: Option<Value> = serde_json::from_str(&line).ok();
            session.prompt = said.as_ref().and_then(said_in).map(prompt_of);
            if session.prompt.is_some() {
                write!(out, "{}\n{lines}", json!({ "session": session })).map_err(failed)?;
                waiting = None;
            }
            Ok(())
        },
    )?;
    if !is_there {
        return Ok(None);
    }
    if let Some(lines) = waiting {
        write!(out, "{}\n{lines}", json!({ "session": session })).map_err(failed)?;
    }
    let out = out.into_inner().map_err(|err| failed(err.into_error()))?;
    out.set_modified(time_of(&session)).map_err(failed)?;
    Ok(Some(session))
}

/// The turns somebody took in `file`, by the blocks a chat shows of it: what
/// was said, and a marker for each tool called.
fn messages_in(file: &Path) -> std::io::Result<Vec<ArchiveMessage>> {
    let mut reader = Reader::default();
    let mut changes = Vec::new();
    let mut messages = Vec::new();
    lines::for_each_line_from(file, Encoding::Plain, Default::default(), |at, line| {
        reader.line(at, line, &mut changes);
        messages.extend(changes.drain(..).filter_map(message_of));
        std::ops::ControlFlow::Continue(())
    })?;
    Ok(messages)
}

/// The message a new block is, if it is one somebody said.
fn message_of(change: BlockChange) -> Option<ArchiveMessage> {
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
}

#[cfg(test)]
mod tests;
