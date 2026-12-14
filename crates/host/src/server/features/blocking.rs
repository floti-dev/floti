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
//!   whose requests run side by side;
//! - [`BlockingRoutes::handle_ordered`] for one that changes state, whose
//!   requests take effect one at a time in the order they were routed,
//!   through the [`Ordered`] queue of the feature they change.

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use floti_protocol::channel::{Later, RequestChannel, Router};
#[cfg(test)]
use floti_protocol::{Message, channel::Routed};
use tokio::runtime::Handle;

/// The work a blocking handler hands back for one request, run off the
/// connection's task.
pub(super) trait Work<T>: FnOnce() -> Result<T, String> + Send + 'static {}

impl<T, F> Work<T> for F where F: FnOnce() -> Result<T, String> + Send + 'static {}

/// The order one feature's changes take effect in: each waits for the one
/// routed before it to finish, whichever connection either came from.
#[derive(Default)]
pub(crate) struct Ordered {
    /// Closes when the change routed last has finished, or was dropped
    /// without running.
    last: Mutex<Option<mpsc::Receiver<()>>>,
    /// How many changes are waiting for their turn.
    waiting: Arc<AtomicUsize>,
}

impl Ordered {
    /// `work`, to run once every change queued before it has finished. The
    /// place in the order is taken now; a turn dropped without running
    /// passes the turn on.
    fn queue<T>(&self, work: impl Work<T>) -> impl Work<T> {
        let (turn, done) = mpsc::channel::<()>();
        let previous = self
            .last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(done);
        let waiting = Arc::clone(&self.waiting);
        move || {
            if let Some(previous) = previous {
                waiting.fetch_add(1, Ordering::SeqCst);
                // Closed, never sent on: the change before has finished.
                let _ = previous.recv();
                waiting.fetch_sub(1, Ordering::SeqCst);
            }
            let answer = work();
            drop(turn);
            answer
        }
    }

    /// Starts `work` in its turn, with nobody waiting for its end: what a
    /// connection does as it goes (its client leaving) after the changes it
    /// asked for. Outside a runtime it runs now, after the changes before it.
    pub(crate) fn spawn(&self, work: impl FnOnce() + Send + 'static) {
        let queued = self.queue(move || {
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

    /// How many changes are waiting for one before them to finish.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }
}

/// The router's ways to serve a channel whose work blocks.
pub(super) trait BlockingRoutes<'a> {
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
}

/// Starts `work` on the runtime's blocking threads now, and hands back its
/// answer to wait for. Dropping the answer leaves the work running: a change
/// a client sent takes effect even when its connection has gone.
fn start<T: Send + 'static>(channel: &str, work: impl Work<T>) -> Result<Later<T>, String> {
    let runtime = Handle::try_current()
        .map_err(|_| format!("`{channel}` is served only inside the host's runtime."))?;
    let running = runtime.spawn_blocking(work);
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
