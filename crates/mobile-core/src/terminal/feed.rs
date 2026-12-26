//! A stream's bytes, into its terminal: taken off the connection, read, and
//! only then paid for, so the host sends no faster than the phone reads. The
//! app is told what it has to act on and is never given a byte.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use tokio::sync::{Notify, watch};
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::engine::Size;
use super::held::{HELD, TerminalKey};
use super::screens::{Ending, Terminal};
use crate::connection::{RUNTIME, Shared, Stream};
use crate::error::ListenerError;
use crate::listeners::joined;
use crate::mailbox::{Receiver, Sender, mailbox};
use crate::router::{Incoming, StreamEnd};

/// Told of a terminal's stream.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait TerminalListener: Send + Sync {
    /// The terminal shows this stream's screen: at first, and again each time
    /// the host has sent it afresh.
    async fn shown(&self) -> Result<(), ListenerError>;

    /// The program wrote something. It is not called again until it settled,
    /// so a listener that settles late is told less often.
    async fn wrote(&self) -> Result<(), ListenerError>;

    /// Nothing more comes. Not called when the app closes the stream. The
    /// terminal keeps its screen.
    async fn ended(&self, reason: StreamEnd) -> Result<(), ListenerError>;

    /// The phone needed the memory for other terminals: the stream has ended,
    /// and the screen went with it.
    async fn let_go(&self) -> Result<(), ListenerError>;
}

enum Told {
    Shown,
    Ended(StreamEnd),
    LetGo,
}

/// What a stream waits for before it reads: the size the app has yet to say.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    Waits,
    Sized,
    Closed,
}

/// A stream whose bytes go into a terminal. It lasts until it is closed,
/// whether or not this is dropped, and this keeps no terminal in memory: the
/// app may hold it long after the stream ended.
#[derive(uniffi::Object)]
pub struct TerminalStream {
    stream: Stream,
    terminal: Weak<Terminal>,
    /// What the terminal knows the stream by.
    feeder: u64,
    start: Mutex<watch::Sender<Start>>,
}

#[uniffi::export]
impl TerminalStream {
    /// Says what size the session has. Nothing is read until the first time.
    /// After that the screen is laid out anew at once, before the program has
    /// drawn itself again.
    pub fn resize(&self, cols: u16, rows: u16) {
        let size = Size::new(cols, rows);
        let start = self.start.lock().unwrap_or_else(PoisonError::into_inner);
        let state = *start.borrow();
        let Some(terminal) = self.terminal.upgrade() else {
            return;
        };
        match state {
            Start::Waits => {
                terminal.begin(self.feeder, size);
                start.send_replace(Start::Sized);
            }
            Start::Sized => terminal.resize(self.feeder, size),
            Start::Closed => {}
        }
    }

    /// Sends `bytes`, in order. False when the stream has ended and they go
    /// nowhere.
    pub fn write(&self, bytes: &[u8]) -> bool {
        self.stream.write(bytes)
    }

    /// Ends it, once what was written has gone. The terminal keeps its screen.
    pub fn close(&self) {
        let start = self.start.lock().unwrap_or_else(PoisonError::into_inner);
        start.send_replace(Start::Closed);
        if let Some(terminal) = self.terminal.upgrade() {
            terminal.finish(self.feeder, Ending::BrokeOff);
        }
        self.stream.close();
    }
}

/// Reads stream `number` of `connection` into the terminal of `key` until it
/// ends.
pub(crate) fn follow(
    key: TerminalKey,
    number: u64,
    incoming: Receiver<Incoming>,
    listener: Arc<dyn TerminalListener>,
    connection: Weak<Shared>,
) -> Arc<TerminalStream> {
    follow_into(&HELD.of(key), number, incoming, listener, connection)
}

fn follow_into(
    terminal: &Arc<Terminal>,
    number: u64,
    incoming: Receiver<Incoming>,
    listener: Arc<dyn TerminalListener>,
    connection: Weak<Shared>,
) -> Arc<TerminalStream> {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let feeder = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    let (start, started) = watch::channel(Start::Waits);
    let feed = Feed {
        terminal: Arc::clone(terminal),
        feeder,
        number,
        tell: Teller::new(listener),
        connection: connection.clone(),
    };
    // From here on, as it may be let go before the feed runs.
    let gone = terminal.gone();
    RUNTIME.spawn(feed.serve(incoming, started, gone));
    Arc::new(TerminalStream {
        stream: Stream::of(number, connection),
        terminal: Arc::downgrade(terminal),
        feeder,
        start: Mutex::new(start),
    })
}

struct Feed {
    terminal: Arc<Terminal>,
    feeder: u64,
    number: u64,
    tell: Teller,
    connection: Weak<Shared>,
}

impl Feed {
    async fn serve(
        self,
        mut incoming: Receiver<Incoming>,
        mut start: watch::Receiver<Start>,
        mut gone: watch::Receiver<u64>,
    ) {
        let started = start.wait_for(|start| *start != Start::Waits);
        let begins = tokio::select! {
            _ = gone.changed() => return self.let_go(),
            started = started => started.is_ok_and(|start| *start == Start::Sized),
        };
        if !begins {
            return;
        }
        loop {
            let due = self.terminal.due();
            let next = tokio::select! {
                _ = gone.changed() => return self.let_go(),
                next = incoming.next() => next,
                () = tokio::time::sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                    self.shown(self.terminal.settle(self.feeder));
                    continue;
                }
            };
            match next {
                Some(Incoming::Data(bytes)) => {
                    let bytes = joined(bytes, &mut incoming);
                    let more = !incoming.is_empty();
                    self.shown(self.terminal.feed(self.feeder, &bytes, more));
                    if let Some(connection) = self.connection.upgrade() {
                        connection.with(|router| router.taken(self.number, bytes.len()));
                    }
                    self.tell.wrote.notify_one();
                }
                Some(Incoming::Ended(reason)) => {
                    let ending = match reason {
                        StreamEnd::Closed { .. } => Ending::ByHost,
                        _ => Ending::BrokeOff,
                    };
                    self.shown(self.terminal.finish(self.feeder, ending));
                    self.tell.told.put(Told::Ended(reason));
                    return;
                }
                // It was closed from here.
                None => return,
            }
        }
    }

    fn shown(&self, shown: bool) {
        if shown {
            self.tell.told.put(Told::Shown);
        }
    }

    fn let_go(&self) {
        if let Some(connection) = self.connection.upgrade() {
            connection.with(|router| router.close_stream(self.number));
        }
        self.tell.told.put(Told::LetGo);
    }
}

/// Tells the app, apart from the reading: JavaScript may be slow or asleep.
struct Teller {
    told: Sender<Told>,
    wrote: Arc<Notify>,
    telling: AbortHandle,
}

impl Teller {
    fn new(listener: Arc<dyn TerminalListener>) -> Self {
        let (told, mut waiting) = mailbox();
        let wrote = Arc::new(Notify::new());
        let telling = RUNTIME.spawn({
            let (listener, wrote) = (Arc::clone(&listener), Arc::clone(&wrote));
            async move {
                loop {
                    wrote.notified().await;
                    let _ = listener.wrote().await;
                }
            }
        });
        // It ends once all of it is told, after the feed has.
        RUNTIME.spawn(async move {
            while let Some(told) = waiting.next().await {
                let _ = match told {
                    Told::Shown => listener.shown().await,
                    Told::Ended(reason) => listener.ended(reason).await,
                    Told::LetGo => listener.let_go().await,
                };
            }
        });
        Self {
            told,
            wrote,
            telling: telling.abort_handle(),
        }
    }
}

impl Drop for Teller {
    fn drop(&mut self) {
        self.telling.abort();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    struct Deaf;

    #[async_trait::async_trait]
    impl TerminalListener for Deaf {
        async fn shown(&self) -> Result<(), ListenerError> {
            Ok(())
        }

        async fn wrote(&self) -> Result<(), ListenerError> {
            Ok(())
        }

        async fn ended(&self, _reason: StreamEnd) -> Result<(), ListenerError> {
            Ok(())
        }

        async fn let_go(&self) -> Result<(), ListenerError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_stream_that_ended_keeps_no_terminal() {
        let terminal = Arc::new(Terminal::new());
        let mut gone = terminal.gone();
        let (sender, incoming) = mailbox();
        let stream = follow_into(&terminal, 1, incoming, Arc::new(Deaf), Weak::new());
        stream.resize(20, 4);
        sender.put(Incoming::Data(b"\x1bclast\x1b7".to_vec()));
        sender.put(Incoming::Ended(StreamEnd::ConnectionClosed));
        drop(terminal);
        // It fails once the terminal is dropped, and never changes before.
        let dropped = gone.changed();
        let dropped = tokio::time::timeout(Duration::from_secs(30), dropped).await;
        assert!(dropped.expect("the terminal is still held").is_err());
        // What the app does with it still is nothing.
        stream.resize(30, 4);
        stream.close();
    }
}
