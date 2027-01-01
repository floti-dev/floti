//! History, the transcript archive and usage: `history:*` (resuming is the
//! sessions feature's), `archive:*` and `usage:*`.
//!
//! History and the archive are indexed from every backend that declares
//! history, one after another, each session listed with the backend it ran
//! on, by a pass ([`crate::history::index_every`]) that runs on a
//! timer, starting with the host, when a session the host runs ends, so its
//! conversation is listed without anybody asking, and when a client asks for
//! a refresh. A pass waits for the one before it to finish, so passes never
//! overlap.
//! Every pass that changed what the index or the archive holds sends the
//! whole state on `history:changed` or `archive:changed`; a rename sends
//! `history:changed` too, so every client lists the new name.
//!
//! Reading the index or the archive takes the store's lock and a pass reads
//! the agent's files, so every request but the summary and usage, which are
//! answered from memory, runs off the connection's task. Renames take effect
//! in the order they were asked for.
//!
//! No backend reports usage, so `usage:read` answers, and `usage:changed`
//! serves, an empty set of readings: a client paints nothing from it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use floti_protocol::BackendId;
use floti_protocol::channel::Router;
use floti_protocol::channels::sessions::{
    ArchiveChanged, ArchiveConversation, HistoryChanged, HistoryProjects, HistoryPrompts,
    HistoryRefresh, HistoryRename, HistorySessions, ReadArchiveStats, ReadHistorySummary,
    ReadUsage, UsageChanged, UsageSnapshot,
};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::MissedTickBehavior;

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::agent::AgentBackend;
use crate::history::index::{HistoryIndex, PastQuery, PastSession};
use crate::history::reading::Readings;
use crate::history::{Indexed, archive, index_every, read_indexed};
use crate::server::events::Events;
use crate::server::hosted::Hosted;
use crate::server::records::{ExitNotice, HeldStore};

/// How often history and the archive are indexed without being asked.
const PASS_EVERY: Duration = Duration::from_secs(15);

pub(crate) struct History {
    shared: Arc<Shared>,
    /// Renames, in the order they were asked for.
    renames: Ordered,
}

/// What the requests and the timers share.
struct Shared {
    hosted: Arc<Hosted>,
    events: Arc<Events>,
    /// The backends whose history is indexed: every one that declares it.
    sources: Vec<Arc<dyn AgentBackend>>,
    /// The backend whose record the summary names: the first source, else
    /// the first backend.
    backend: BackendId,
    /// Held for the length of a pass.
    passing: Mutex<()>,
    /// Where each record that grows was read to.
    readings: Readings,
    /// Set when the host lets the feature go: a pass in flight stops at the
    /// next transcript, so the host's stop does not wait on a long first pass.
    stopping: AtomicBool,
    /// What the last pass left, as last sent.
    indexed: Mutex<Indexed>,
}

impl History {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let hosted = Arc::clone(&context.hosted);
        let sources: Vec<Arc<dyn AgentBackend>> = hosted
            .backends()
            .iter()
            .filter(|backend| backend.history().is_some())
            .cloned()
            .collect();
        let backend = sources
            .first()
            .or_else(|| hosted.backends().first())
            .map_or_else(BackendId::claude_code, |backend| backend.id().clone());
        let indexed = read_indexed(hosted.ledger().store().connection(), &backend)?;

        context
            .events
            .serve_state::<HistoryChanged, _>(&indexed.summary)?;
        context
            .events
            .serve_state::<ArchiveChanged, _>(&indexed.stats)?;
        context
            .events
            .serve_state::<UsageChanged, _>(&Vec::<UsageSnapshot>::new())?;

        let exits = hosted.ledger().exits();
        let shared = Arc::new(Shared {
            hosted,
            events: Arc::clone(&context.events),
            sources,
            backend,
            passing: Mutex::new(()),
            readings: Readings::default(),
            stopping: AtomicBool::new(false),
            indexed: Mutex::new(indexed),
        });
        every(&shared, PASS_EVERY, |shared| shared.pass().map(drop));
        tokio::spawn(pass_on_exits(exits, Arc::downgrade(&shared)));
        Ok(Self {
            shared,
            renames: Ordered::default(),
        })
    }

    /// Tells the feature something else wrote what it serves.
    pub fn handle(&self) -> HistoryHandle {
        HistoryHandle(Arc::downgrade(&self.shared))
    }
}

/// For a feature that writes what History or the archive read: tells
/// every subscriber the new state. Holds the feature weakly.
#[derive(Clone)]
pub(crate) struct HistoryHandle(Weak<Shared>);

impl HistoryHandle {
    /// The archive, or History's names, changed in the store: sends the
    /// archive's state when it moved, and History's state when it moved or
    /// `names` says a name changed.
    pub fn stored_changed(&self, names: bool) -> crate::Result<()> {
        match self.0.upgrade() {
            Some(shared) => shared.republish(names),
            None => Ok(()),
        }
    }

    /// The past sessions `query` asks for and how many there are in all.
    pub fn past(&self, query: &PastQuery) -> Result<(Vec<PastSession>, u32), String> {
        let shared = self.shared()?;
        shared.ask();
        shared.with_index(|index| index.past(query))
    }

    /// The conversation of every past session, as
    /// [`HistoryIndex::past_conversations`] says.
    pub fn past_conversations(&self, children: bool) -> Result<Vec<String>, String> {
        self.shared()?
            .with_index(|index| index.past_conversations(children))
    }

    /// Names the session of `conversation` as the user's own Rename does:
    /// the name they had given it before, and the one kept.
    pub fn rename(
        &self,
        conversation: &str,
        name: &str,
    ) -> Result<(Option<String>, String), String> {
        let gone = || "That session is no longer in History.".to_owned();
        let shared = self.shared()?;
        let before = shared
            .with_index(|index| index.session(conversation))?
            .ok_or_else(gone)?
            .label;
        let kept = shared
            .rename(conversation, Some(name))?
            .ok_or_else(gone)?
            .label
            .ok_or_else(|| "That name has nothing in it to show.".to_owned())?;
        Ok((before, kept))
    }

    fn shared(&self) -> Result<Arc<Shared>, String> {
        self.0
            .upgrade()
            .ok_or_else(|| "The host is stopping.".to_owned())
    }
}

impl Drop for History {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
    }
}

impl Feature for History {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let memory = &*self.shared;
        let shared = || Arc::clone(&self.shared);
        router
            .handle::<ReadHistorySummary>(|()| Ok(memory.last().summary.clone()))
            .handle_blocking::<HistorySessions, _>(move |query| {
                let shared = shared();
                shared.ask();
                move || shared.with_index(|index| index.sessions(&query))
            })
            .handle_blocking::<HistoryPrompts, _>(move |request| {
                let shared = shared();
                move || shared.with_index(|index| index.prompts(&request.session_id))
            })
            .handle_blocking::<HistoryProjects, _>(move |()| {
                let shared = shared();
                move || shared.with_index(|index| index.projects())
            })
            .handle_blocking::<HistoryRefresh, _>(move |()| {
                let shared = shared();
                move || {
                    shared
                        .look()
                        .map(|indexed| indexed.summary)
                        .map_err(|err| err.to_string())
                }
            })
            .handle_ordered::<HistoryRename, _>(&self.renames, move |request| {
                let shared = shared();
                move || shared.rename(&request.session_id, request.name.as_deref())
            })
            .handle_blocking::<ArchiveConversation, _>(move |request| {
                let shared = shared();
                move || {
                    let store = shared.store();
                    archive::read_conversation(store.connection(), &request.session_id)
                        .map_err(|err| err.to_string())
                }
            })
            .handle_blocking::<ReadArchiveStats, _>(move |()| {
                let shared = shared();
                move || {
                    let store = shared.store();
                    let conn = store.connection();
                    archive::ceiling(conn)
                        .and_then(|ceiling| archive::read_stats(conn, ceiling))
                        .map_err(|err| err.to_string())
                }
            })
            .handle::<ReadUsage>(|()| Ok(Vec::<UsageSnapshot>::new()));
    }
}

impl Shared {
    fn store(&self) -> HeldStore<'_> {
        self.hosted.ledger().store()
    }

    fn last(&self) -> MutexGuard<'_, Indexed> {
        self.indexed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_index<T>(
        &self,
        read: impl FnOnce(&HistoryIndex<'_>) -> crate::Result<T>,
    ) -> Result<T, String> {
        let store = self.store();
        read(&HistoryIndex::new(store.connection(), &self.backend)).map_err(|err| err.to_string())
    }

    /// One pass over each backend's history in turn, after any pass already
    /// running; a backend whose pass fails is logged and the others still
    /// run. The summary is of every backend's, naming the first's record
    /// and the first error a backend's pass gave.
    fn pass(&self) -> crate::Result<Indexed> {
        let _passing = self.passing.lock().unwrap_or_else(PoisonError::into_inner);
        let keep_going = || !self.stopping.load(Ordering::SeqCst);
        let sources: Vec<_> = self
            .sources
            .iter()
            .filter_map(|source| Some((source.history()?, source.id())))
            .collect();
        let error = index_every(|| self.store(), &self.readings, &sources, &keep_going);
        let mut indexed = read_indexed(self.store().connection(), &self.backend)?;
        indexed.summary.error = error;
        let mut last = self.last();
        if indexed.summary != last.summary {
            self.events
                .set_state::<HistoryChanged, _>(&indexed.summary)?;
        }
        if indexed.stats != last.stats {
            self.events.set_state::<ArchiveChanged, _>(&indexed.stats)?;
        }
        last.clone_from(&indexed);
        Ok(indexed)
    }

    /// Somebody looks at History, so an agent may be started and asked in the
    /// next pass.
    fn ask(&self) {
        for source in &self.sources {
            if let Some(history) = source.history() {
                history.look();
            }
        }
    }

    /// A [`pass`](Self::pass) for which an agent may be started and asked.
    fn look(&self) -> crate::Result<Indexed> {
        self.ask();
        self.pass()
    }

    fn rename(
        &self,
        session_id: &str,
        name: Option<&str>,
    ) -> Result<Option<floti_protocol::channels::sessions::HistorySession>, String> {
        let renamed = self.with_index(|index| index.rename(session_id, name))?;
        if renamed.is_some() {
            let summary = self.last().summary.clone();
            self.events
                .set_state::<HistoryChanged, _>(&summary)
                .map_err(|err| err.to_string())?;
        }
        Ok(renamed)
    }

    /// Sends what the store holds now, as a pass would, without reading the
    /// agent's files.
    fn republish(&self, names: bool) -> crate::Result<()> {
        let indexed = read_indexed(self.store().connection(), &self.backend)?;
        let mut last = self.last();
        if names || indexed.summary != last.summary {
            self.events
                .set_state::<HistoryChanged, _>(&indexed.summary)?;
        }
        if indexed.stats != last.stats {
            self.events.set_state::<ArchiveChanged, _>(&indexed.stats)?;
        }
        last.clone_from(&indexed);
        Ok(())
    }
}

/// What a timer works on: told to stop when the host lets the feature go.
trait Timed: Send + Sync + 'static {
    fn stopping(&self) -> bool;
}

impl Timed for Shared {
    fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }
}

/// A pass each time a session the host runs ends: what it said is in the
/// agent's record by then, and every client lists it at once rather than at
/// the next tick. Exits that arrive while a pass runs are taken together by
/// the next one, which reads everything recorded since. Holds the feature
/// weakly; the exits close with the host and this ends.
async fn pass_on_exits(mut exits: broadcast::Receiver<ExitNotice>, shared: Weak<Shared>) {
    loop {
        match exits.recv().await {
            Ok(_) | Err(RecvError::Lagged(_)) => {
                let Some(shared) = shared
                    .upgrade()
                    .filter(|shared| !shared.stopping.load(Ordering::SeqCst))
                else {
                    return;
                };
                match tokio::task::spawn_blocking(move || shared.look().map(drop)).await {
                    Ok(Ok(())) => {}
                    Ok(Err(err)) => log_line!("floti host: {err}"),
                    Err(_) => return,
                }
            }
            Err(RecvError::Closed) => return,
        }
    }
}

/// Runs `work` every `period`, starting now, off the runtime's threads. It
/// holds `shared` only while it works, so it ends when the host lets go.
fn every<T: Timed>(shared: &Arc<T>, period: Duration, work: fn(&T) -> crate::Result<()>) {
    let shared = Arc::downgrade(shared);
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(period);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            ticks.tick().await;
            let Some(shared) = shared.upgrade().filter(|shared| !shared.stopping()) else {
                return;
            };
            match tokio::task::spawn_blocking(move || work(&shared)).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => log_line!("floti host: {err}"),
                Err(_) => return,
            }
        }
    });
}
