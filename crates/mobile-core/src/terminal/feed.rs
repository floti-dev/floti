//! A stream's bytes, into its terminal: taken off the connection, read, and
//! only then paid for, so the host sends no faster than the phone reads. The
//! app is told what it has to act on and is never given a byte.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use floti_protocol::Payload;
use floti_protocol::channel::to_payload;
use floti_protocol::channels::sessions::TerminalFollow;
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;

use super::held::{HELD, TerminalKey};
use super::screens::{Ending, Terminal};
use crate::connection::{RUNTIME, Shared, Stream, console};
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

    /// What the program asked of its keys is known from here on, whether or not
    /// its screen is shown yet.
    async fn ready(&self) -> Result<(), ListenerError>;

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
    Ready,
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
    /// Until what was written before it was closed has gone.
    closing: Mutex<Option<oneshot::Receiver<()>>>,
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
        *self.closing.lock().unwrap_or_else(PoisonError::into_inner) = self.stream.closed();
    }

    /// Returns once it was closed and all that was written has gone, or can go
    /// nowhere any more.
    pub async fn closed(&self) {
        let closing = self
            .closing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(closing) = closing {
            let _ = closing.await;
        }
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
            closing: Mutex::default(),
        };
        let writes = connection.clone();
        let outlet = move |bytes: &[u8]| {
            if let Some(connection) = writes.upgrade() {
                connection.with(|router| router.write(number, bytes));
            }
        };
        self.terminal.write_by(self.feeder, Arc::new(outlet));
        let console = console(connection.clone());
        let (terminal, feeder) = (Arc::downgrade(&self.terminal), self.feeder);
        RUNTIME.spawn(async move {
            if let Some(console) = console.await
                && let Some(terminal) = terminal.upgrade()
            {
                terminal.runs_in(feeder, console);
            }
        });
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
        // The first state says what fills the terminal.
        let (mut stated, mut ready) = (false, false);
        loop {
            if stated && !ready && self.terminal.is_filled(self.feeder) {
                ready = true;
                self.tell.put(Told::Ready);
            }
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
                    stated = true;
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
                Told::Ready => listener.ready().await,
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

    use floti_protocol::Message;
    use floti_protocol::channels::workspace::{AppInfo, AppMode};
    use floti_protocol::message::{
        Response, TerminalFill, TerminalFillKind, TerminalPosition, TerminalState,
    };
    use floti_screen_resize::Console;
    use tokio::sync::mpsc;

    use super::*;

    /// Says what it was told.
    struct Tells(mpsc::UnboundedSender<&'static str>);

    impl Tells {
        fn tell(&self, told: &'static str) -> Result<(), ListenerError> {
            let _ = self.0.send(told);
            Ok(())
        }
    }

    #[async_trait::async_trait]
    impl TerminalListener for Tells {
        async fn shown(&self) -> Result<(), ListenerError> {
            self.tell("shown")
        }

        async fn ready(&self) -> Result<(), ListenerError> {
            self.tell("ready")
        }

        async fn sized(&self, _cols: u16, _rows: u16) -> Result<(), ListenerError> {
            self.tell("sized")
        }

        async fn ended(&self, _reason: StreamEnd) -> Result<(), ListenerError> {
            self.tell("ended")
        }

        async fn let_go(&self) -> Result<(), ListenerError> {
            self.tell("let go")
        }
    }

    #[tokio::test]
    async fn keys_are_known_once_the_terminal_is_filled_though_nothing_is_shown_yet() {
        let terminal = Arc::new(Terminal::new());
        terminal.drawn_by(1, &"line\r\n".repeat(40));
        terminal.stand_at_line(3);
        let (sender, incoming) = mailbox();
        let (tells, mut told) = mpsc::unbounded_channel();
        let opening = Opening::into(terminal);
        opening.read(1, incoming, Arc::new(Tells(tells)), Weak::new());
        sender.put(Incoming::State(TerminalState {
            stream: 1,
            position: TerminalPosition {
                run: "one".to_owned(),
                offset: 9,
            },
            cols: 20,
            rows: 4,
            answers: true,
            fill: Some(TerminalFill {
                kind: TerminalFillKind::Screen,
                bytes: 4,
            }),
        }));
        assert_eq!(told.recv().await, Some("sized"));
        sender.put(Incoming::Data(b"te".to_vec()));
        sender.put(Incoming::Data(b"xt".to_vec()));
        assert_eq!(told.recv().await, Some("ready"));
        sender.put(Incoming::Ended(StreamEnd::ConnectionClosed));
        assert_eq!(told.recv().await, Some("ended"));
    }

    /// What `done` answers, once it does.
    async fn until<T>(mut done: impl FnMut() -> Option<T>) -> T {
        let polled = async {
            loop {
                if let Some(done) = done() {
                    return done;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let polled = tokio::time::timeout(Duration::from_secs(30), polled).await;
        polled.expect("it never came")
    }

    #[tokio::test]
    async fn a_terminal_learns_from_its_host_what_its_program_runs_in() {
        let shared = Shared::opened();
        let terminal = Arc::new(Terminal::new());
        let (_sender, incoming) = mailbox();
        let _stream = Opening::into(Arc::clone(&terminal)).read(
            1,
            incoming,
            Arc::new(Tells(mpsc::unbounded_channel().0)),
            Arc::downgrade(&shared),
        );
        let sent = || shared.with(|router| router.next_message()).flatten();
        let asked = until(|| match sent() {
            Some(Message::Request(asked)) => Some(asked),
            _ => None,
        })
        .await;
        assert_eq!(asked.channel, "app:info");
        assert_eq!(terminal.console(), Console::Pty, "nothing is known yet");

        let info = AppInfo {
            version: "1.0.0".to_owned(),
            mode: AppMode::Installed,
            data_dir: String::new(),
            db_file: String::new(),
            log_file: String::new(),
            desktop: false,
            migrations: Vec::new(),
            windows_build: Some(26_100),
            home: String::new(),
            releases_url: String::new(),
        };
        let answer = Message::Response(Response {
            id: asked.id,
            payload: to_payload(&info).unwrap(),
        });
        shared
            .with(|router| router.receive(answer))
            .unwrap()
            .unwrap();
        until(|| (terminal.console() == Console::Pseudoconsole).then_some(())).await;
        // The next terminal over this connection is told without asking again.
        let known = console(Arc::downgrade(&shared)).await;
        assert_eq!(known, Some(Console::Pseudoconsole));
        assert_eq!(sent(), None);
    }

    #[tokio::test]
    async fn a_stream_that_ended_keeps_no_terminal() {
        let terminal = Arc::new(Terminal::new());
        let mut gone = terminal.gone();
        let (sender, incoming) = mailbox();
        let opening = Opening::into(Arc::clone(&terminal));
        let stream = opening.read(
            1,
            incoming,
            Arc::new(Tells(mpsc::unbounded_channel().0)),
            Weak::new(),
        );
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
