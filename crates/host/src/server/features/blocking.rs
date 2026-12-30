//! Serving a request whose work blocks: it reads a disk, waits on a child
//! process such as `git`, or holds the store's lock.
//!
//! A connection reads, routes and writes on one task, and a handler
//! registered with [`Router::handle`] runs on that task. Work that blocks
//! there holds up everything the connection carries for as long as it runs:
//! the keys typed into every session on it, their output, and every other
//! answer. So such work never runs on the connection's task. It starts on
//! the runtime's blocking threads as the request is routed, and the
//! connection waits for its answer while it serves on:
//!
//! - [`BlockingRoutes::handle_blocking`] for a channel that changes nothing,
//!   or one whose changes may run side by side (a session's start), whose
//!   requests run side by side;
//! - [`BlockingRoutes::handle_ordered`] for one that changes state, whose
//!   requests take effect one at a time in the order they were routed,
//!   through the [`Ordered`] queue of the feature they change;
//! - [`BlockingRoutes::handle_keyed`] for one that changes one of many
//!   things (a session), whose requests take effect in the order they were
//!   routed for each thing they name, through a [`Keyed`] queue, and side by
//!   side for different ones.
//!
//! A connection keeps the blocking work it has started and not finished
//! ([`InFlight`]), so what has to act after everything a client asked
//! before it (a quit, a stop) waits for exactly that: [`earlier_here`] while
//! a request is routed, [`InFlight::earlier`] after. No blocking work waits
//! on a person (a dialog's answer is a request of its own), so neither can
//! wait on one.
//!
//! Only an answer from memory is served inline, with [`Router::handle`]. The
//! router records how it serves each channel ([`Router::inline`]), and the
//! host's guard test (`features/tests.rs`) fails naming any channel served
//! inline that is not on its list of answers from memory, each entry with
//! its reason.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use floti_protocol::channel::{Later, RequestChannel, Router};
#[cfg(test)]
use floti_protocol::{Message, channel::Routed};
use tokio::runtime::Handle;
use tokio::sync::OwnedSemaphorePermit;

/// The work a blocking handler hands back for one request, run off the
/// connection's task.
pub(crate) trait Work<T>: FnOnce() -> Result<T, String> + Send + 'static {}

impl<T, F> Work<T> for F where F: FnOnce() -> Result<T, String> + Send + 'static {}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether one change has finished, or was dropped without running.
#[derive(Default)]
struct Finished {
    done: Mutex<bool>,
    changed: Condvar,
}

impl Finished {
    fn is_done(&self) -> bool {
        *lock(&self.done)
    }

    fn wait(&self) {
        let mut done = lock(&self.done);
        while !*done {
            done = self
                .changed
                .wait(done)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn set(&self) {
        *lock(&self.done) = true;
        self.changed.notify_all();
    }
}

/// A change's turn: finished when it is dropped, whether its work ran,
/// failed, panicked or never started, so the turn always passes on.
struct Turn(Arc<Finished>);

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.set();
    }
}

/// The order changes take effect in, for each key they name: a change waits
/// for the last one routed before it under each of its keys, whichever
/// connection either came from.
struct Turns<K> {
    /// The last change routed under each key that has not finished.
    last: Mutex<HashMap<K, Arc<Finished>>>,
    /// How many changes are waiting for their turn.
    waiting: Arc<AtomicUsize>,
}

impl<K> Default for Turns<K> {
    fn default() -> Self {
        Self {
            last: Mutex::new(HashMap::new()),
            waiting: Arc::default(),
        }
    }
}

impl<K: Eq + Hash> Turns<K> {
    /// `work`, to run once every change queued before it under any of
    /// `keys` has finished. The place in the order is taken now; a turn
    /// dropped without running passes the turn on.
    fn queue<T>(&self, keys: impl IntoIterator<Item = K>, work: impl Work<T>) -> impl Work<T> {
        let finished = Arc::new(Finished::default());
        let turn = Turn(Arc::clone(&finished));
        let before: Vec<Arc<Finished>> = {
            let mut last = lock(&self.last);
            last.retain(|_, change| !change.is_done());
            keys.into_iter()
                .filter_map(|key| last.insert(key, Arc::clone(&finished)))
                // A key named twice is one turn, not a wait on itself.
                .filter(|previous| !Arc::ptr_eq(previous, &finished))
                .collect()
        };
        let waiting = Arc::clone(&self.waiting);
        move || {
            if !before.is_empty() {
                waiting.fetch_add(1, Ordering::SeqCst);
                for change in &before {
                    change.wait();
                }
                waiting.fetch_sub(1, Ordering::SeqCst);
            }
            let answer = work();
            drop(turn);
            answer
        }
    }

    /// Starts `work` in its turn under `keys`, with nobody waiting for its
    /// end. Outside a runtime it runs now, after the changes before it.
    fn spawn(&self, keys: impl IntoIterator<Item = K>, work: impl FnOnce() + Send + 'static) {
        let queued = self.queue(keys, move || {
            work();
            Ok(())
        });
        match Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(queued)),
            Err(_) => {
                let _: Result<(), String> = queued();
            }
        }
    }

    #[cfg(test)]
    fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }
}

/// The order one feature's changes take effect in: each waits for the one
/// routed before it to finish, whichever connection either came from.
#[derive(Default)]
pub(crate) struct Ordered {
    turns: Turns<()>,
}

impl Ordered {
    /// `work`, to run once every change queued before it has finished.
    fn queue<T>(&self, work: impl Work<T>) -> impl Work<T> {
        self.turns.queue([()], work)
    }

    /// Starts `work` in its turn, with nobody waiting for its end: what a
    /// connection does as it goes (its client leaving, or what it listens
    /// to) after the changes it asked for. Outside a runtime it runs now,
    /// after the changes before it.
    pub(crate) fn spawn(&self, work: impl FnOnce() + Send + 'static) {
        self.turns.spawn([()], work);
    }

    /// How many changes are waiting for one before them to finish.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.turns.waiting()
    }
}

/// The order changes to many things take effect in, one queue per thing
/// (a session, by its id): a change waits for the one routed before it to
/// each thing it names, and changes to different things run side by side.
pub(crate) struct Keyed<K> {
    turns: Turns<K>,
}

impl<K> Default for Keyed<K> {
    fn default() -> Self {
        Self {
            turns: Turns::default(),
        }
    }
}

impl<K: Eq + Hash> Keyed<K> {
    /// Starts `work` in its turn under `keys`, with nobody waiting for its
    /// end, as [`Ordered::spawn`] does.
    pub(crate) fn spawn(
        &self,
        keys: impl IntoIterator<Item = K>,
        work: impl FnOnce() + Send + 'static,
    ) {
        self.turns.spawn(keys, work);
    }

    /// How many changes are waiting for one before them to finish.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.turns.waiting()
    }
}

/// The blocking work one connection has started and not finished.
#[derive(Default)]
pub(crate) struct InFlight {
    running: Mutex<Vec<Arc<Finished>>>,
    /// What each piece of work begun now holds until it has ended.
    held: Mutex<Option<Arc<OwnedSemaphorePermit>>>,
}

/// One piece of a connection's work, dropped as it ends.
struct Running {
    _turn: Turn,
    _held: Option<Arc<OwnedSemaphorePermit>>,
}

thread_local! {
    /// The connection whose request is being routed on this thread, while
    /// [`InFlight::routing`] runs.
    static ROUTING: RefCell<Option<Arc<InFlight>>> = const { RefCell::new(None) };
}

impl InFlight {
    /// `route`, with the blocking work it starts kept as this connection's.
    pub(crate) fn routing<T>(self: &Arc<Self>, route: impl FnOnce() -> T) -> T {
        /// Puts back what was routing before, however `route` ends.
        struct Restore(Option<Arc<InFlight>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                let before = self.0.take();
                ROUTING.with(|routing| *routing.borrow_mut() = before);
            }
        }
        let _restore = Restore(ROUTING.with(|routing| routing.replace(Some(Arc::clone(self)))));
        route()
    }

    /// The work this connection has running now: what a step that comes
    /// after it waits for.
    pub(crate) fn earlier(&self) -> Earlier {
        Earlier(
            lock(&self.running)
                .iter()
                .filter(|work| !work.is_done())
                .cloned()
                .collect(),
        )
    }

    /// Has the work begun from now on hold `permit`, whether the connection is
    /// still there or not.
    pub(crate) fn hold(&self, permit: Option<Arc<OwnedSemaphorePermit>>) {
        *lock(&self.held) = permit;
    }

    /// One more piece of work running, finished when the answer is dropped.
    fn begin(&self) -> Running {
        let finished = Arc::new(Finished::default());
        let mut running = lock(&self.running);
        running.retain(|work| !work.is_done());
        running.push(Arc::clone(&finished));
        Running {
            _turn: Turn(finished),
            _held: lock(&self.held).clone(),
        }
    }
}

/// The blocking work a connection had running when a step that comes after
/// it was asked for.
pub(crate) struct Earlier(Vec<Arc<Finished>>);

impl Earlier {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Waits, on this thread, until all of it has finished.
    pub(crate) fn wait(&self) {
        for work in &self.0 {
            work.wait();
        }
    }
}

/// The work the connection whose request is being routed on this thread has
/// running now; none outside [`InFlight::routing`].
pub(crate) fn earlier_here() -> Earlier {
    ROUTING.with(|routing| {
        routing
            .borrow()
            .as_ref()
            .map_or(Earlier(Vec::new()), |in_flight| in_flight.earlier())
    })
}

/// The router's ways to serve a channel whose work blocks.
pub(crate) trait BlockingRoutes<'a> {
    /// Serves `C`, a channel that changes nothing, with `handler`, which
    /// takes the request and hands back the work answering it. The work
    /// starts on a blocking thread as the request is routed, beside any
    /// other request's.
    fn handle_blocking<C, W>(&mut self, handler: impl FnMut(C::Request) -> W + 'a) -> &mut Self
    where
        C: RequestChannel,
        C::Response: Send,
        W: Work<C::Response>;

    /// Serves `C`, a channel that changes state, as
    /// [`handle_blocking`](Self::handle_blocking) does, except that its work
    /// takes effect after every change routed to `queue` before it.
    fn handle_ordered<C, W>(
        &mut self,
        queue: &'a Ordered,
        handler: impl FnMut(C::Request) -> W + 'a,
    ) -> &mut Self
    where
        C: RequestChannel,
        C::Response: Send,
        W: Work<C::Response>;

    /// Serves `C`, a channel that changes one or more of the things `queue`
    /// orders, as [`handle_blocking`](Self::handle_blocking) does, except
    /// that `handler` also names the keys of the things the request changes,
    /// and its work takes effect after every change routed to `queue` before
    /// it under any of those keys. A request that names no key waits for
    /// nothing.
    fn handle_keyed<C, K, I, W>(
        &mut self,
        queue: &'a Keyed<K>,
        handler: impl FnMut(C::Request) -> (I, W) + 'a,
    ) -> &mut Self
    where
        C: RequestChannel,
        C::Response: Send,
        K: Eq + Hash + 'a,
        I: IntoIterator<Item = K>,
        W: Work<C::Response>;
}

impl<'a> BlockingRoutes<'a> for Router<'a> {
    fn handle_blocking<C, W>(&mut self, mut handler: impl FnMut(C::Request) -> W + 'a) -> &mut Self
    where
        C: RequestChannel,
        C::Response: Send,
        W: Work<C::Response>,
    {
        self.handle_later::<C>(move |request| start(C::NAME, handler(request)))
    }

    fn handle_ordered<C, W>(
        &mut self,
        queue: &'a Ordered,
        mut handler: impl FnMut(C::Request) -> W + 'a,
    ) -> &mut Self
    where
        C: RequestChannel,
        C::Response: Send,
        W: Work<C::Response>,
    {
        self.handle_later::<C>(move |request| start(C::NAME, queue.queue(handler(request))))
    }

    fn handle_keyed<C, K, I, W>(
        &mut self,
        queue: &'a Keyed<K>,
        mut handler: impl FnMut(C::Request) -> (I, W) + 'a,
    ) -> &mut Self
    where
        C: RequestChannel,
        C::Response: Send,
        K: Eq + Hash + 'a,
        I: IntoIterator<Item = K>,
        W: Work<C::Response>,
    {
        self.handle_later::<C>(move |request| {
            let (keys, work) = handler(request);
            start(C::NAME, queue.turns.queue(keys, work))
        })
    }
}

/// Starts `work` on the runtime's blocking threads now, kept as the routing
/// connection's until it finishes, and hands back its answer to wait for.
/// Dropping the answer leaves the work running: a change a client sent takes
/// effect even when its connection has gone.
fn start<T: Send + 'static>(channel: &str, work: impl Work<T>) -> Result<Later<T>, String> {
    let runtime = Handle::try_current()
        .map_err(|_| format!("`{channel}` is served only inside the host's runtime."))?;
    let turn = ROUTING.with(|routing| routing.borrow().as_ref().map(|in_flight| in_flight.begin()));
    let running = runtime.spawn_blocking(move || {
        let answer = work();
        drop(turn);
        answer
    });
    let channel = channel.to_owned();
    Ok(Box::pin(async move {
        running
            .await
            .map_err(|err| format!("`{channel}` did not finish: {err}"))?
    }))
}

/// The message `routed` comes to, waited for on this thread, for a test that
/// asks from code that cannot wait: the work runs on the blocking threads of
/// the runtime it was routed in, and only its answer is waited for here.
#[cfg(test)]
pub(super) fn answered(routed: Routed) -> Message {
    match routed {
        Routed::Now(message) => message,
        Routed::Later(answer) => std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .build()
                        .expect("a runtime to wait in")
                        .block_on(answer)
                })
                .join()
                .expect("the wait for an answer")
        }),
    }
}
