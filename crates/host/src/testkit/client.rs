//! A protocol client for the host's tests: it connects on the local socket,
//! runs the Noise handshake as the testkit's device, pinned to the host's key,
//! which is all it takes to be served, says `hello`, makes typed requests and reads session
//! terminals, granting credit back as it reads, as a real client would.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use floti_protocol::channel::{RequestChannel, from_payload, to_payload};
use floti_protocol::channels::sessions::{SessionStreamOpen, SessionTerminal, TerminalFollow};
use floti_protocol::message::{
    ClientInfo, ClientKind, ErrorCode, ErrorReply, Hello, Request, Restart, RestartAsk,
    RestartState, StreamCredit, StreamData, StreamOpen, Subscribe, TerminalState, Welcome,
};
use floti_protocol::{
    BackendId, Bytes, KeyedChannel, Message, PROTOCOL_VERSION, Payload, ProtocolVersion,
    StreamChannel,
};
use tokio::time::Instant;

use crate::client::{self, ClientError, Connection};
use crate::platform::socket::Endpoint;
use crate::server::host_public_key;

/// How long a test waits for anything before it fails, naming what it
/// waited for: the one bound every Rust test's waits share, the same 20 s as
/// `PATIENCE` in the TypeScript tests' `test/patience.ts` (docs/TESTING.md).
pub const PATIENCE: Duration = Duration::from_secs(20);

/// What `check` finds, polled until it finds something, for at most
/// [`PATIENCE`]; past that the test fails naming `what` it waited for.
pub async fn eventually<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(
            Instant::now() < deadline,
            "{what} did not happen within {PATIENCE:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// One client connection.
pub struct TestClient {
    connection: Connection,
    next_request: u64,
    /// Messages read while waiting for something else.
    pending: VecDeque<Message>,
    /// Every byte received on each stream.
    stream_bytes: HashMap<u64, Vec<u8>>,
    /// What the host told of each terminal it follows, not yet taken, each
    /// with how many bytes had come on the stream before it.
    states: HashMap<u64, VecDeque<(usize, TerminalState)>>,
    /// Each stream's terminal history so far, and whether that is all of it.
    histories: HashMap<u64, (Vec<u8>, bool)>,
    /// Streams the host closed, and why.
    closed_streams: HashMap<u64, Option<String>>,
    /// Whether the host has closed the connection.
    ended: bool,
    /// Whether it grants no credit for what it reads.
    withholding: bool,
    /// Credit withheld, per stream.
    owed: HashMap<u64, u64>,
    /// Credit the host granted back, per stream: how many of the bytes sent
    /// on it the host has taken.
    granted: HashMap<u64, u64>,
    pub welcome: Welcome,
}

impl TestClient {
    /// The backend a test that types into a plain shell launches on: the
    /// shell where the host has one, as a `floti host` started as its own
    /// process does (its default is Claude Code), and otherwise none, for a
    /// host in the test's process whose one backend is the fake agent.
    pub fn plain_backend(&self) -> Option<BackendId> {
        self.welcome
            .backends
            .iter()
            .find(|backend| backend.id.as_str() == "shell")
            .map(|backend| backend.id.clone())
    }

    /// Connects to the host at `endpoint` as the testkit's device, pinned to
    /// that host's key, and is welcomed with
    /// `capabilities`, retrying while the host is still starting.
    ///
    /// The host is the one [`RunningHost`](super::RunningHost) started, or
    /// one whose endpoint came from [`TestDirs::endpoint`](super::TestDirs)
    /// or was named to [`record_test_host`](super::record_test_host).
    pub async fn connect(endpoint: &Endpoint, capabilities: &[&str]) -> Self {
        let connection = Self::handshake_when_answering(endpoint).await;
        Self::over(connection, capabilities).await
    }

    /// [`Self::connect`], saying `hello` at `protocol` in place of this
    /// build's: a client of another release, such as one a protocol-1.x
    /// host welcomes.
    pub async fn connect_at(
        endpoint: &Endpoint,
        protocol: ProtocolVersion,
        capabilities: &[&str],
    ) -> Self {
        let connection = Self::handshake_when_answering(endpoint).await;
        Self::over_speaking(connection, None, ClientKind::Tui, protocol, capabilities).await
    }

    /// [`Self::connect`], as a phone.
    pub async fn connect_phone(endpoint: &Endpoint, capabilities: &[&str]) -> Self {
        let connection = Self::handshake_when_answering(endpoint).await;
        Self::over_speaking(
            connection,
            None,
            ClientKind::Phone,
            PROTOCOL_VERSION,
            capabilities,
        )
        .await
    }

    /// The handshake as the testkit's device, polled until the host at
    /// `endpoint` answers, for at most [`PATIENCE`].
    async fn handshake_when_answering(endpoint: &Endpoint) -> Connection {
        let data = super::data_folder_of(endpoint);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let waited = match host_public_key(&data) {
                Ok(Some(host)) => {
                    match client::connect(endpoint, super::test_device(), &host).await {
                        Ok(connection) => return connection,
                        Err(err @ ClientError::Unreachable { .. }) => err.to_string(),
                        Err(err) => {
                            panic!("the host at {endpoint} did not let the client in: {err}")
                        }
                    }
                }
                Ok(None) => format!("{} has no host key yet", data.display()),
                Err(err) => err.to_string(),
            };
            assert!(
                Instant::now() < deadline,
                "no host answered at {endpoint} within {PATIENCE:?}: {waited}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Connects to the running host at `endpoint` as a new device of its
    /// own, a key the host has never seen, named `name` in its `hello`, and
    /// is welcomed with `capabilities`. The host must already be answering,
    /// as it is once a [`connect`](Self::connect) to it has returned.
    pub async fn connect_as(endpoint: &Endpoint, name: &str, capabilities: &[&str]) -> Self {
        let device = Self::new_device();
        let connection = Self::handshake(endpoint, &device).await;
        Self::over_named(connection, Some(name), capabilities).await
    }

    /// A new device key, which no host has seen: for a test that connects
    /// as the same device more than once.
    pub fn new_device() -> floti_protocol::noise::KeyPair {
        floti_protocol::noise::KeyPair::generate().expect("make a device key")
    }

    /// The handshake with the running host at `endpoint` as `device`,
    /// holding the host to the key in its data folder.
    pub async fn handshake(
        endpoint: &Endpoint,
        device: &floti_protocol::noise::KeyPair,
    ) -> Connection {
        let data = super::data_folder_of(endpoint);
        let host = host_public_key(&data)
            .expect("read the host's key")
            .expect("the host has a key");
        client::connect(endpoint, device, &host)
            .await
            .unwrap_or_else(|err| panic!("the host at {endpoint} did not let the device in: {err}"))
    }

    /// Connects to the running host at `endpoint` as `device` and is
    /// welcomed with `capabilities`.
    pub async fn connect_device(
        endpoint: &Endpoint,
        device: &floti_protocol::noise::KeyPair,
        capabilities: &[&str],
    ) -> Self {
        let connection = Self::handshake(endpoint, device).await;
        Self::over(connection, capabilities).await
    }

    /// Connects to the running host at `endpoint` as `device` through its
    /// relay endpoint, as `floti connect` does for a client on another
    /// computer, and is welcomed with `capabilities`: the host takes it as
    /// on another computer.
    pub async fn connect_device_away(
        endpoint: &Endpoint,
        device: &floti_protocol::noise::KeyPair,
        capabilities: &[&str],
    ) -> Self {
        let data = super::data_folder_of(endpoint);
        let host = host_public_key(&data)
            .expect("read the host's key")
            .expect("the host has a key");
        let relay = endpoint.relay();
        let connection = client::connect(&relay, device, &host)
            .await
            .unwrap_or_else(|err| panic!("the host at {relay} did not let the device in: {err}"));
        Self::over(connection, capabilities).await
    }

    /// Says `hello` on `connection`, a handshake already done, and is
    /// welcomed with `capabilities`: for a test that connects as a device
    /// of its own.
    pub async fn over(connection: Connection, capabilities: &[&str]) -> Self {
        Self::over_named(connection, None, capabilities).await
    }

    /// [`Self::over`], giving `device_name` in its `hello`.
    pub async fn over_named(
        connection: Connection,
        device_name: Option<&str>,
        capabilities: &[&str],
    ) -> Self {
        Self::over_speaking(
            connection,
            device_name,
            ClientKind::Tui,
            PROTOCOL_VERSION,
            capabilities,
        )
        .await
    }

    /// [`Self::over_named`], saying `hello` at `protocol` as a client of
    /// `kind`.
    async fn over_speaking(
        connection: Connection,
        device_name: Option<&str>,
        kind: ClientKind,
        protocol: ProtocolVersion,
        capabilities: &[&str],
    ) -> Self {
        let mut client = Self {
            connection,
            next_request: 1,
            pending: VecDeque::new(),
            stream_bytes: HashMap::new(),
            states: HashMap::new(),
            histories: HashMap::new(),
            closed_streams: HashMap::new(),
            ended: false,
            withholding: false,
            owed: HashMap::new(),
            granted: HashMap::new(),
            welcome: Welcome {
                protocol,
                host_version: String::new(),
                capabilities: Vec::new(),
                backends: Vec::new(),
                away: false,
                device: None,
                computer: None,
            },
        };
        client
            .send(&Message::Hello(Hello {
                protocol,
                client: ClientInfo {
                    name: "floti host tests".to_owned(),
                    kind,
                    device_name: device_name.map(str::to_owned),
                },
                capabilities: capabilities.iter().map(|name| (*name).to_owned()).collect(),
            }))
            .await;
        match client.next(PATIENCE).await {
            Some(Message::Welcome(welcome)) => client.welcome = welcome,
            other => panic!("the host did not welcome the client: {other:?}"),
        }
        client
    }

    /// Sends `restartAsk`, or with `restart` the `restart` frame, in place
    /// of `hello` to the running host at `endpoint`, as the testkit's
    /// device, and returns its answer once the host has closed the
    /// connection.
    pub async fn restart_frame(endpoint: &Endpoint, restart: bool) -> RestartState {
        let mut connection = Self::handshake(endpoint, super::test_device()).await;
        let client = ClientInfo {
            name: "floti host tests".to_owned(),
            kind: ClientKind::Desktop,
            device_name: None,
        };
        let frame = if restart {
            Message::Restart(Restart { client })
        } else {
            Message::RestartAsk(RestartAsk { client })
        };
        connection.send(&frame).await.expect("send a restart frame");
        let answer = match tokio::time::timeout(PATIENCE, connection.next()).await {
            Ok(Ok(Some(Message::RestartState(state)))) => state,
            other => panic!("the host did not answer the restart frame: {other:?}"),
        };
        match tokio::time::timeout(PATIENCE, connection.next()).await {
            Ok(Ok(None) | Err(_)) => {}
            other => panic!("the host did not close the connection after its answer: {other:?}"),
        }
        answer
    }

    /// The key the host proved in the handshake.
    pub fn host_key(&self) -> floti_protocol::noise::PublicKey {
        self.connection.host_key()
    }

    /// Sends one message, sealed.
    pub async fn send(&mut self, message: &Message) {
        self.connection
            .send(message)
            .await
            .expect("write to the host");
    }

    /// Makes a request on `C` and waits for its answer.
    pub async fn request<C: RequestChannel>(
        &mut self,
        request: &C::Request,
    ) -> Result<C::Response, ErrorReply> {
        let payload = to_payload(request).expect("encode a request");
        self.request_on(C::NAME, payload).await.map(|answer| {
            from_payload(&answer).unwrap_or_else(|why| panic!("`{}` answered with {why}", C::NAME))
        })
    }

    /// Makes a request on `channel` with `payload`, whatever its type, and
    /// waits for its answer.
    pub async fn request_on(
        &mut self,
        channel: &str,
        payload: Payload,
    ) -> Result<Payload, ErrorReply> {
        let id = self.send_request(channel, payload).await;
        self.answer_to(id, channel).await
    }

    /// Makes a request on `channel` with `payload` without waiting for its
    /// answer, which [`answer_to`](Self::answer_to) waits for by the id this
    /// returns: for a request answered later, while the test does something
    /// else.
    pub async fn send_request(&mut self, channel: &str, payload: Payload) -> u64 {
        let id = self.next_request;
        self.next_request += 1;
        self.send(&Message::Request(Request {
            id,
            channel: channel.to_owned(),
            payload,
        }))
        .await;
        id
    }

    /// Waits for the answer to request `id`, made on `channel`.
    pub async fn answer_to(&mut self, id: u64, channel: &str) -> Result<Payload, ErrorReply> {
        let found = self
            .wait_for(
                &format!("an answer to `{channel}`"),
                |message| match message {
                    Message::Response(response) => response.id == id,
                    Message::Error(error) => error.id == id,
                    _ => false,
                },
            )
            .await;
        match found {
            Message::Response(response) => Ok(response.payload),
            Message::Error(error) => Err(error),
            _ => unreachable!(),
        }
    }

    /// Subscribes to `channel` as `subscription` and waits for how the host
    /// starts it: a snapshot, or a subscription error. A channel without
    /// state sends neither, so this is for one that carries state or is
    /// refused.
    pub async fn subscribe_on(&mut self, subscription: u64, channel: &str) -> Message {
        self.subscribe_quietly(subscription, channel).await;
        self.wait_for(
            &format!("the start of a subscription to `{channel}`"),
            |message| match message {
                Message::Snapshot(snapshot) => snapshot.subscription == subscription,
                Message::SubscriptionError(error) => error.subscription == subscription,
                _ => false,
            },
        )
        .await
    }

    /// Subscribes to `channel` as `subscription` without waiting for
    /// anything.
    pub async fn subscribe_quietly(&mut self, subscription: u64, channel: &str) {
        self.send(&Message::Subscribe(Subscribe {
            subscription,
            channel: channel.to_owned(),
            key: None,
        }))
        .await;
    }

    /// Subscribes to `C`'s topic `key` as `subscription` and waits for how
    /// the host starts it: a snapshot, or a subscription error.
    pub async fn subscribe_keyed<C: KeyedChannel>(
        &mut self,
        subscription: u64,
        key: &C::Key,
    ) -> Message {
        self.send(&Message::Subscribe(Subscribe {
            subscription,
            channel: C::NAME.to_owned(),
            key: Some(to_payload(key).expect("encode a key")),
        }))
        .await;
        self.wait_for(
            &format!("the start of a subscription to a topic of `{}`", C::NAME),
            |message| match message {
                Message::Snapshot(snapshot) => snapshot.subscription == subscription,
                Message::SubscriptionError(error) => error.subscription == subscription,
                _ => false,
            },
        )
        .await
    }

    /// Opens `channel` as stream `stream` with `params`, whatever their type.
    pub async fn open_on(&mut self, stream: u64, channel: &str, params: Payload) {
        self.send(&Message::StreamOpen(StreamOpen {
            stream,
            channel: channel.to_owned(),
            params,
        }))
        .await;
    }

    /// Waits for the host to close `stream`, and says why it did.
    pub async fn wait_stream_closed(&mut self, stream: u64) -> Option<String> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(reason) = self.closed_streams.get(&stream) {
                return reason.clone();
            }
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero() && self.pump(left).await,
                "the host did not close stream {stream} within {PATIENCE:?}"
            );
        }
    }

    /// The state of the channel `name`, followed as `subscription`, once
    /// `wanted` accepts it: as it is when the subscription starts, or by the
    /// first event after that. What was just done may be told only by the
    /// next event. Panics as [`event_on`](Self::event_on) does.
    pub async fn state_on<T: serde::de::DeserializeOwned>(
        &mut self,
        subscription: u64,
        name: &str,
        what: &str,
        wanted: impl Fn(&T) -> bool,
    ) -> T {
        let now: T = match self.subscribe_on(subscription, name).await {
            Message::Snapshot(snapshot) => from_payload(&snapshot.state).expect("the state"),
            other => panic!("{name} starts with a snapshot, not {other:?}"),
        };
        if wanted(&now) {
            return now;
        }
        self.event_on(subscription, what, wanted).await
    }

    /// The first event on `subscription` that `wanted` accepts, decoded,
    /// leaving every other message for later; panics naming `what` when none
    /// comes within [`PATIENCE`].
    pub async fn event_on<T: serde::de::DeserializeOwned>(
        &mut self,
        subscription: u64,
        what: &str,
        wanted: impl Fn(&T) -> bool,
    ) -> T {
        let found = self
            .wait_for(what, |message| match message {
                Message::Event(event) if event.subscription == subscription => {
                    from_payload::<T>(&event.payload).is_ok_and(|event| wanted(&event))
                }
                _ => false,
            })
            .await;
        match found {
            Message::Event(event) => from_payload(&event.payload).expect("decoded once already"),
            _ => unreachable!(),
        }
    }

    /// The first message other than stream traffic that `wanted` accepts,
    /// leaving the rest for later; panics naming `what` when none comes
    /// within [`PATIENCE`].
    async fn wait_for(&mut self, what: &str, wanted: impl Fn(&Message) -> bool) -> Message {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(index) = self.pending.iter().position(&wanted) {
                return self.pending.remove(index).expect("the message just found");
            }
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(self.pump(left).await, "no {what} within {PATIENCE:?}");
        }
    }

    /// Opens a terminal on session `id` as stream `stream`.
    pub async fn attach(&mut self, stream: u64, id: u64) {
        self.send(&Message::StreamOpen(StreamOpen {
            stream,
            channel: SessionTerminal::NAME.to_owned(),
            params: to_payload(&SessionStreamOpen {
                id,
                watch: false,
                follow: None,
            })
            .expect("encode stream params"),
        }))
        .await;
    }

    /// Opens a watch-only terminal on session `id` as stream `stream`: the
    /// screen and live output come, and nothing sent reaches the session.
    pub async fn watch(&mut self, stream: u64, id: u64) {
        self.send(&Message::StreamOpen(StreamOpen {
            stream,
            channel: SessionTerminal::NAME.to_owned(),
            params: to_payload(&SessionStreamOpen {
                id,
                watch: true,
                follow: None,
            })
            .expect("encode stream params"),
        }))
        .await;
    }

    /// [`Self::attach`], following the terminal as `follow` says.
    pub async fn follow(&mut self, stream: u64, id: u64, follow: TerminalFollow) {
        let open = SessionStreamOpen {
            id,
            watch: false,
            follow: Some(follow),
        };
        self.open_on(
            stream,
            SessionTerminal::NAME,
            to_payload(&open).expect("encode stream params"),
        )
        .await;
    }

    /// The next thing the host tells of the terminal followed on `stream`,
    /// with how many bytes came on the stream before it; panics when none
    /// comes within [`PATIENCE`].
    pub async fn next_state(&mut self, stream: u64) -> (usize, TerminalState) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(state) = self.states.get_mut(&stream).and_then(VecDeque::pop_front) {
                return state;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero() && self.pump(left).await,
                "nothing was told of the terminal on stream {stream} within {PATIENCE:?}"
            );
        }
    }

    /// The whole history that follows the visible screen on `stream`, once its
    /// last piece has come; panics when it does not within [`PATIENCE`].
    pub async fn read_history(&mut self, stream: u64) -> Vec<u8> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some((history, true)) = self.histories.get(&stream) {
                return history.clone();
            }
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero() && self.pump(left).await,
                "the history on stream {stream} did not end within {PATIENCE:?}"
            );
        }
    }

    /// Types `bytes` into the session on `stream`.
    pub async fn type_into(&mut self, stream: u64, bytes: &[u8]) {
        self.send(&Message::StreamData(StreamData {
            stream,
            data: Bytes(bytes.to_vec()),
        }))
        .await;
    }

    /// Every byte received on `stream` once `done` accepts them, waiting up
    /// to [`PATIENCE`]; panics showing what came when it never does.
    pub async fn read_stream_until(
        &mut self,
        stream: u64,
        done: impl Fn(&[u8]) -> bool,
    ) -> Vec<u8> {
        let deadline = Instant::now() + PATIENCE;
        // Checked in place and copied once: a copy per message would make
        // reading a large stream cost the square of its length.
        while !done(self.stream_bytes(stream)) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !self.pump(left).await {
                panic!(
                    "stream {stream} did not show what was expected within {PATIENCE:?}; it had: {:?}",
                    String::from_utf8_lossy(self.stream_bytes(stream))
                );
            }
        }
        self.stream_bytes(stream).to_vec()
    }

    /// Waits up to [`PATIENCE`] for more bytes on `stream`, granting credit
    /// for what it reads unless it is withholding it; panics when none come.
    pub async fn read_more(&mut self, stream: u64) {
        let had = self.stream_bytes(stream).len();
        let deadline = Instant::now() + PATIENCE;
        while self.stream_bytes(stream).len() == had {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero() && self.pump(left).await,
                "stream {stream} had nothing more within {PATIENCE:?} after {had} bytes"
            );
        }
    }

    /// From now on, grants no credit for what it reads, as a client on a
    /// link too slow to keep up: the host may send it only the credit it
    /// already has.
    pub fn withhold_credit(&mut self) {
        self.withholding = true;
    }

    /// Grants every byte it read while withholding credit, and grants as it
    /// reads from then on.
    pub async fn grant_withheld(&mut self) {
        self.withholding = false;
        let owed: Vec<(u64, u64)> = self.owed.drain().collect();
        for (stream, bytes) in owed {
            self.send(&Message::StreamCredit(StreamCredit { stream, bytes }))
                .await;
        }
    }

    /// Waits up to [`PATIENCE`] for the host to grant back credit for at
    /// least `bytes` of what was sent on `stream`: it has taken them, so a
    /// stream being opened is open. Panics when it does not.
    pub async fn wait_granted(&mut self, stream: u64, bytes: u64) {
        let deadline = Instant::now() + PATIENCE;
        while self.granted.get(&stream).copied().unwrap_or(0) < bytes {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero() && self.pump(left).await,
                "the host did not take {bytes} bytes on stream {stream} within {PATIENCE:?}"
            );
        }
    }

    /// Every byte received on `stream` so far.
    pub fn stream_bytes(&self, stream: u64) -> &[u8] {
        self.stream_bytes.get(&stream).map_or(&[], Vec::as_slice)
    }

    /// Whether the answer to request `id` has arrived among what was read
    /// so far, without reading more.
    pub fn has_answer(&self, id: u64) -> bool {
        self.pending.iter().any(|message| match message {
            Message::Response(response) => response.id == id,
            Message::Error(error) => error.id == id,
            _ => false,
        })
    }

    /// Whether the host closed `stream`, and why.
    pub fn stream_closed(&self, stream: u64) -> Option<&Option<String>> {
        self.closed_streams.get(&stream)
    }

    /// The next message other than stream traffic, within `timeout`.
    pub async fn next(&mut self, timeout: Duration) -> Option<Message> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(message) = self.pending.pop_front() {
                return Some(message);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !self.pump(left).await {
                return None;
            }
        }
    }

    /// Waits for the host to close the connection.
    pub async fn wait_closed(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while !self.ended {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            self.pump(left).await;
        }
        true
    }

    /// Reads the next message to arrive within `timeout` and files it. False
    /// when nothing came or the connection has ended.
    async fn pump(&mut self, timeout: Duration) -> bool {
        if self.ended {
            return false;
        }
        let message = match tokio::time::timeout(timeout, self.connection.next()).await {
            Err(_) => return false,
            Ok(Ok(Some(message))) => message,
            Ok(Ok(None)) => {
                self.ended = true;
                return false;
            }
            Ok(Err(err @ (ClientError::Protocol(_) | ClientError::Session(_)))) => {
                panic!("the host sent what a client cannot read: {err}")
            }
            Ok(Err(_)) => {
                self.ended = true;
                return false;
            }
        };
        match message {
            Message::StreamData(data) => {
                let len = data.data.0.len() as u64;
                self.stream_bytes
                    .entry(data.stream)
                    .or_default()
                    .extend_from_slice(&data.data.0);
                self.took(data.stream, len).await;
            }
            Message::TerminalState(state) => {
                let before = self.stream_bytes(state.stream).len();
                self.states
                    .entry(state.stream)
                    .or_default()
                    .push_back((before, state));
            }
            Message::TerminalHistory(piece) => {
                let (history, ended) = self.histories.entry(piece.stream).or_default();
                history.extend_from_slice(&piece.data.0);
                *ended = piece.last;
                self.took(piece.stream, piece.data.0.len() as u64).await;
            }
            Message::StreamClose(close) => {
                self.closed_streams.insert(close.stream, close.reason);
            }
            Message::StreamCredit(credit) => {
                *self.granted.entry(credit.stream).or_default() += credit.bytes;
            }
            other => self.pending.push_back(other),
        }
        true
    }

    /// Grants back the credit `len` bytes on `stream` took, or owes it while
    /// withholding.
    async fn took(&mut self, stream: u64, len: u64) {
        if self.withholding {
            *self.owed.entry(stream).or_default() += len;
        } else {
            self.send(&Message::StreamCredit(StreamCredit { stream, bytes: len }))
                .await;
        }
    }
}

/// Whether `error` is the host refusing an unserved channel, naming it.
pub fn names_unserved_channel(error: &ErrorReply, channel: &str) -> bool {
    error.code == ErrorCode::Unavailable
        && error.channel == channel
        && error.message.contains(&format!("`{channel}`"))
}
