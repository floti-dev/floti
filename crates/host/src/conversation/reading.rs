//! The one reading of a conversation that everything in the host shares.
//!
//! [`Readings`] holds them. Whoever follows a conversation has a [`Tail`] on
//! its [`Reading`], which reads the record on for all of them and tells each
//! what is new to it.
//!
//! **The latest first.** [`Tail::read_latest`] reads a long record from a place
//! near its end, so its blocks are there at once, whatever its length. What
//! only the whole record says (what came before, what runs in the background,
//! every change and picture) is not told from that, and is read by whoever asks
//! for it with [`Tail::read`], or beside it with [`Tail::read_the_rest`]. That
//! reading then takes the place of the first, and is told as one that began
//! afresh.
//!
//! **Kept for a while.** A conversation a client followed is kept for
//! [`KEPT_FOR`] after the last one left, as long as those kept are few and
//! small ([`MOST_KEPT`], [`MOST_KEPT_BYTES`]).

use std::collections::{HashMap, VecDeque};
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::{
    CONVERSATION_BLOCKS, ConversationBlock, EarlierWork, ModelUse,
};
use tokio::sync::Notify;

use super::places::{Back, Places, Sizes, Start};
use super::watch::Watched;
use super::{
    Change, MESSAGE_BYTES, RecordStamp, Window, changes, encoding_of, last_written, mark_before,
    source, weight, without_path,
};
use crate::agent::AgentBackend;
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::{
    Background, BlockChange, LaunchedWith, LineAt, LiveConversations, RecordReader,
};
use crate::agent::pictures::PictureAt;
use crate::{Error, Result};

/// How long the files found for a conversation, or that there are none, stand
/// before the agent's folders are searched again unasked. A search lists
/// every one of them.
pub(super) const SEARCH_EVERY: Duration = Duration::from_secs(30);

/// How long a conversation is kept once nobody follows it.
const KEPT_FOR: Duration = Duration::from_secs(10 * 60);

/// The most conversations kept that nobody follows, and the most memory they
/// take, about.
const MOST_KEPT: usize = 8;
const MOST_KEPT_BYTES: usize = 64 * 1024 * 1024;

/// How often what is kept is looked through.
const SWEEP_EVERY: Duration = Duration::from_secs(60);

/// How long a whole record that could not be read beside its end is left alone.
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// What a read of a tail found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The agent has no record of the conversation.
    NoRecord,
    /// Nothing the conversation did not have at the last read.
    Same,
    /// `new` blocks, in order, and blocks from before them that `changed`.
    /// A new block that changed in the same read is given as it is now.
    More {
        new: Vec<ConversationBlock>,
        changed: Vec<ConversationBlock>,
    },
    /// The record was read from its start or from near its end, for the first
    /// time or again: what was given before does not lead to what is there now.
    Afresh,
}

/// How far into a record a reading is.
pub(super) struct Place {
    pub file: PathBuf,
    /// Where the reading began: not at the start, where only the end was read.
    began: LineAt,
    /// The line after the last one read.
    next: LineAt,
    /// The bytes just before it, as they were read.
    mark: Vec<u8>,
    /// The file's length and time when it was read to its end.
    stamp: Option<(u64, Option<SystemTime>)>,
    reader: Box<dyn RecordReader>,
    pub window: Window,
    /// Where the pictures of each block that has any are, by its id.
    pub pictures: HashMap<String, Vec<PictureAt>>,
    /// What its calls changed in files.
    pub changes: changes::Changes,
    pub places: Places,
}

/// What a read added to a [`Place`].
#[derive(Default)]
struct Added {
    new: Vec<ConversationBlock>,
    changed: Vec<ConversationBlock>,
}

/// What a read of a [`Place`] came to.
enum ReadOn {
    Same,
    More(Added),
    /// The record is another one now, or went another way.
    Left,
}

impl Place {
    fn beginning(file: PathBuf, start: Start, sizes: Sizes) -> Self {
        let mut window = Window::new(CONVERSATION_BLOCKS);
        window.has_earlier = start.at.start > 0;
        Self {
            file,
            began: start.at,
            next: start.at,
            mark: Vec::new(),
            stamp: None,
            reader: start.reader,
            window,
            pictures: HashMap::new(),
            changes: changes::Changes::default(),
            places: Places::new(sizes.places_every),
        }
    }

    /// Whether it was read from the record's start.
    pub fn is_whole(&self) -> bool {
        self.began.start == 0
    }

    /// The record as it was when it was read last.
    fn stamp(&self) -> Option<RecordStamp> {
        let (len, modified) = self.stamp?;
        Some(RecordStamp {
            file: self.file.clone(),
            len,
            modified,
        })
    }

    /// Reads what the record has now that it did not at the last read.
    fn read_on(&mut self) -> io::Result<ReadOn> {
        let meta = std::fs::metadata(&self.file)?;
        let stamp = Some((meta.len(), meta.modified().ok()));
        let is_first = self.stamp.is_none();
        if stamp == self.stamp {
            return Ok(ReadOn::Same);
        }
        if !is_first && !self.continues(meta.len())? {
            return Ok(ReadOn::Left);
        }
        let encoding = encoding_of(&self.file);
        let mut added = Added::default();
        let mut made = Vec::new();
        let Self {
            file,
            next,
            reader,
            window,
            pictures,
            changes,
            places,
            ..
        } = self;
        let read = lines::for_each_line_from(file, encoding, *next, |at, line| {
            // A compressed record is only read from its start.
            if encoding == Encoding::Plain {
                places.pass(at, reader.as_ref());
            }
            reader.line(at, line, &mut made);
            for change in made.drain(..) {
                places.take(&change);
                match change {
                    BlockChange::New(block) => {
                        changes.take(&block);
                        if !is_first {
                            added.new.push(block.clone());
                        }
                        window.push(block);
                    }
                    BlockChange::Changed(block) => {
                        changes.take(&block);
                        window.change(&block);
                        if !is_first {
                            added.change(block);
                        }
                    }
                    BlockChange::Pictured { id, at } => {
                        pictures.insert(id, at);
                    }
                }
            }
            if reader.branched() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        if self.reader.branched() {
            return Ok(ReadOn::Left);
        }
        self.next.start += read.bytes;
        self.next.number += read.lines;
        self.mark = mark_before(&self.file, self.next.start)?;
        self.stamp = stamp;
        Ok(if added.new.is_empty() && added.changed.is_empty() {
            ReadOn::Same
        } else {
            ReadOn::More(added)
        })
    }

    /// Whether the file, `len` bytes long now, is the one read with nothing but
    /// more after it.
    fn continues(&self, len: u64) -> io::Result<bool> {
        Ok(encoding_of(&self.file) == Encoding::Plain
            && len >= self.next.start
            && mark_before(&self.file, self.next.start)? == self.mark)
    }

    /// About how much memory it takes.
    fn bytes(&self) -> usize {
        const EACH: usize = 128;
        self.window.bytes()
            + self.places.bytes()
            + self.reader.bytes()
            + EACH * self.pictures.len()
            + 2 * EACH * self.changes.all().len()
    }
}

impl Added {
    /// Puts `block` in the place of the new one with its id, or among those
    /// that changed.
    fn change(&mut self, block: ConversationBlock) {
        let mut given = self.new.iter_mut().rev().chain(&mut self.changed);
        match given.find(|given| given.id == block.id) {
            Some(given) => *given = block,
            None => self.changed.push(block),
        }
    }
}

/// What one tail has not been told yet.
struct News {
    /// What it was told does not lead to what is there now.
    afresh: bool,
    added: Added,
    bytes: usize,
}

impl News {
    fn take_in(&mut self, added: &Added) {
        if self.afresh {
            return;
        }
        let bytes: usize = added.new.iter().chain(&added.changed).map(weight).sum();
        self.bytes += bytes;
        // A tail nobody reads is not to hold all that came since.
        if self.bytes > MESSAGE_BYTES {
            self.start_over();
            return;
        }
        for block in &added.changed {
            self.added.change(block.clone());
        }
        self.added.new.extend(added.new.iter().cloned());
    }

    fn start_over(&mut self) {
        *self = Self {
            afresh: true,
            added: Added::default(),
            bytes: 0,
        };
    }

    fn told(&mut self) -> Found {
        let news = std::mem::replace(
            self,
            Self {
                afresh: false,
                added: Added::default(),
                bytes: 0,
            },
        );
        let Added { new, changed } = news.added;
        if news.afresh {
            Found::Afresh
        } else if new.is_empty() && changed.is_empty() {
            Found::Same
        } else {
            Found::More { new, changed }
        }
    }
}

/// The last search of an agent's folders for a conversation's files.
struct Search {
    at: Instant,
    /// Whether the folder they are under was there. Where it was not, a
    /// search costs one look at it.
    rooted: bool,
    /// Why it could not tell, where it could not.
    failed: Option<String>,
}

/// One conversation's record, read once for everybody.
pub(super) struct Reading {
    backend: Arc<dyn AgentBackend>,
    conversation_id: String,
    sizes: Sizes,
    state: Mutex<State>,
    /// The record has been read from its start, or could not be.
    settled: Condvar,
}

#[derive(Default)]
struct State {
    /// The files it was in at the last search.
    copies: Vec<PathBuf>,
    search: Option<Search>,
    place: Option<Place>,
    /// Somebody reads the record from its start now.
    underway: bool,
    /// When reading the rest beside the end was begun, and then when it failed,
    /// if it did.
    failed: Option<Instant>,
    followers: Vec<Weak<Mutex<News>>>,
}

impl State {
    /// What was read does not stand any more.
    fn let_go(&mut self) {
        self.place = None;
        self.start_over();
    }

    fn start_over(&mut self) {
        self.tell(News::start_over);
    }

    fn tell(&mut self, tell: impl Fn(&mut News)) {
        self.followers.retain(|follower| {
            let Some(news) = follower.upgrade() else {
                return false;
            };
            tell(&mut lock(&news));
            true
        });
    }

    /// Brings [`copies`](Self::copies) up to `now`, searching only where the
    /// last search does not stand any more.
    fn find_copies(
        &mut self,
        source: &dyn LiveConversations,
        conversation_id: &str,
        now: Instant,
    ) -> Result<()> {
        let known = self.copies.len();
        self.copies.retain(|file| file.is_file());
        let stands = self.search.as_ref().is_some_and(|search| {
            search.rooted && now.saturating_duration_since(search.at) < SEARCH_EVERY
        });
        // One that went was moved or compressed, or is gone.
        if !stands || self.copies.len() < known {
            let rooted = source.root().is_dir();
            let found = source.records(conversation_id);
            self.search = Some(Search {
                at: now,
                rooted,
                failed: found.as_ref().err().map(without_path),
            });
            match found {
                Ok(files) => self.copies = files,
                // The files known are still there to read.
                Err(_) if !self.copies.is_empty() => {}
                Err(err) => return Err(err),
            }
        }
        match &self.search {
            Some(Search {
                failed: Some(why), ..
            }) if self.copies.is_empty() => Err(Error::Refused(why.clone())),
            _ => Ok(()),
        }
    }
}

/// Says that the record is not read from its start any more, however that
/// ended.
struct Underway<'a>(&'a Reading);

impl Drop for Underway<'_> {
    fn drop(&mut self) {
        lock(&self.0.state).underway = false;
        self.0.settled.notify_all();
    }
}

impl Reading {
    /// Reads on, the `whole` record or at least its end. Whether there is a
    /// record.
    fn read(&self, whole: bool, now: Instant) -> Result<bool> {
        let source = source(&self.backend)?;
        let mut state = lock(&self.state);
        loop {
            if let Err(err) = state.find_copies(source, &self.conversation_id, now) {
                state.let_go();
                return Err(err);
            }
            let reading = state.place.as_ref().map(|place| place.file.clone());
            let file = last_written(&state.copies, reading.as_deref()).map(Path::to_path_buf);
            let Some(file) = file else {
                state.let_go();
                return Ok(false);
            };
            if reading.is_some_and(|reading| reading != file) {
                state.let_go();
            }
            let failed = |err: io::Error| Error::path("read", &file, err);
            if let Some(place) = &mut state.place {
                let is_enough = !whole || place.is_whole();
                match place.read_on() {
                    Ok(ReadOn::Same) => {}
                    Ok(ReadOn::More(added)) => state.tell(|news| news.take_in(&added)),
                    Ok(ReadOn::Left) => {
                        state.let_go();
                        continue;
                    }
                    Err(err) => {
                        state.let_go();
                        return Err(failed(err));
                    }
                }
                if is_enough {
                    return Ok(true);
                }
            } else if !whole && let Some(place) = self.end_place(source, &file).map_err(failed)? {
                state.place = Some(place);
                state.start_over();
                return Ok(true);
            }
            if state.underway {
                state = (self.settled)
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            state.underway = true;
            drop(state);
            {
                // Those that wait find the place there once this is dropped.
                let _underway = Underway(self);
                let place = self.whole_place(source, &file).map_err(failed)?;
                let mut state = lock(&self.state);
                state.place = Some(place);
                state.start_over();
            }
            // What was added meanwhile is read next.
            state = lock(&self.state);
        }
    }

    fn whole_place(&self, source: &dyn LiveConversations, file: &Path) -> io::Result<Place> {
        loop {
            let start = Start {
                at: LineAt::default(),
                reader: source.reader(&self.conversation_id, file),
            };
            let mut place = Place::beginning(file.to_path_buf(), start, self.sizes);
            // A new reader begins with the way the conversation takes now.
            if !matches!(place.read_on()?, ReadOn::Left) {
                return Ok(place);
            }
        }
    }

    /// The latest blocks of a long record, read from near its end, or `None`
    /// where it is to be read from its start.
    fn end_place(&self, source: &dyn LiveConversations, file: &Path) -> io::Result<Option<Place>> {
        let mut back = Back::new(source, &self.conversation_id, file, self.sizes)?;
        while let Some(start) = back.next_start()? {
            if start.at.start == 0 {
                break;
            }
            let mut place = Place::beginning(file.to_path_buf(), start, self.sizes);
            if matches!(place.read_on()?, ReadOn::Left) {
                break;
            }
            if place.window.gone >= self.sizes.spare {
                return Ok(Some(place));
            }
        }
        Ok(None)
    }

    /// Runs `of` on the whole record as it is now, where that was read already.
    pub(super) fn with_whole<R>(&self, of: impl FnOnce(&Place) -> R) -> Option<R> {
        let is_whole = |state: &State| state.place.as_ref().is_some_and(Place::is_whole);
        if !is_whole(&lock(&self.state)) || !self.read(false, Instant::now()).ok()? {
            return None;
        }
        let state = lock(&self.state);
        state
            .place
            .as_ref()
            .filter(|place| place.is_whole())
            .map(of)
    }

    /// Runs `of` on what was read at the last read.
    pub(super) fn with<R>(&self, of: impl FnOnce(&Place) -> R) -> Option<R> {
        lock(&self.state).place.as_ref().map(of)
    }

    /// Reads the rest of a record of which only the end was read, on a thread
    /// of its own, and notifies `wake` once it is there.
    fn read_the_rest(self: &Arc<Self>, wake: &Arc<Notify>) {
        let mut state = lock(&self.state);
        let now = Instant::now();
        let waits = (state.failed).is_some_and(|at| now.duration_since(at) < TRY_AGAIN_AFTER);
        let is_whole = state.place.as_ref().is_none_or(Place::is_whole);
        if is_whole || state.underway || waits {
            return;
        }
        // So that it is begun once.
        state.failed = Some(now);
        drop(state);
        let (reading, wake) = (Arc::clone(self), Arc::clone(wake));
        let begun = std::thread::Builder::new()
            .name("conversation".to_owned())
            .spawn(move || {
                let read = reading.read(true, Instant::now());
                lock(&reading.state).failed = read.is_err().then(Instant::now);
                wake.notify_one();
            });
        if let Err(err) = begun {
            log_line!("floti host: a conversation could not be read whole: {err}");
        }
    }
}

/// The latest of a conversation.
#[derive(Debug, Default, PartialEq)]
pub struct Latest {
    pub blocks: Vec<ConversationBlock>,
    /// Whether there are any before them.
    pub has_earlier: bool,
    /// What those before them came to, where there are any and the whole
    /// record was read.
    pub before: Option<EarlierWork>,
}

/// One conversation, followed.
pub struct Tail {
    reading: Arc<Reading>,
    /// What came since its last read, for one that wants to know.
    news: Option<Arc<Mutex<News>>>,
}

impl Tail {
    pub fn conversation_id(&self) -> &str {
        &self.reading.conversation_id
    }

    /// What to watch for the next change: the record it reads, or while it
    /// has none the folder one would appear under, once that is there.
    pub fn watched(&self) -> Option<Watched> {
        if let Some(file) = self.reading.with(|place| place.file.clone()) {
            return Some(Watched::Record(file));
        }
        let root = source(&self.reading.backend).ok()?.root();
        root.is_dir().then(|| Watched::Under {
            root,
            id: self.conversation_id().to_lowercase(),
        })
    }

    /// The next read searches the agent's folders for the record.
    pub fn look_again(&mut self) {
        lock(&self.reading.state).search = None;
    }

    /// The latest of it. Where that has blocks this tail was not told yet, the
    /// next read tells it to start over, so that nobody has one twice.
    pub fn latest(&self) -> Latest {
        let latest = |place: &Place| {
            if let Some(news) = &self.news {
                let mut news = lock(news);
                if news.bytes > 0 {
                    news.start_over();
                }
            }
            let window = &place.window;
            let tells = window.has_earlier && place.is_whole();
            Latest {
                blocks: window.blocks.iter().cloned().collect(),
                has_earlier: window.has_earlier,
                before: tells.then(|| window.before.clone()),
            }
        };
        self.reading.with(latest).unwrap_or_default()
    }

    /// Whether the record was read from its start. Until then
    /// [`changes`](Self::changes), [`background`](Self::background) and
    /// [`picture`](Self::picture) do not tell of all of it.
    pub fn is_whole(&self) -> bool {
        self.reading.with(Place::is_whole).unwrap_or(true)
    }

    /// What the conversation changed in files, and the record that says so.
    /// `None` unless the whole record was read, and the inner one where it is
    /// the record as it was at `held`. All of it is of one moment: who else
    /// follows the conversation may read it on, or anew, at any time.
    pub fn changes(
        &self,
        held: Option<&RecordStamp>,
    ) -> Option<Option<(RecordStamp, Vec<Change>)>> {
        self.reading.with(|place| {
            let stamp = place.stamp().filter(|_| place.is_whole())?;
            Some((Some(&stamp) != held).then(|| (stamp, place.changes.all().to_vec())))
        })?
    }

    /// The record as it was when it was read last.
    pub fn stamp(&self) -> Option<RecordStamp> {
        self.reading.with(Place::stamp)?
    }

    /// What the record says runs in the background. `None` unless the whole
    /// record was read, and the inner one where it does not say.
    pub fn background(&self) -> Option<Option<Vec<Background>>> {
        self.reading
            .with(|place| place.is_whole().then(|| place.reader.background()))?
    }

    /// The model the record says the conversation is on and how full its
    /// context is, as far as it was read.
    pub fn using(&self) -> ModelUse {
        let using = self.reading.with(|place| place.reader.using());
        using.unwrap_or_default()
    }

    /// [`using`](Self::using) with the size the agent counts the context
    /// against in the session `launched`.
    pub fn counted(&self, launched: &LaunchedWith) -> ModelUse {
        let told = |place: &Place| {
            let version = place.reader.version().map(str::to_owned);
            (place.reader.using(), version)
        };
        let Some((using, version)) = self.reading.with(told) else {
            return ModelUse::default();
        };
        match self.reading.backend.live_conversations() {
            Some(source) => source.counted(using, version.as_deref(), launched),
            None => using,
        }
    }

    /// The size and time of the file beside the record that
    /// [`counted`](Self::counted) reads in the session `launched`: another
    /// one is to be counted again.
    pub fn counted_stamp(&self, launched: &LaunchedWith) -> Option<(u64, Option<SystemTime>)> {
        let source = self.reading.backend.live_conversations()?;
        let meta = std::fs::metadata(source.counted_from(launched)?).ok()?;
        Some((meta.len(), meta.modified().ok()))
    }

    /// Where picture `index` of block `block` is, and the record it is in or
    /// named by, as far as the record was read.
    pub fn picture(&self, block: &str, index: usize) -> Option<(PathBuf, PictureAt)> {
        self.reading.with(|place| {
            let at = place.pictures.get(block)?.get(index)?;
            Some((place.file.clone(), at.clone()))
        })?
    }

    /// Reads what the record has now that it did not at the last read, the
    /// whole of it where that was not read yet.
    ///
    /// # Errors
    ///
    /// When the record cannot be found out or read. The next read starts
    /// afresh.
    pub fn read(&mut self) -> Result<Found> {
        self.read_at(Instant::now(), true)
    }

    /// The same, but of a record not read yet only as much of its end as the
    /// latest blocks take ([`is_whole`](Self::is_whole)).
    ///
    /// # Errors
    ///
    /// As [`read`](Self::read).
    pub fn read_latest(&mut self) -> Result<Found> {
        self.read_at(Instant::now(), false)
    }

    /// Has the rest of a record of which only the end was read be read beside
    /// this, and notifies `wake` once it was: the next read tells it.
    pub fn read_the_rest(&self, wake: &Arc<Notify>) {
        self.reading.read_the_rest(wake);
    }

    pub(super) fn read_at(&mut self, now: Instant, whole: bool) -> Result<Found> {
        if !self.reading.read(whole, now)? {
            return Ok(Found::NoRecord);
        }
        Ok((self.news.as_ref()).map_or(Found::Same, |news| lock(news).told()))
    }
}

/// A conversation, by the agent that keeps it and that agent's id for it.
type Key = (BackendId, String);

/// The conversations read, each once.
#[derive(Default)]
pub struct Readings {
    sizes: Sizes,
    held: Mutex<HashMap<Key, Held>>,
}

struct Held {
    reading: Arc<Reading>,
    /// A client follows it, or did.
    keep: bool,
    /// When it was first seen that nobody has a tail on it.
    left: Option<Instant>,
}

impl Readings {
    /// Lets go of what is kept no more, for as long as this is there. Call it
    /// from inside a Tokio runtime.
    pub fn watch_over(self: &Arc<Self>) {
        let readings = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SWEEP_EVERY).await;
                let Some(readings) = readings.upgrade() else {
                    return;
                };
                readings.sweep(Instant::now());
            }
        });
    }

    /// Conversation `conversation_id` of `backend` for a client: each read
    /// tells what came since the last. The first searches the agent's folders
    /// for the record, as a kept reading may know of an older copy alone.
    pub fn follow(&self, backend: &Arc<dyn AgentBackend>, conversation_id: String) -> Tail {
        let news = Arc::new(Mutex::new(News {
            afresh: true,
            added: Added::default(),
            bytes: 0,
        }));
        let reading = self.reading(backend, conversation_id, true);
        let mut state = lock(&reading.state);
        state.search = None;
        state.followers.push(Arc::downgrade(&news));
        drop(state);
        Tail {
            reading,
            news: Some(news),
        }
    }

    /// The same for the host's own use, which looks at how it stands: a read
    /// tells only whether there is a record.
    pub fn look_in(&self, backend: &Arc<dyn AgentBackend>, conversation_id: String) -> Tail {
        Tail {
            reading: self.reading(backend, conversation_id, false),
            news: None,
        }
    }

    fn reading(
        &self,
        backend: &Arc<dyn AgentBackend>,
        conversation_id: String,
        keep: bool,
    ) -> Arc<Reading> {
        self.sweep(Instant::now());
        let key = (backend.id().clone(), conversation_id);
        let mut held = lock(&self.held);
        let held = held.entry(key).or_insert_with_key(|(_, id)| Held {
            reading: Arc::new(Reading {
                backend: Arc::clone(backend),
                conversation_id: id.clone(),
                sizes: self.sizes,
                state: Mutex::default(),
                settled: Condvar::new(),
            }),
            keep,
            left: None,
        });
        held.keep |= keep;
        held.left = None;
        Arc::clone(&held.reading)
    }

    /// The reading of a conversation, where there is one.
    pub(super) fn held(&self, backend: &BackendId, conversation_id: &str) -> Option<Arc<Reading>> {
        let key = (backend.clone(), conversation_id.to_owned());
        let held = lock(&self.held);
        held.get(&key).map(|held| Arc::clone(&held.reading))
    }

    pub(super) fn sizes(&self) -> Sizes {
        self.sizes
    }

    /// Lets go of what nobody follows and is not kept at `now`.
    fn sweep(&self, now: Instant) {
        let mut all = lock(&self.held);
        let mut left = VecDeque::new();
        // Letting go of a long one takes a moment, which nobody waits for.
        let mut gone: Vec<Held> = Vec::new();
        for (key, held) in all.iter_mut() {
            // Nobody gets another tail on it while the map is locked.
            if Arc::strong_count(&held.reading) > 1 {
                held.left = None;
                continue;
            }
            let since = *held.left.get_or_insert(now);
            let bytes = held.reading.with(Place::bytes).unwrap_or(0);
            left.push_back((since, key.clone(), bytes, held.keep));
        }
        left.make_contiguous()
            .sort_by_key(|(since, ..)| std::cmp::Reverse(*since));
        let (mut count, mut bytes) = (0, 0);
        for (since, key, takes, keep) in left {
            let is_kept = keep
                && now.saturating_duration_since(since) < KEPT_FOR
                && count < MOST_KEPT
                && bytes + takes <= MOST_KEPT_BYTES;
            if is_kept {
                count += 1;
                bytes += takes;
            } else {
                gone.extend(all.remove(&key));
            }
        }
        drop(all);
        drop(gone);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
