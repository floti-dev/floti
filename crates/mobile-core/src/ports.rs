//! A port one of a host's sessions listens on, opened at the phone's own
//! loopback, so the phone's browser can show a server that runs there.
//!
//! - It listens on `127.0.0.1` only: on the session's own port number when
//!   that is free here, as a page may name it, and on another when not.
//! - Each connection made to it opens one `sessions:port` stream on the
//!   newest connection the app has open to that host. The host decides what a
//!   stream reaches: a port that the session's own processes listen on.
//! - Bytes go both ways unchanged under the stream's credit: what the host
//!   sends is credited back once the phone's socket has taken it, and reading
//!   from the socket pauses while what it gave waits on the host's credit.
//! - While there is no connection to the host, one made here is closed at
//!   once; none is held or tried again.
//! - It closes with whoever holds it, and by itself once nothing was
//!   connected to it for [`IDLE`].
//!
//! It runs here and not in JavaScript, whose timers stop while the browser is
//! in front of the app.

use std::net::Ipv4Addr;
use std::sync::{Arc, Weak};
use std::time::Duration;

use floti_protocol::channel::{StreamChannel, to_payload};
use floti_protocol::channels::sessions::{SessionPortForward, SessionPortOpen};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::task::{AbortHandle, JoinSet};

use crate::connection::{Connection, RUNTIME, Shared};
use crate::mailbox::Receiver;
use crate::registry::OPEN;
use crate::router::{Incoming, StreamEnd};

/// How long nothing may be connected to it before it closes.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// How long the host has to say which session listens on a port.
const ANSWER: Duration = Duration::from_secs(10);

/// How much of what a socket gave may wait on the host's credit before
/// reading from it pauses.
const MOST_WAITING: usize = 256 * 1024;

/// The most that is read from a socket at once.
const READ: usize = 32 * 1024;

/// What is sent to learn whether a stream reached a server: the host gives
/// its credit back only once a server has it. An HTTP server skips an empty
/// line before a request (RFC 9112, 2.2).
const NOTHING: &[u8] = b"\r\n";

/// Why a port was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum PortError {
    /// None of the sessions listens on it.
    #[error("no session listens on that port")]
    NotListening,

    /// The host is not connected, or did not answer.
    #[error("the host is not connected")]
    Offline,

    /// The phone has no port to listen on.
    #[error("the phone has no free port")]
    NoFreePort,
}

/// A session's port, open at the phone's loopback until it is closed or
/// dropped.
#[derive(Debug, uniffi::Object)]
pub struct OpenPort {
    session: u64,
    local: u16,
    serving: AbortHandle,
}

#[uniffi::export]
impl OpenPort {
    /// The session that listens on it.
    pub fn session(&self) -> u64 {
        self.session
    }

    /// The number it has on the phone.
    pub fn local(&self) -> u16 {
        self.local
    }

    /// Stops listening, and ends every connection made to it.
    pub fn close(&self) {
        self.serving.abort();
    }
}

impl Drop for OpenPort {
    fn drop(&mut self) {
        self.close();
    }
}

/// Opens `port` of the first of `sessions` that listens on it, on the host the
/// app calls `host`.
#[uniffi::export]
pub async fn open_port(
    host: String,
    sessions: Vec<u64>,
    port: u16,
) -> Result<Arc<OpenPort>, PortError> {
    // JavaScript polls this outside the runtime.
    let opening = RUNTIME.spawn(async move {
        let connection = OPEN.open(&host).ok_or(PortError::Offline)?;
        let session = tokio::time::timeout(ANSWER, listening(&connection, &sessions, port))
            .await
            .map_err(|_| PortError::Offline)??;
        let listener = listen(port).await?;
        let local = listener
            .local_addr()
            .map_err(|_| PortError::NoFreePort)?
            .port();
        let serving = tokio::spawn(serve(listener, host, session, port)).abort_handle();
        Ok(Arc::new(OpenPort {
            session,
            local,
            serving,
        }))
    });
    opening.await.unwrap_or(Err(PortError::Offline))
}

/// The first of `sessions` that listens on `port`. All are asked at once, so
/// the host looks at its processes once for them all.
async fn listening(connection: &Connection, sessions: &[u64], port: u16) -> Result<u64, PortError> {
    let mut asked = Vec::with_capacity(sessions.len());
    for session in sessions {
        let stream = PortStream::open(connection, *session, port).ok_or(PortError::Offline)?;
        stream.write(NOTHING);
        asked.push((*session, stream));
    }
    for (session, stream) in &mut asked {
        match stream.reached().await {
            Some(true) => return Ok(*session),
            Some(false) => {}
            None => return Err(PortError::Offline),
        }
    }
    Err(PortError::NotListening)
}

/// A listener on loopback, at `port` when it is free here.
async fn listen(port: u16) -> Result<TcpListener, PortError> {
    if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
        return Ok(listener);
    }
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| PortError::NoFreePort)
}

/// Carries what connects to `listener` to `session`'s port, until nothing has
/// been connected for [`IDLE`].
async fn serve(listener: TcpListener, host: String, session: u64, port: u16) {
    let mut carried = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((socket, _)) = accepted else {
                    // The phone is out of sockets, or this one was given up.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let stream = OPEN
                    .open(&host)
                    .and_then(|connection| PortStream::open(&connection, session, port));
                if let Some(stream) = stream {
                    carried.spawn(carry(socket, stream));
                }
            }
            Some(_) = carried.join_next() => {}
            () = tokio::time::sleep(IDLE), if carried.is_empty() => return,
        }
    }
}

/// Carries one connection until either side ends it.
async fn carry(socket: TcpStream, stream: PortStream) {
    let _ = socket.set_nodelay(true);
    let (mut from_page, mut to_page) = socket.into_split();
    let PortStream { sending, incoming } = stream;
    let up = async {
        let mut bytes = vec![0; READ];
        loop {
            sending.down_to(MOST_WAITING).await;
            match from_page.read(&mut bytes).await {
                // It sends no more, and what it sent still goes.
                Ok(0) => return sending.down_to(0).await,
                Ok(read) if sending.write(&bytes[..read]) => {}
                _ => return,
            }
        }
    };
    let mut incoming = incoming;
    let down = async {
        while let Some(next) = incoming.next().await {
            match next {
                Incoming::Data(bytes) => {
                    if to_page.write_all(&bytes).await.is_err() {
                        return;
                    }
                    sending.taken(bytes.len());
                }
                Incoming::Ended(_) => {
                    let _ = to_page.shutdown().await;
                    return;
                }
                // Only what follows a terminal is told these.
                Incoming::State(_) | Incoming::History(_) => {}
            }
        }
    };
    tokio::select! {
        () = up => {}
        () = down => {}
    }
}

/// One `sessions:port` stream, which closes when it is dropped.
struct PortStream {
    sending: Sending,
    incoming: Receiver<Incoming>,
}

/// Its sending half, which closes it.
struct Sending {
    stream: u64,
    connection: Weak<Shared>,
    /// Told each time the host gives credit.
    credited: Arc<Notify>,
}

impl PortStream {
    /// `None` when the connection has ended.
    fn open(connection: &Connection, session: u64, port: u16) -> Option<Self> {
        let params = to_payload(&SessionPortOpen { id: session, port }).ok()?;
        let connection = connection.shared();
        let (stream, incoming, credited) = connection.upgrade()?.with(|router| {
            let channel = SessionPortForward::NAME.to_owned();
            let (stream, incoming) = router.open_stream(channel, params).ok()?;
            Some((stream, incoming, router.credited(stream)?))
        })??;
        Some(Self {
            sending: Sending {
                stream,
                connection,
                credited,
            },
            incoming,
        })
    }

    fn write(&self, bytes: &[u8]) -> bool {
        self.sending.write(bytes)
    }

    /// Whether the host opened it, once something was written to it. `None`
    /// when the connection ended first.
    async fn reached(&mut self) -> Option<bool> {
        tokio::select! {
            () = self.sending.credited.notified() => Some(true),
            next = self.incoming.next() => match next? {
                Incoming::Ended(StreamEnd::Closed { reason }) => Some(reason.is_none()),
                Incoming::Ended(_) => None,
                Incoming::Data(_) | Incoming::State(_) | Incoming::History(_) => Some(true),
            },
        }
    }
}

impl Sending {
    fn with<T>(&self, act: impl FnOnce(&mut crate::router::Router) -> T) -> Option<T> {
        self.connection.upgrade()?.with(act)
    }

    /// False when it has ended.
    fn write(&self, bytes: &[u8]) -> bool {
        self.with(|router| router.write(self.stream, bytes))
            .unwrap_or(false)
    }

    /// `bytes` of what the host sent are in the page's hands.
    fn taken(&self, bytes: usize) {
        self.with(|router| router.taken(self.stream, bytes));
    }

    /// Waits until no more than `most` is still to go.
    async fn down_to(&self, most: usize) {
        while self
            .with(|router| router.waiting(self.stream))
            .is_some_and(|waiting| waiting > most)
        {
            self.credited.notified().await;
        }
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        self.with(|router| router.abandon_stream(self.stream));
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::message::{Message, StreamClose, StreamCredit, StreamData};
    use floti_protocol::{Bytes, channel::from_payload};

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(30);

    /// The host's side of an open connection, answered by hand.
    struct Host {
        name: &'static str,
        connection: Arc<Connection>,
    }

    impl Host {
        /// One the app calls `name`: the registry is the process's, so each
        /// test has its own.
        fn named(name: &'static str) -> Self {
            let connection = Connection::opened();
            OPEN.made(name, Arc::downgrade(&connection));
            Self { name, connection }
        }

        /// The next message the phone sends.
        async fn next(&self) -> Message {
            let sent = async {
                loop {
                    let shared = self.connection.shared().upgrade().unwrap();
                    if let Some(message) = shared.with(|router| router.next_message()).unwrap() {
                        return message;
                    }
                    tokio::task::yield_now().await;
                }
            };
            tokio::time::timeout(PATIENCE, sent)
                .await
                .expect("the phone sends something more")
        }

        /// The stream opened next, and the session and port it names.
        async fn opened(&self) -> (u64, u64, u16) {
            loop {
                if let Message::StreamOpen(open) = self.next().await {
                    let named: SessionPortOpen = from_payload(&open.params).unwrap();
                    return (open.stream, named.id, named.port);
                }
            }
        }

        fn say(&self, message: Message) {
            let shared = self.connection.shared().upgrade().unwrap();
            shared
                .with(|router| router.receive(message))
                .unwrap()
                .unwrap();
        }

        fn refuse(&self, stream: u64) {
            let reason = Some("No process listens there.".to_owned());
            self.say(Message::StreamClose(StreamClose { stream, reason }));
        }

        fn credit(&self, stream: u64, bytes: u64) {
            self.say(Message::StreamCredit(StreamCredit { stream, bytes }));
        }
    }

    #[tokio::test]
    async fn the_first_of_the_sessions_that_listens_is_the_one() {
        let host = Host::named("first that listens");
        let sessions = [4, 9, 2];
        let asking = listening(&host.connection, &sessions, 5173);
        let answering = async {
            let mut streams = Vec::new();
            for session in sessions {
                let (stream, id, port) = host.opened().await;
                assert_eq!((id, port), (session, 5173));
                streams.push(stream);
            }
            // The last answers first, and the one before it has its say.
            host.credit(streams[2], 2);
            host.refuse(streams[0]);
            host.credit(streams[1], 2);
        };
        assert_eq!(tokio::join!(asking, answering).0, Ok(9));
    }

    #[tokio::test]
    async fn a_port_nobody_listens_on_and_a_host_that_is_away_are_told_apart() {
        let host = Host::named("nobody listens");
        let refusing = async {
            let (stream, ..) = host.opened().await;
            host.refuse(stream);
        };
        let asked = tokio::join!(listening(&host.connection, &[1], 5173), refusing).0;
        assert_eq!(asked, Err(PortError::NotListening));
        let none = listening(&host.connection, &[], 5173).await;
        assert_eq!(none, Err(PortError::NotListening));

        let leaving = async {
            host.opened().await;
            host.connection.close().await;
        };
        let asked = tokio::join!(listening(&host.connection, &[1], 5173), leaving).0;
        assert_eq!(asked, Err(PortError::Offline));
        let away = open_port("nobody".to_owned(), vec![1], 5173).await;
        assert_eq!(away.unwrap_err(), PortError::Offline);
    }

    #[tokio::test]
    async fn it_listens_on_loopback_and_on_another_number_where_its_own_is_taken() {
        let first = listen(0).await.unwrap().local_addr().unwrap();
        assert!(first.ip().is_loopback());
        let taken = listen(0).await.unwrap();
        let port = taken.local_addr().unwrap().port();
        let other = listen(port).await.unwrap().local_addr().unwrap();
        assert!(other.ip().is_loopback());
        assert_ne!(other.port(), port);
    }

    #[tokio::test]
    async fn each_connection_is_carried_both_ways_until_the_page_leaves_it() {
        let host = Host::named("both ways");
        let listener = listen(0).await.unwrap();
        let at = listener.local_addr().unwrap();
        let serving = tokio::spawn(serve(listener, host.name.to_owned(), 7, 5173));
        let mut page = TcpStream::connect(at).await.unwrap();
        page.write_all(b"GET /").await.unwrap();
        let (stream, id, port) = host.opened().await;
        assert_eq!((id, port), (7, 5173));
        let Message::StreamData(sent) = host.next().await else {
            panic!("the request goes to the host");
        };
        assert_eq!((sent.stream, &sent.data.0[..]), (stream, &b"GET /"[..]));

        let data = Bytes(b"hello".to_vec());
        host.say(Message::StreamData(StreamData { stream, data }));
        let mut answer = [0; 5];
        page.read_exact(&mut answer).await.unwrap();
        assert_eq!(&answer, b"hello");
        assert!(matches!(host.next().await, Message::StreamCredit(credit) if credit.bytes == 5));

        drop(page);
        assert!(matches!(host.next().await, Message::StreamClose(close) if close.stream == stream));
        serving.abort();
    }

    #[tokio::test]
    async fn a_page_that_sends_more_than_the_host_takes_waits() {
        let host = Host::named("more than it takes");
        let stream = PortStream::open(&host.connection, 7, 5173).unwrap();
        assert!(stream.write(&vec![1; 2 * MOST_WAITING + 1]));
        // What the first credit allows goes, and the rest waits for more.
        let (number, ..) = host.opened().await;
        let shared = host.connection.shared().upgrade().unwrap();
        let mut gone = 0;
        while let Some(message) = shared.with(|router| router.next_message()).unwrap() {
            if let Message::StreamData(data) = message {
                gone += data.data.0.len();
            }
        }
        assert_eq!(gone, MOST_WAITING);
        let mut room = Box::pin(stream.sending.down_to(MOST_WAITING));
        assert!(at_once(&mut room).is_none());
        host.credit(number, 1);
        while shared
            .with(|router| router.next_message())
            .unwrap()
            .is_some()
        {}
        assert!(at_once(&mut room).is_some());
    }

    /// What `future` comes to without waiting.
    fn at_once<F: Future + Unpin>(future: &mut F) -> Option<F::Output> {
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        match std::pin::Pin::new(future).poll(&mut context) {
            std::task::Poll::Ready(output) => Some(output),
            std::task::Poll::Pending => None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn it_closes_by_itself_once_nothing_was_connected_for_a_while() {
        let listener = listen(0).await.unwrap();
        let start = tokio::time::Instant::now();
        serve(listener, "nobody".to_owned(), 7, 5173).await;
        assert_eq!(start.elapsed(), IDLE);
    }

    #[tokio::test]
    async fn closing_it_ends_its_connections_and_nothing_listens() {
        let host = Host::named("closing");
        let listener = listen(0).await.unwrap();
        let at = listener.local_addr().unwrap();
        let serving = tokio::spawn(serve(listener, host.name.to_owned(), 7, 5173));
        let port = OpenPort {
            session: 7,
            local: at.port(),
            serving: serving.abort_handle(),
        };
        let mut page = TcpStream::connect(at).await.unwrap();
        let (stream, ..) = host.opened().await;
        port.close();
        assert!(serving.await.unwrap_err().is_cancelled());
        assert!(matches!(host.next().await, Message::StreamClose(close) if close.stream == stream));
        // Ended or reset, it gives nothing more.
        assert!(!matches!(page.read(&mut [0; 1]).await, Ok(read) if read > 0));
        assert!(TcpStream::connect(at).await.is_err());
    }
}
