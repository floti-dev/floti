//! The files a session and every session below it changed
//! (`session:changes`), and the edits of one of them (`session:fileEdits`),
//! by their agents' own records, for the user's own clients. They read what a
//! conversation holds, so whoever may follow one may read this. No path is
//! logged.
//!
//! **Which sessions** ([`family`]): the session in all its runs, those it
//! started, those they started and so on, running or ended.
//!
//! **A record is read once.** What it said is kept in the host's database
//! with the file's size and time, and stands while the file has them, through
//! a restart too. The first look at a session reads no record: it lists what
//! is kept, and each look after it reads one more, the latest session's first
//! and one at a time in the whole host, until all are read. A session that
//! runs is read on from where the last look got to, or from the conversation a
//! client follows, which reads it already.
//!
//! **A record that cannot be read is told as such**, never as one that changed
//! nothing: the list says how many sessions have one. It counts as looked at,
//! so nothing waits on it, and is tried again at later looks, further and
//! further apart ([`RETRY_FIRST`]).
//!
//! **A file in one of Floti's worktrees is the project's file.** Its path is
//! told from its spelling, so it is right once the worktree is gone.
//!
//! **The lines of an edit are never kept.** They are read from the record when
//! a client asks for them, which holds whatever became of the file since. An
//! edit no record holds any more is still counted, and an answer says how many
//! of those there are.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::{
    ChangedFile, ChangedFiles, ChangedFilesEvent, EditChange, FILE_EDITS, FileEditsPage,
    FileEditsRequest, RecordedEdit, SessionChangedFiles,
};
use rusqlite::{Connection, OptionalExtension as _, params};
use tokio::sync::Notify;

use crate::agent::AgentBackend;
use crate::agent_config::normalize;
use crate::conversation::{self, Change, Found, RecordStamp, Tail, Touched};
use crate::platform::windows_path::comparable;
use crate::server::hosted::{NAME_SHOWN, session_id};
use crate::server::topics::Followed;
use crate::store::Store;
use crate::workspace::worktrees::in_repository;

/// What a kept row was made by. A row of another number is read again: raise
/// it when a reader finds edits it did not find before.
const FORMAT: i64 = 1;

/// After how many looks without a change what a running session changed is
/// kept, about half a minute: a restart then finds it.
const QUIET_LOOKS: u32 = 40;

/// How long a record that could not be read is left alone: at first, and at
/// most. Each failure doubles it.
const RETRY_FIRST: Duration = Duration::from_secs(10);
const RETRY_LAST: Duration = Duration::from_secs(5 * 60);

/// The most sessions above one another that are looked at: a guard against a
/// row that names itself somewhere above.
const DEEPEST: usize = 32;

/// What a followed conversation changed, by session and conversation, where
/// somebody follows it: the inner one is `None` where its record is the one
/// given.
type InConversation = dyn Fn(u64, &str, Option<&RecordStamp>) -> Option<Option<(RecordStamp, Vec<Change>)>>
    + Send
    + Sync;

/// Finds what sessions changed.
pub(super) struct ChangedBySession {
    pub store: Arc<Mutex<Store>>,
    pub backends: Vec<Arc<dyn AgentBackend>>,
    pub home: Option<PathBuf>,
    pub followed: Box<InConversation>,
    /// Held while a record is read from its start.
    pub reading: Mutex<()>,
    /// The clock that says when a record is tried again.
    pub now: Box<dyn Fn() -> Instant + Send + Sync>,
}

/// Which records a look may read from their start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MayRead {
    Nothing,
    /// One, unless another look reads one now.
    One,
    /// One, after whatever is read now.
    OneInTurn,
}

/// A conversation, by the agent that keeps it and that agent's id for it.
type Key = (BackendId, String);

/// One session's row, as far as this needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Member {
    session: u64,
    backend: BackendId,
    /// The conversations it was in, the one it is in now last.
    conversations: Vec<String>,
    cwd: PathBuf,
    /// What it is called on screen.
    name: String,
    /// Whether it is below the session asked about.
    is_below: bool,
    running: bool,
}

/// A session, in all its runs, and every session below it.
#[derive(Debug, Default, PartialEq, Eq)]
struct Family {
    /// The project's folder, never a worktree of it.
    project: PathBuf,
    /// Oldest first, but for the session itself, which comes before them all.
    members: Vec<Member>,
}

impl Family {
    /// Each conversation once, in the order they are read, with the session it
    /// is of and whether that is in it now and runs: the session's own first,
    /// then the latest below it.
    fn in_turn(&self) -> Vec<(Key, &Member, bool)> {
        let (own, below): (Vec<&Member>, Vec<&Member>) =
            self.members.iter().partition(|member| !member.is_below);
        let mut turns: Vec<(Key, &Member, bool)> = Vec::new();
        let mut places: HashMap<Key, usize> = HashMap::new();
        for member in own.into_iter().rev().chain(below.into_iter().rev()) {
            for (key, running) in keys_of(member) {
                match places.get(&key) {
                    // One that was resumed is in several rows, and runs in one.
                    Some(&place) if running => turns[place] = (key, member, true),
                    Some(_) => {}
                    None => {
                        places.insert(key.clone(), turns.len());
                        turns.push((key, member, running));
                    }
                }
            }
        }
        turns
    }
}

/// Where a file is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// The same for each spelling of it.
    key: String,
    /// In the project, where it was in a worktree of it.
    path: PathBuf,
    /// The worktree it was changed in, and where it is there.
    in_worktree: Option<(PathBuf, PathBuf)>,
}

/// One edit of a record, its file placed.
struct Mark {
    from: Arc<Place>,
    to: Option<Arc<Place>>,
}

/// What is known of one conversation's record.
#[derive(Default)]
struct Record {
    /// The record as it was when `changes` was read. None where nothing was,
    /// or where there is no record any more.
    stamp: Option<RecordStamp>,
    changes: Vec<Change>,
    /// One for each edit of each change.
    marks: Vec<Vec<Mark>>,
    /// Reads on while its session runs.
    tail: Option<Tail>,
    /// Its session has ended, and it was read since.
    settled: bool,
    /// The agent had no record when it was looked for.
    missing: bool,
    /// The database holds it as it is.
    kept: bool,
    /// Looks since it changed.
    quiet: u32,
    /// The last read failed.
    failed: Option<Failed>,
}

/// That a record could not be read.
#[derive(Debug, Clone, Copy)]
struct Failed {
    /// How long it is left alone.
    wait: Duration,
    /// When it is tried again.
    again: Instant,
}

impl Failed {
    /// After `before`, if that try failed too.
    fn after(before: Option<Self>, now: Instant) -> Self {
        let wait = before.map_or(RETRY_FIRST, |failed| (failed.wait * 2).min(RETRY_LAST));
        Self {
            wait,
            again: now + wait,
        }
    }
}

/// One session's changed files, as they were at the last look.
pub(super) struct Listing {
    session: u64,
    wake: Arc<Notify>,
    /// How many changes the database had taken when `family` was read.
    read_at: Option<u64>,
    family: Family,
    records: HashMap<Key, Record>,
    looked: bool,
    told: ChangedFiles,
    /// The worktrees the files told are in, and whether each was there.
    worktrees: HashMap<PathBuf, bool>,
}

/// A file as the edits so far leave it.
struct Folded<'a> {
    place: &'a Arc<Place>,
    added: u32,
    removed: u32,
    deleted: bool,
    /// It was not there before these sessions.
    is_made: bool,
    at: u64,
    child: Option<&'a str>,
    /// Which edit it was last changed by, counted from the first.
    order: usize,
    edits: Vec<OneEdit<'a>>,
}

/// One edit, and where its lines are.
#[derive(Clone, Copy)]
struct OneEdit<'a> {
    key: &'a Key,
    change: &'a Change,
    /// Which of the change's edits.
    index: usize,
    mark: &'a Mark,
    member: &'a Member,
}

impl OneEdit<'_> {
    fn id(&self) -> String {
        format!("{}/{}", self.change.block, self.index)
    }
}

impl ChangedBySession {
    fn store(&self) -> MutexGuard<'_, Store> {
        lock(&self.store)
    }

    fn backend(&self, id: &BackendId) -> Option<&Arc<dyn AgentBackend>> {
        let mut backends = self.backends.iter();
        backends.find(|backend| backend.id() == id && backend.live_conversations().is_some())
    }

    fn listing(&self, session: u64, wake: &Arc<Notify>) -> Result<Listing, String> {
        let found = family(self.store().connection(), session).map_err(|err| err.to_string())?;
        found.ok_or_else(|| format!("There is no session {session}."))?;
        Ok(Listing {
            session,
            wake: Arc::clone(wake),
            read_at: None,
            family: Family::default(),
            records: HashMap::new(),
            looked: false,
            told: ChangedFiles::default(),
            worktrees: HashMap::new(),
        })
    }

    /// Brings `listing` up to now, as far as it `may` read, and answers what
    /// became of it.
    fn look_at(
        &self,
        listing: &mut Listing,
        mut may: MayRead,
    ) -> Result<Option<ChangedFilesEvent>, String> {
        let mut changed = self.read_family(listing)?;
        let Listing {
            family, records, ..
        } = &mut *listing;
        let mut waits = false;
        let mut unread: HashSet<u64> = HashSet::new();
        for (key, member, running) in family.in_turn() {
            if let Some(record) = records.get_mut(&key) {
                let looked = self.look_at_record(record, &key, member, running, &mut may);
                changed |= looked.changed;
                waits |= looked.waits;
                if record.failed.is_some() {
                    unread.insert(member.session);
                }
            }
        }
        let unread = u32::try_from(unread.len()).unwrap_or(u32::MAX);
        let moved = listing
            .worktrees
            .iter()
            .any(|(folder, was_there)| folder.is_dir() != *was_there);
        let files = if changed || moved || !listing.looked {
            let (files, worktrees) = listing.files(self.home.as_deref());
            listing.worktrees = worktrees;
            Some(files)
        } else {
            None
        };
        listing.looked = true;
        let whole = !waits;
        if waits && may != MayRead::One {
            listing.wake.notify_one();
        }
        let before = &listing.told;
        if files.is_none() && (whole, unread) == (before.whole, before.unread) {
            return Ok(None);
        }
        let now = ChangedFiles {
            files: files.unwrap_or_else(|| before.files.clone()),
            whole,
            unread,
        };
        let event = difference(before, &now);
        listing.told = now;
        Ok(event)
    }

    /// Reads the rows again where the database changed, and what is kept of
    /// each conversation that is new. Whether the list may differ for it.
    fn read_family(&self, listing: &mut Listing) -> Result<bool, String> {
        let said = |err: rusqlite::Error| format!("The sessions could not be read: {err}");
        let store = self.store();
        let conn = store.connection();
        let changes = conn.total_changes();
        if listing.read_at == Some(changes) {
            return Ok(false);
        }
        let family = match family(conn, listing.session).map_err(said)? {
            Some(family) if family != listing.family => family,
            // One that was deleted leaves the list as it was.
            _ => {
                listing.read_at = Some(changes);
                return Ok(false);
            }
        };
        let mut wanted: HashMap<Key, &Member> = HashMap::new();
        for member in &family.members {
            wanted.extend(keys_of(member).map(|(key, _)| (key, member)));
        }
        listing.records.retain(|key, _| wanted.contains_key(key));
        let mut new = Vec::new();
        for (key, member) in wanted {
            if !listing.records.contains_key(&key) {
                let kept = kept(conn, &key).map_err(said)?;
                new.push((key, member.cwd.clone(), kept));
            }
        }
        drop(store);
        listing.read_at = Some(changes);
        for (key, cwd, kept) in new {
            let record = kept.map_or_else(Record::default, |kept| kept.into_record(&cwd));
            listing.records.insert(key, record);
        }
        listing.family = family;
        Ok(true)
    }

    /// Brings one record up to now.
    fn look_at_record(
        &self,
        record: &mut Record,
        key: &Key,
        member: &Member,
        running: bool,
        may: &mut MayRead,
    ) -> Looked {
        if running {
            record.settled = false;
        } else if record.settled {
            return Looked::default();
        }
        let Some(backend) = self.backend(&key.0) else {
            record.settled = !running;
            return Looked::default();
        };
        if running
            && let Some(found) = (self.followed)(member.session, &key.1, record.stamp.as_ref())
        {
            record.tail = None;
            record.failed = None;
            let changed =
                found.is_some_and(|(stamp, changes)| record.set(Some(stamp), changes, &member.cwd));
            self.keep_quiet(record, key);
            return Looked::done(changed);
        }
        // Nothing waits on one that failed: it was looked at.
        let later = match record.failed {
            Some(failed) if (self.now)() < failed.again => return Looked::default(),
            Some(_) => Looked::default(),
            None => Looked::waits(),
        };
        if record.tail.is_none() {
            // It is what it was when it was read, or was looked for and not
            // found: what has ended is recorded no more.
            let same = match &record.stamp {
                Some(stamp) => RecordStamp::of(&stamp.file).as_ref() == Some(stamp),
                None => record.missing && !running,
            };
            if same {
                record.failed = None;
                if running {
                    self.keep_quiet(record, key);
                } else {
                    record.settled = true;
                    self.keep(record, key);
                }
                return Looked::default();
            }
            let _turn = match *may {
                MayRead::Nothing => return later,
                MayRead::OneInTurn => lock(&self.reading),
                MayRead::One => match self.reading.try_lock() {
                    Ok(turn) => turn,
                    Err(TryLockError::Poisoned(turn)) => turn.into_inner(),
                    // The next poll finds it free, or finds it taken again.
                    Err(TryLockError::WouldBlock) => return later,
                },
            };
            *may = MayRead::Nothing;
            if let Some(changed) = self.take_kept(record, key, member) {
                record.settled = !running;
                return Looked::done(changed);
            }
            let tail = Tail::for_changes(Arc::clone(backend), key.1.clone());
            return self.read(
                record.tail.insert(tail).read(),
                record,
                key,
                member,
                running,
            );
        }
        let found = record.tail.as_mut().map(Tail::read);
        found.map_or_else(Looked::default, |found| {
            self.read(found, record, key, member, running)
        })
    }

    /// Takes what the read of `record`'s tail `found`.
    fn read(
        &self,
        found: crate::Result<Found>,
        record: &mut Record,
        key: &Key,
        member: &Member,
        running: bool,
    ) -> Looked {
        let mut changed = false;
        let failed = record.failed.take();
        match found {
            Ok(Found::NoRecord) => {
                // What it said before it went still stands.
                record.missing = true;
                record.kept &= record.stamp.is_none();
                record.stamp = None;
            }
            Ok(_) => {
                let stamp = record.tail.as_ref().and_then(Tail::stamp);
                if let Some(tail) = &record.tail
                    && stamp != record.stamp
                {
                    let changes = tail.changes().to_vec();
                    changed = record.set(stamp, changes, &member.cwd);
                }
            }
            Err(err) => {
                if failed.is_none() {
                    log_line!(
                        "floti host: what session {} changed could not be read: {}",
                        member.session,
                        conversation::without_path(&err)
                    );
                }
                record.failed = Some(Failed::after(failed, (self.now)()));
                record.missing = false;
                // The next try takes its turn, as it may read from the start.
                record.tail = None;
            }
        }
        if running {
            self.keep_quiet(record, key);
        } else {
            record.tail = None;
            if record.failed.is_none() {
                record.settled = true;
                self.keep(record, key);
            }
        }
        Looked::done(changed)
    }

    /// Takes what another look has read of the record and kept since this one
    /// asked for it, where the record is still that. Whether the list may
    /// differ for it, or `None` where nothing was taken.
    fn take_kept(&self, record: &mut Record, key: &Key, member: &Member) -> Option<bool> {
        let kept = kept(self.store().connection(), key).ok()??;
        let stamp = kept.stamp.as_ref()?;
        if record.stamp.as_ref() == Some(stamp)
            || RecordStamp::of(&stamp.file).as_ref() != kept.stamp.as_ref()
        {
            return None;
        }
        let changes = serde_json::from_str(&kept.edits).ok()?;
        let changed = record.set(kept.stamp, changes, &member.cwd);
        record.kept = true;
        record.failed = None;
        Some(changed)
    }

    /// Keeps what a running session changed once it has changed nothing for a
    /// while.
    fn keep_quiet(&self, record: &mut Record, key: &Key) {
        record.quiet = record.quiet.saturating_add(1);
        if record.quiet >= QUIET_LOOKS && record.stamp.is_some() {
            self.keep(record, key);
        }
    }

    fn keep(&self, record: &mut Record, key: &Key) {
        if record.kept {
            return;
        }
        // One that cannot be kept is read again after a restart.
        record.kept = true;
        let Ok(edits) = serde_json::to_string(&record.changes) else {
            return;
        };
        if let Err(err) = keep(
            self.store().connection(),
            key,
            record.stamp.as_ref(),
            &edits,
        ) {
            log_line!("floti host: what a session changed could not be kept: {err}");
        }
    }

    /// The edits `request` asks for, of the sessions `listing` holds.
    fn page(listing: &Listing, request: &FileEditsRequest) -> Asked {
        let asked = Place::of(&request.path, Path::new(""));
        match listing.fold().get(asked.key.as_str()) {
            Some(file) => Asked::Listed(Self::page_of(file, request)),
            None => Asked::NotListed {
                whole: listing.told.whole,
                unread: listing.told.unread,
            },
        }
    }

    fn page_of(file: &Folded<'_>, request: &FileEditsRequest) -> Result<Wanted, String> {
        let mut edits = file.edits.iter().rev();
        if let Some(before) = &request.before {
            edits
                .find(|edit| edit.id() == *before)
                .ok_or("These changes are not the latest any more. Open them again.")?;
        }
        let limit = usize::try_from(request.limit).unwrap_or(usize::MAX);
        let page: Vec<OneEdit<'_>> = edits
            .by_ref()
            .take(limit.clamp(1, FILE_EDITS))
            .copied()
            .collect();
        let earlier = edits.next().and_then(|_| page.last()).map(OneEdit::id);
        Ok(Wanted {
            edits: page
                .into_iter()
                .map(|edit| WantedEdit {
                    key: edit.key.clone(),
                    block: edit.change.block.clone(),
                    index: edit.index,
                    id: edit.id(),
                    at: edit.change.at,
                    session: edit.member.name.clone(),
                    path: edit.mark.from.path.display().to_string(),
                    moved_to: (edit.mark.to.as_ref()).map(|to| to.path.display().to_string()),
                })
                .collect(),
            earlier,
        })
    }

    /// Reads the lines of the `wanted` edits, each record once.
    fn with_lines(&self, wanted: Wanted) -> Result<FileEditsPage, String> {
        let mut by_record: HashMap<&Key, HashSet<String>> = HashMap::new();
        for edit in &wanted.edits {
            let blocks = by_record.entry(&edit.key).or_default();
            blocks.insert(edit.block.clone());
        }
        let mut read = HashMap::new();
        for (key, blocks) in by_record {
            let Some(backend) = self.backend(&key.0) else {
                continue;
            };
            let found = conversation::edits_in(backend, &key.1, &blocks)
                .map_err(|err| conversation::without_path(&err))?;
            read.insert(key, found);
        }
        let mut lost = 0;
        let mut edits = Vec::new();
        for edit in &wanted.edits {
            let recorded = read
                .get(&edit.key)
                .and_then(|blocks| blocks.get(&edit.block)?.get(edit.index));
            let Some(recorded) = recorded else {
                lost += 1;
                continue;
            };
            let mut recorded = recorded.clone();
            recorded.path.clone_from(&edit.path);
            recorded.moved_to.clone_from(&edit.moved_to);
            edits.push(RecordedEdit {
                id: edit.id.clone(),
                at: edit.at,
                session: edit.session.clone(),
                edit: recorded,
            });
        }
        Ok(FileEditsPage {
            edits,
            earlier: wanted.earlier,
            lost,
        })
    }

    /// The edits `request` asks for. `followed` finds them where the session's
    /// changes are followed. Where they are not, its records are read; where
    /// they are and the file is not listed yet, those are read that may hold
    /// it, beside the list and not in its followers' way. Call it from a
    /// blocking thread.
    ///
    /// # Errors
    ///
    /// A sentence when there is no such session, its family changed no such
    /// file or not the edit before the page, or a record cannot be read.
    pub(super) fn edits(
        &self,
        request: &FileEditsRequest,
        followed: impl FnOnce(&dyn Fn(&Listing) -> Asked) -> Option<Asked>,
    ) -> Result<FileEditsPage, String> {
        let page = |listing: &Listing| Self::page(listing, request);
        let followed = followed(&page);
        let is_followed = followed.is_some();
        let asked = match followed {
            None | Some(Asked::NotListed { whole: false, .. }) => {
                let mut listing = self.listing(request.host_session_id, &Arc::default())?;
                // A client that follows the list asks again as it grows.
                let is_found =
                    |listing: &Listing| is_followed && matches!(page(listing), Asked::Listed(_));
                while !listing.told.whole && !is_found(&listing) {
                    self.look_at(&mut listing, MayRead::OneInTurn)?;
                }
                page(&listing)
            }
            Some(asked) => asked,
        };
        match asked {
            Asked::Listed(wanted) => self.with_lines(wanted?),
            Asked::NotListed { unread: 0, .. } => {
                Err("This session has not changed this file.".to_owned())
            }
            Asked::NotListed { unread: 1, .. } => Err("1 session couldn’t be read.".to_owned()),
            Asked::NotListed { unread, .. } => Err(format!("{unread} sessions couldn’t be read.")),
        }
    }
}

/// What became of one record at a look.
#[derive(Default)]
struct Looked {
    changed: bool,
    /// It is to be read at a later look.
    waits: bool,
}

impl Looked {
    fn done(changed: bool) -> Self {
        Self {
            changed,
            waits: false,
        }
    }

    fn waits() -> Self {
        Self {
            changed: false,
            waits: true,
        }
    }
}

/// The edits an answer is to hold, without their lines.
pub(super) struct Wanted {
    edits: Vec<WantedEdit>,
    earlier: Option<String>,
}

struct WantedEdit {
    key: Key,
    block: String,
    index: usize,
    id: String,
    at: u64,
    session: String,
    path: String,
    moved_to: Option<String>,
}

/// What [`ChangedBySession::page`] answered.
pub(super) enum Asked {
    Listed(Result<Wanted, String>),
    /// The file is not in the list, as it was told.
    NotListed {
        whole: bool,
        unread: u32,
    },
}

impl Record {
    /// Takes what was read. Whether other files, or other counts, came of it.
    fn set(&mut self, stamp: Option<RecordStamp>, changes: Vec<Change>, cwd: &Path) -> bool {
        self.missing = false;
        if self.stamp != stamp {
            self.stamp = stamp;
            self.kept = false;
            self.quiet = 0;
        }
        if self.changes == changes {
            return false;
        }
        self.marks = placed(&changes, cwd);
        self.changes = changes;
        true
    }
}

impl Listing {
    /// Each file the family's edits changed, by its place's key, as all of
    /// them left it.
    fn fold(&self) -> HashMap<&str, Folded<'_>> {
        let mut all: Vec<(u64, OneEdit<'_>)> = Vec::new();
        // A fork's record begins with its parent's: one call counts once.
        let mut seen: HashSet<&str> = HashSet::new();
        let mut read: HashSet<Key> = HashSet::new();
        for member in &self.family.members {
            for (key, _) in keys_of(member) {
                let Some((key, record)) = self.records.get_key_value(&key) else {
                    continue;
                };
                if !read.insert(key.clone()) {
                    continue;
                }
                for (change, marks) in record.changes.iter().zip(&record.marks) {
                    if !seen.insert(&change.block) {
                        continue;
                    }
                    all.extend(marks.iter().enumerate().map(|(index, mark)| {
                        let edit = OneEdit {
                            key,
                            change,
                            index,
                            mark,
                            member,
                        };
                        (change.at, edit)
                    }));
                }
            }
        }
        // Those of one time stay in their record's order.
        all.sort_by_key(|(at, _)| *at);
        let mut files: HashMap<&str, Folded<'_>> = HashMap::new();
        for (order, (at, edit)) in all.into_iter().enumerate() {
            let Touched {
                change,
                added,
                removed,
                ..
            } = &edit.change.edits[edit.index];
            let held = files.remove(edit.mark.from.key.as_str());
            let is_made = (held.as_ref()).map_or(*change == EditChange::Added, |file| file.is_made);
            if *change == EditChange::Deleted && is_made {
                continue;
            }
            let place = edit.mark.to.as_ref().unwrap_or(&edit.mark.from);
            let (mut lines, mut child, mut edits) = ((0, 0), None, Vec::new());
            if let Some(held) = held {
                (lines, child, edits) = ((held.added, held.removed), held.child, held.edits);
            }
            if edit.member.is_below {
                child = Some(edit.member.name.as_str());
            }
            edits.push(edit);
            files.insert(
                &place.key,
                Folded {
                    place,
                    added: lines.0.saturating_add(*added),
                    removed: lines.1.saturating_add(*removed),
                    deleted: *change == EditChange::Deleted,
                    is_made,
                    at,
                    child,
                    order,
                    edits,
                },
            );
        }
        files
    }

    /// The files as a client is told them, the latest changed first, and the
    /// worktrees they were changed in last with whether each is there.
    fn files(&self, home: Option<&Path>) -> (Vec<ChangedFile>, HashMap<PathBuf, bool>) {
        let mut folded: Vec<Folded<'_>> = self.fold().into_values().collect();
        folded.sort_by_key(|file| std::cmp::Reverse(file.order));
        let mut worktrees: HashMap<PathBuf, bool> = HashMap::new();
        let files = folded
            .into_iter()
            .map(|file| {
                let there = file.place.in_worktree.as_ref().filter(|(folder, _)| {
                    *worktrees
                        .entry(folder.clone())
                        .or_insert_with(|| folder.is_dir())
                });
                ChangedFile {
                    path: file.place.path.display().to_string(),
                    name: name_of(&file.place.path, &self.family.project, home),
                    file: there
                        .filter(|_| !file.deleted)
                        .map(|(_, path)| path.display().to_string()),
                    added: file.added,
                    removed: file.removed,
                    deleted: file.deleted,
                    at: file.at,
                    child: file.child.map(str::to_owned),
                }
            })
            .collect();
        (files, worktrees)
    }
}

impl Place {
    /// Where `path` is, which an agent in `cwd` named.
    fn of(path: &str, cwd: &Path) -> Self {
        let there = normalize(&cwd.join(path));
        let (path, in_worktree) = match in_repository(&there) {
            Some((path, worktree)) => (path, Some((worktree, there))),
            None => (there, None),
        };
        Self {
            key: key_of(&path),
            path,
            in_worktree,
        }
    }
}

/// `path`, the same for every way one file is written.
fn key_of(path: &Path) -> String {
    let text = path.to_string_lossy();
    if on_windows(path) {
        comparable(&text)
    } else {
        text.into_owned()
    }
}

/// Whether `path` is one of Windows, which takes capitals for small letters.
fn on_windows(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(_)))
}

/// The places of the files each of `changes` changed, made by an agent in
/// `cwd`.
fn placed(changes: &[Change], cwd: &Path) -> Vec<Vec<Mark>> {
    let mut places: HashMap<&str, Arc<Place>> = HashMap::new();
    let mut place = |path| {
        let place = places.entry(path);
        Arc::clone(place.or_insert_with(|| Arc::new(Place::of(path, cwd))))
    };
    changes
        .iter()
        .map(|change| {
            let edits = change.edits.iter();
            edits
                .map(|edit| Mark {
                    from: place(edit.path.as_str()),
                    to: edit.moved_to.as_deref().map(&mut place),
                })
                .collect()
        })
        .collect()
}

/// `path` as it is shown: from the project's folder on, from `~` on, or whole.
fn name_of(path: &Path, project: &Path, home: Option<&Path>) -> String {
    below(project, path)
        .or_else(|| below(home?, path).map(|rest| format!("~/{rest}")))
        .unwrap_or_else(|| path.display().to_string())
}

/// `path` from `folder` on, or `None` where it is not under it.
fn below(folder: &Path, path: &Path) -> Option<String> {
    let folds = on_windows(path);
    let mut parts = path.components();
    for name in folder.components() {
        let (one, other) = (name.as_os_str(), parts.next()?.as_os_str());
        let same = if folds {
            one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase()
        } else {
            one == other
        };
        if !same {
            return None;
        }
    }
    let rest: Vec<_> = parts
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    (!rest.is_empty()).then(|| rest.join("/"))
}

/// What leads from `before` to `now`, or `None` where they are the same.
fn difference(before: &ChangedFiles, now: &ChangedFiles) -> Option<ChangedFilesEvent> {
    let held: HashMap<&str, &ChangedFile> = before
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let there: HashSet<&str> = now.files.iter().map(|file| file.path.as_str()).collect();
    let event = ChangedFilesEvent {
        files: now
            .files
            .iter()
            .filter(|file| held.get(file.path.as_str()) != Some(file))
            .cloned()
            .collect(),
        gone: before
            .files
            .iter()
            .filter(|file| !there.contains(file.path.as_str()))
            .map(|file| file.path.clone())
            .collect(),
        whole: now.whole,
        unread: now.unread,
    };
    let same = event.files.is_empty()
        && event.gone.is_empty()
        && (before.whole, before.unread) == (now.whole, now.unread);
    (!same).then_some(event)
}

/// The conversations `member` was in, each with whether it is in it now and
/// runs.
fn keys_of(member: &Member) -> impl Iterator<Item = (Key, bool)> + '_ {
    let last = member.conversations.len().saturating_sub(1);
    let conversations = member.conversations.iter().enumerate();
    conversations.map(move |(n, conversation)| {
        let key = (member.backend.clone(), conversation.clone());
        (key, member.running && n == last)
    })
}

/// The rows [`family`] reads, up to which of them.
fn members_where(which: &str) -> String {
    format!(
        "SELECT id, backend, claude_session_id, last_claude_session_id, cwd, {NAME_SHOWN}, \
         status = 'running', project_path FROM sessions WHERE {which} ORDER BY id"
    )
}

/// Session `session` in every run it had, and every session below it, or
/// `None` where there is no such session. A command an agent started changes
/// nothing by a record, and is not among them.
fn family(conn: &Connection, session: u64) -> rusqlite::Result<Option<Family>> {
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

/// What the database holds of a record.
struct Kept {
    stamp: Option<RecordStamp>,
    edits: String,
}

impl Kept {
    fn into_record(self, cwd: &Path) -> Record {
        let Ok(changes) = serde_json::from_str::<Vec<Change>>(&self.edits) else {
            return Record::default();
        };
        Record {
            missing: self.stamp.is_none(),
            stamp: self.stamp,
            marks: placed(&changes, cwd),
            changes,
            kept: true,
            ..Record::default()
        }
    }
}

fn kept(conn: &Connection, (backend, conversation): &Key) -> rusqlite::Result<Option<Kept>> {
    conn.prepare_cached(
        "SELECT record, length, modified, edits FROM session_changes \
         WHERE backend = ?1 AND conversation = ?2 AND format = ?3",
    )?
    .query_row(params![backend.as_str(), conversation, FORMAT], |row| {
        let file: Option<String> = row.get(0)?;
        let len: i64 = row.get(1)?;
        let modified: Option<i64> = row.get(2)?;
        Ok(Kept {
            stamp: file.map(|file| RecordStamp {
                file: file.into(),
                len: len.unsigned_abs(),
                modified: modified
                    .map(|nanos| UNIX_EPOCH + Duration::from_nanos(nanos.unsigned_abs())),
            }),
            edits: row.get(3)?,
        })
    })
    .optional()
}

fn keep(
    conn: &Connection,
    (backend, conversation): &Key,
    stamp: Option<&RecordStamp>,
    edits: &str,
) -> rusqlite::Result<()> {
    let nanos = |time: SystemTime| {
        let since = time.duration_since(UNIX_EPOCH).ok()?;
        i64::try_from(since.as_nanos()).ok()
    };
    conn.execute(
        "INSERT OR REPLACE INTO session_changes \
         (backend, conversation, format, record, length, modified, edits) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            backend.as_str(),
            conversation,
            FORMAT,
            stamp.map(|stamp| stamp.file.to_string_lossy()),
            stamp.map_or(0, |stamp| i64::try_from(stamp.len).unwrap_or(i64::MAX)),
            stamp.and_then(|stamp| stamp.modified).and_then(nanos),
            edits,
        ],
    )?;
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The changed files of each session followed.
pub(super) struct ChangedFilesOf(pub Arc<ChangedBySession>);

impl Followed for ChangedFilesOf {
    type Channel = SessionChangedFiles;
    type Topic = Listing;

    fn open(&self, session: u64, wake: &Arc<Notify>) -> Result<Listing, String> {
        self.0.listing(session, wake)
    }

    fn look(&self, topic: &mut Listing) -> Result<Vec<ChangedFilesEvent>, String> {
        // The first answers a subscription, with what is there already.
        let may = if topic.looked {
            MayRead::One
        } else {
            MayRead::Nothing
        };
        self.0
            .look_at(topic, may)
            .map(|event| event.into_iter().collect())
    }

    fn snapshot(&self, topic: &Listing) -> ChangedFiles {
        topic.told.clone()
    }
}

#[cfg(test)]
mod tests;
