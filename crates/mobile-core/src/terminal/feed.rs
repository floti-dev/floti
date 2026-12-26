//! A stream's bytes, into its terminal: taken off the connection, read, and
//! only then paid for, so the host sends no faster than the phone reads. The
//! app is told what it has to act on and is never given a byte.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use floti_protocol::Payload;
use floti_protocol::channel::to_payload;
use floti_protocol::channels::sessions::TerminalFollow;
use tokio::sync::watch;
use tokio::time::Instant;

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

    /// The size the program has, first of all and each time it changes.
    async fn sized(&self, cols: u16, rows: u16) -> Result<(), ListenerError>;

    /// Nothing more comes. Not called when the app closes the stream. The
    /// terminal keeps its screen.
    async fn ended(&self, reason: StreamEnd) -> Result<(), ListenerError>;

    /// The phone needed the memory for other terminals: the stream has ended,
    /// and the screen went with it.
    async fn let_go(&self) -> Result<(), ListenerError>;
}

enum Told {
    Shown,
    Sized(u16, u16),
    Ended(StreamEnd),
    LetGo,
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
}

#[uniffi::export]
impl TerminalStream {
    /// Sends `bytes`, in order. False when the stream has ended and they go
    /// nowhere.
    pub fn write(&self, bytes: &[u8]) -> bool {
        self.stream.write(bytes)
    }

    /// Ends it, once what was written has gone. The terminal keeps its screen.
    pub fn close(&self) {
        if let Some(terminal) = self.terminal.upgrade() {
            terminal.finish(self.feeder, Ending::BrokeOff);
        }
        self.stream.close();
    }
}

/// A terminal that takes the bytes of a stream yet to be opened.
pub(crate) struct Opening {
    terminal: Arc<Terminal>,
    feeder: u64,
    follow: TerminalFollow,
    /// From here on, as it may be let go before the stream is read.
    gone: watch::Receiver<u64>,
}

impl Opening {
    pub fn of(key: TerminalKey) -> Self {
        Self::into(HELD.of(key))
    }

    fn into(terminal: Arc<Terminal>) -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let feeder = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let gone = terminal.gone();
        let follow = TerminalFollow {
            from: terminal.begin(feeder),
            screen_first: true,
        };
        Self {
            terminal,
            feeder,
            follow,
            gone,
        }
    }

    /// Has the stream that is opened with `params` follow the terminal.
    pub fn follow_in(&self, params: &mut Payload) -> Result<(), String> {
        let follow = to_payload(&self.follow).map_err(|error| error.to_string())?;
        let Payload::Map(params) = params else {
            return Err("a terminal is opened with an object".to_owned());
        };
        params.push((Payload::Text("follow".to_owned()), follow));
        Ok(())
    }

    /// Reads stream `number` of `connection` into the terminal until it ends.
    pub fn read(
        self,
        number: u64,
        incoming: Receiver<Incoming>,
        listener: Arc<dyn TerminalListener>,
        connection: Weak<Shared>,
    ) -> Arc<TerminalStream> {
        let stream = TerminalStream {
            stream: Stream::of(number, connection.clone()),
            terminal: Arc::downgrade(&self.terminal),
            feeder: self.feeder,
        };
        let feed = Feed {
            terminal: self.terminal,
            feeder: self.feeder,
            number,
            tell: tell(listener),
            connection,
        };
        RUNTIME.spawn(feed.serve(incoming, self.gone));
        Arc::new(stream)
    }
}

struct Feed {
    terminal: Arc<Terminal>,
    feeder: u64,
    number: u64,
    tell: Sender<Told>,
    connection: Weak<Shared>,
}

impl Feed {
    async fn serve(self, mut incoming: Receiver<Incoming>, mut gone: watch::Receiver<u64>) {
        loop {
            let due = self.terminal.due();
            let next = tokio::select! {
                _ = gone.changed() => return self.let_go(),
                next = incoming.next() => next,
                () = tokio::time::sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                    self.answer(&self.terminal.settle(self.feeder));
                    continue;
                }
            };
            match next {
                Some(Incoming::State(state)) => {
                    self.tell.put(Told::Sized(state.cols, state.rows));
                    self.shown(self.terminal.told(self.feeder, state));
                }
                Some(Incoming::Data(bytes)) => {
                    let bytes = joined(bytes, &mut incoming);
                    let fed = self.terminal.feed(self.feeder, &bytes);
                    self.answer(&fed.answers);
                    self.shown(fed.shows);
                    self.taken(bytes.len());
                }
                Some(Incoming::History(history)) => {
                    let bytes = &history.data.0;
                    let read = self.terminal.read_history(self.feeder, bytes, history.last);
                    self.shown(read);
                    self.taken(bytes.len());
                }
                Some(Incoming::Ended(reason)) => {
                    let ending = match reason {
                        StreamEnd::Closed { .. } => Ending::ByHost,
                        _ => Ending::BrokeOff,
                    };
                    self.shown(self.terminal.finish(self.feeder, ending));
                    self.tell.put(Told::Ended(reason));
                    return;
                }
                // It was closed from here.
                None => return,
            }
        }
    }

    /// Lets the host send as many bytes more.
    fn taken(&self, bytes: usize) {
        if let Some(connection) = self.connection.upgrade() {
            connection.with(|router| router.taken(self.number, bytes));
        }
    }

    fn answer(&self, answers: &[u8]) {
        if !answers.is_empty()
            && let Some(connection) = self.connection.upgrade()
        {
            connection.with(|router| router.write(self.number, answers));
        }
    }

    fn shown(&self, shown: bool) {
        if shown {
            self.tell.put(Told::Shown);
        }
    }

    fn let_go(&self) {
        if let Some(connection) = self.connection.upgrade() {
            connection.with(|router| router.close_stream(self.number));
        }
        self.tell.put(Told::LetGo);
    }
}

/// Tells the app, apart from the reading: JavaScript may be slow or asleep. It
/// ends once all of it is told, after the feed has.
fn tell(listener: Arc<dyn TerminalListener>) -> Sender<Told> {
    let (tell, mut waiting) = mailbox();
    RUNTIME.spawn(async move {
        while let Some(told) = waiting.next().await {
            let _ = match told {
                Told::Shown => listener.shown().await,
                Told::Sized(cols, rows) => listener.sized(cols, rows).await,
                Told::Ended(reason) => listener.ended(reason).await,
                Told::LetGo => listener.let_go().await,
            };
        }
    });
    tell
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

        async fn sized(&self, _cols: u16, _rows: u16) -> Result<(), ListenerError> {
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
        let opening = Opening::into(Arc::clone(&terminal));
        let stream = opening.read(1, incoming, Arc::new(Deaf), Weak::new());
        sender.put(Incoming::Data(b"last".to_vec()));
        sender.put(Incoming::Ended(StreamEnd::ConnectionClosed));
        drop(terminal);
        // It fails once the terminal is dropped, and never changes before.
        let dropped = gone.changed();
        let dropped = tokio::time::timeout(Duration::from_secs(30), dropped).await;
        assert!(dropped.expect("the terminal is still held").is_err());
        // What the app does with it still is nothing.
        stream.close();
    }
}
