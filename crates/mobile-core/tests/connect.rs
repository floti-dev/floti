//! The core against a real isolated host, through an SSH server on loopback
//! that runs `floti connect` (`support`). The keystore is a P-256 key in
//! memory that answers in DER, as the OS's do.

mod add_key;
mod door;
mod ports;
mod push;
mod support;

use std::sync::Arc;

use floti_host::testkit::PATIENCE;
use floti_mobile_core::{
    BytesAt, CloseReason, ConnectError, ConnectOptions, Connected, Connection, ConnectionListener,
    ConnectionState, LastWay, ListenerError, Packed, Pins, Reach, RequestError, Route, SignError,
    SnapshotCame, SshSigner, StepTimes, StreamEnd, StreamListener, SubscriptionEnd,
    SubscriptionListener, TerminalKey, TerminalKind, TerminalListener, authorized_key,
    new_device_key, terminal_held,
};
use floti_route::testkit::Relay;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{DerSignature, SigningKey};
use russh::keys::HashAlg;
use serde_json::{Value, json};
use support::{Behaviour, World};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// What a listener was told, in order.
struct Told<T>(UnboundedReceiver<T>);

impl<T: std::fmt::Debug> Told<T> {
    async fn next(&mut self) -> T {
        tokio::time::timeout(PATIENCE, self.0.recv())
            .await
            .expect("the listener is told something more")
            .expect("the listener is still held")
    }

    /// The next one `wanted` finds something in.
    async fn until<F>(&mut self, wanted: impl Fn(&T) -> Option<F>) -> F {
        loop {
            if let Some(found) = wanted(&self.next().await) {
                return found;
            }
        }
    }
}

/// Passes on what it is told.
struct Tells<T>(UnboundedSender<T>);

impl<T> Tells<T> {
    fn new() -> (Arc<Self>, Told<T>) {
        let (tell, told) = unbounded_channel();
        (Arc::new(Self(tell)), Told(told))
    }

    /// A test that has stopped listening is told nothing.
    fn tell(&self, what: T) -> Result<(), ListenerError> {
        let _ = self.0.send(what);
        Ok(())
    }
}

#[async_trait::async_trait]
impl ConnectionListener for Tells<ConnectionState> {
    async fn state_changed(&self, state: ConnectionState) -> Result<(), ListenerError> {
        self.tell(state)
    }
}

#[derive(Debug, PartialEq)]
enum Followed {
    Snapshot(Value),
    Event(Value),
    Missed,
    Ended(SubscriptionEnd),
}

#[async_trait::async_trait]
impl SubscriptionListener for Tells<Followed> {
    async fn snapshot(
        &self,
        state: Packed,
        came: Option<SnapshotCame>,
    ) -> Result<(), ListenerError> {
        if let Some(came) = came {
            assert!(came.bytes > 0 && came.first_at_ms <= came.whole_at_ms);
        }
        self.tell(Followed::Snapshot(state.json.parse().unwrap()))
    }

    async fn event(&self, payload: Packed) -> Result<(), ListenerError> {
        self.tell(Followed::Event(payload.json.parse().unwrap()))
    }

    async fn missed(&self) -> Result<(), ListenerError> {
        self.tell(Followed::Missed)
    }

    async fn ended(&self, reason: SubscriptionEnd) -> Result<(), ListenerError> {
        self.tell(Followed::Ended(reason))
    }
}

/// Passes on a subscription's events alone, as they were packed.
#[async_trait::async_trait]
impl SubscriptionListener for Tells<Packed> {
    async fn snapshot(
        &self,
        _state: Packed,
        _came: Option<SnapshotCame>,
    ) -> Result<(), ListenerError> {
        Ok(())
    }

    async fn event(&self, payload: Packed) -> Result<(), ListenerError> {
        self.tell(payload)
    }

    async fn missed(&self) -> Result<(), ListenerError> {
        Ok(())
    }

    async fn ended(&self, _reason: SubscriptionEnd) -> Result<(), ListenerError> {
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
enum Streamed {
    Data(Vec<u8>),
    Ended(StreamEnd),
}

#[async_trait::async_trait]
impl StreamListener for Tells<Streamed> {
    async fn data(&self, bytes: Vec<u8>) -> Result<(), ListenerError> {
        self.tell(Streamed::Data(bytes))
    }

    async fn ended(&self, reason: StreamEnd) -> Result<(), ListenerError> {
        self.tell(Streamed::Ended(reason))
    }
}

/// A listener that throws at whatever it is given first.
struct Throws(Tells<StreamEnd>);

#[async_trait::async_trait]
impl StreamListener for Throws {
    async fn data(&self, _bytes: Vec<u8>) -> Result<(), ListenerError> {
        Err(ListenerError::Threw {
            reason: "no screen".to_owned(),
        })
    }

    async fn ended(&self, reason: StreamEnd) -> Result<(), ListenerError> {
        self.0.tell(reason)
    }
}

/// A phone: its keystore and its device key.
struct Phone {
    keystore: Arc<Keystore>,
    device_key: Vec<u8>,
}

struct Keystore(SigningKey);

#[async_trait::async_trait]
impl SshSigner for Keystore {
    async fn sign(&self, data: Vec<u8>) -> Result<Vec<u8>, SignError> {
        let signature: DerSignature = self.0.sign(&data);
        Ok(signature.as_bytes().to_vec())
    }
}

impl Phone {
    fn new(seed: u8) -> Self {
        Self {
            keystore: Arc::new(Keystore(SigningKey::from_slice(&[seed; 32]).unwrap())),
            device_key: new_device_key().unwrap(),
        }
    }

    fn public_point(&self) -> Vec<u8> {
        self.keystore
            .0
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec()
    }

    /// Adds the phone's key to the ones `world` lets in.
    fn install_on(&self, world: &World) {
        let line = authorized_key(&self.public_point(), "test phone").unwrap();
        std::fs::write(world.authorized_keys(), line).unwrap();
    }

    /// What connects to the SSH server at `port` on loopback.
    fn options(&self, port: u16, pins: Pins) -> ConnectOptions {
        ConnectOptions {
            reach: self.over_ssh(port, None),
            device_key: self.device_key.clone(),
            device_name: Some("test phone".to_owned()),
            capabilities: vec!["terminal".to_owned()],
            pins,
            host_id: None,
            last: LastWay::default(),
        }
    }

    /// The SSH server at `port` on loopback, or by `route`.
    fn over_ssh(&self, port: u16, route: Option<Route>) -> Reach {
        Reach::Ssh {
            host: "127.0.0.1".to_owned(),
            port,
            user: "me".to_owned(),
            public_point: self.public_point(),
            floti_path: None,
            route,
        }
    }

    /// A connection to make to the SSH server at `port` on loopback.
    fn connection(&self, port: u16, pins: Pins) -> (Arc<Connection>, Told<ConnectionState>) {
        self.connection_with(self.options(port, pins))
    }

    fn connection_with(&self, options: ConnectOptions) -> (Arc<Connection>, Told<ConnectionState>) {
        let (listener, states) = Tells::new();
        let signer = Arc::clone(&self.keystore) as Arc<dyn SshSigner>;
        (Connection::new(options, signer, listener), states)
    }

    async fn connect(
        &self,
        world: &World,
        pins: Pins,
    ) -> Result<(Arc<Connection>, Connected), ConnectError> {
        let (connection, _) = self.connection(world.ssh().port(), pins);
        let connected = connection.connect().await?;
        Ok((connection, connected))
    }
}

async fn request(connection: &Connection, channel: &str, payload: Value) -> Value {
    let answer = request_with(connection, channel, payload, Vec::new()).await;
    answer.json.parse().unwrap()
}

/// [`request`], with `bytes` in the payload, and the answer as it was packed.
async fn request_with(
    connection: &Connection,
    channel: &str,
    payload: Value,
    bytes: Vec<BytesAt>,
) -> Packed {
    let json = payload.to_string();
    connection
        .request(channel.to_owned(), Packed { json, bytes })
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_lists_the_hosts_sessions_and_connects_again_by_its_pins() {
    let world = World::start(0).await;
    let session = world.start_session("my project").await;
    let phone = Phone::new(1);
    phone.install_on(&world);

    let (first, connected) = phone.connect(&world, Pins::default()).await.unwrap();
    let Connected {
        pins,
        fingerprints,
        floti_path,
        way,
        welcome_json,
    } = connected;
    assert_eq!(floti_path, None);
    assert_eq!(way, LastWay::default());
    let received = first.received().bytes;
    assert!(received > 1_000, "{received}");
    let times = first.step_times();
    let StepTimes {
        lookup_ms,
        tcp_ms,
        key_exchange_ms,
        sign_in_ms,
        floti_ms,
        welcome_ms,
    } = times;
    let ssh = [lookup_ms, tcp_ms, key_exchange_ms, sign_in_ms];
    assert!(
        ssh.iter()
            .chain(&[floti_ms, welcome_ms])
            .all(Option::is_some),
        "{times:?}"
    );
    let welcome: Value = welcome_json.parse().unwrap();
    assert!(welcome["backends"].is_array(), "{welcome}");
    let listed = request(&first, "session:list", Value::Null).await;
    assert_eq!(listed[0]["id"], session.id);
    assert_eq!(listed[0]["cwd"], session.cwd);
    assert_eq!(
        pins.ssh_host_key,
        Some(world.ssh().key().to_openssh().unwrap())
    );
    assert_eq!(
        fingerprints.ssh_host_key,
        Some(world.ssh().key().fingerprint(HashAlg::Sha256).to_string())
    );
    let pinned = pins.floti_host_key.as_deref().unwrap();
    assert!(
        pinned.starts_with(&fingerprints.floti_host_key),
        "{fingerprints:?}"
    );
    first.close().await;

    let (again, connected) = phone.connect(&world, pins.clone()).await.unwrap();
    assert_eq!(connected.pins, pins);
    again.close().await;
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_the_server_does_not_know_is_refused() {
    let world = World::start(0).await;
    Phone::new(1).install_on(&world);
    let refused = Phone::new(2).connect(&world, Pins::default()).await;
    assert_eq!(
        refused.err(),
        Some(ConnectError::SshKeyRefused {
            at: "127.0.0.1".to_owned(),
            host_key: world.ssh().key().to_openssh().unwrap(),
            fingerprint: world.ssh().key().fingerprint(HashAlg::Sha256).to_string(),
        })
    );
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_or_a_host_with_another_key_than_the_pinned_one_is_refused() {
    let world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (
        connection,
        Connected {
            pins, fingerprints, ..
        },
    ) = phone.connect(&world, Pins::default()).await.unwrap();
    connection.close().await;

    let other_server = authorized_key(&Phone::new(3).public_point(), "").unwrap();
    let refused = phone
        .connect(
            &world,
            Pins {
                ssh_host_key: Some(other_server),
                ..pins.clone()
            },
        )
        .await;
    assert!(
        matches!(&refused, Err(ConnectError::SshHostKeyChanged { at, .. }) if at == "127.0.0.1"),
        "{:?}",
        refused.err()
    );

    let refused = phone
        .connect(
            &world,
            Pins {
                floti_host_key: Some("ab".repeat(32)),
                ..pins
            },
        )
        .await;
    assert_eq!(
        refused.err(),
        Some(ConnectError::HostKeyChanged {
            at: "127.0.0.1".to_owned(),
            pinned: "ab".repeat(8),
            offered: Some(fingerprints.floti_host_key),
        })
    );
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_does_not_prove_its_key_is_refused_whatever_key_it_names() {
    const NAMED: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
    let world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, Connected { pins, .. }) =
        phone.connect(&world, Pins::default()).await.unwrap();
    connection.close().await;

    for (named, offered) in [(Some(NAMED), Some("cd".repeat(8))), (None, None)] {
        world.ssh().behave(Behaviour::Impostor(named));
        let refused = phone.connect(&world, pins.clone()).await.err();
        let Some(ConnectError::HostKeyChanged {
            pinned,
            offered: now,
            ..
        }) = refused
        else {
            panic!("{refused:?}");
        };
        assert!(
            pins.floti_host_key.as_deref().unwrap().starts_with(&pinned),
            "{pinned}"
        );
        assert_eq!(now, offered);
    }
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_ends_the_login_has_not_refused_the_key() {
    let world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    world.ssh().behave(Behaviour::EndsLogin);
    let ended = phone.connect(&world, Pins::default()).await;
    assert_eq!(
        ended.err(),
        Some(ConnectError::Failed {
            at: "127.0.0.1".to_owned(),
            reason: "the SSH server ended the login".to_owned(),
        })
    );
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_closes_before_it_answers_has_not_changed_its_key() {
    let world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, Connected { pins, .. }) =
        phone.connect(&world, Pins::default()).await.unwrap();
    connection.close().await;

    world.ssh().behave(Behaviour::HostCloses);
    let closed = phone.connect(&world, pins).await;
    assert_eq!(
        closed.err(),
        Some(ConnectError::Failed {
            at: "127.0.0.1".to_owned(),
            reason: "the host closed the connection before it answered".to_owned(),
        })
    );
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_floti_off_the_logins_path_is_found_kept_and_found_again_once_moved() {
    const INSTALLED: &str = "/home/some one/.local/bin/floti";
    let world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    world.ssh().behave(Behaviour::OffPath(INSTALLED));

    let (connection, found) = phone.connect(&world, Pins::default()).await.unwrap();
    assert_eq!(found.floti_path.as_deref(), Some(INSTALLED));
    connection.close().await;

    for kept in [INSTALLED, "/opt/gone/floti"] {
        let mut options = phone.options(world.ssh().port(), found.pins.clone());
        if let Reach::Ssh { floti_path, .. } = &mut options.reach {
            *floti_path = Some(kept.to_owned());
        }
        let (connection, _) = phone.connection_with(options);
        let connected = connection.connect().await.unwrap();
        assert_eq!(connected.floti_path.as_deref(), Some(INSTALLED), "{kept}");
        connection.close().await;
    }
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_comes_is_compressed_and_a_session_is_listed_without_its_command_line() {
    let world = World::start(0).await;
    world.start_session("my project").await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, _) = phone.connect(&world, Pins::default()).await.unwrap();
    let listed = request(&connection, "session:list", Value::Null).await;
    assert_eq!(listed[0]["argv"], json!([]), "{listed}");

    // The host names the channel it does not know.
    let before = connection.received().bytes;
    let refused = connection
        .request(
            "x".repeat(100_000),
            Packed {
                json: "null".to_owned(),
                bytes: Vec::new(),
            },
        )
        .await;
    assert!(refused.is_err());
    let came = connection.received().bytes - before;
    assert!(came < 10_000, "{came} bytes");
    connection.close().await;
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_are_followed_until_the_host_stops() {
    let mut world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, mut states) = phone.connection(world.ssh().port(), Pins::default());
    connection.connect().await.unwrap();
    assert_eq!(states.next().await, ConnectionState::Connecting);
    assert_eq!(states.next().await, ConnectionState::LoggedIn);
    assert_eq!(states.next().await, ConnectionState::Ready);
    assert!(connection.probe(20_000).await);
    let again = connection.connect().await;
    assert!(
        matches!(again, Err(ConnectError::InvalidOptions { .. })),
        "{again:?}"
    );

    let (listener, mut activity) = Tells::new();
    connection
        .subscribe("session:activity".to_owned(), None, listener)
        .unwrap();
    assert_eq!(activity.next().await, Followed::Snapshot(json!([])));
    let session = world.start_session("my project").await;
    activity
        .until(|told| match told {
            Followed::Event(sessions) => sessions
                .to_string()
                .contains(&format!(":{}", session.id))
                .then_some(()),
            _ => None,
        })
        .await;

    world.stop_host().await;
    assert_eq!(
        states.next().await,
        ConnectionState::Closed {
            reason: CloseReason::HostClosed
        }
    );
    activity
        .until(|told| {
            matches!(told, Followed::Ended(SubscriptionEnd::ConnectionClosed)).then_some(())
        })
        .await;
    assert!(!connection.probe(20_000).await);
    let refused = connection
        .request(
            "session:list".to_owned(),
            Packed {
                json: "null".to_owned(),
                bytes: Vec::new(),
            },
        )
        .await;
    assert_eq!(refused, Err(RequestError::Closed));
    world.stop().await;
}

/// A phone told where the host is from anywhere, on the connection it made at
/// the address the user gave, comes back by that when the address no longer
/// answers: to the same host, held to the same keys.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_comes_back_through_a_relay_by_the_address_the_host_told_it() {
    let relay = Relay::start().await;
    let world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (plain, connected) = phone.connect(&world, Pins::default()).await.unwrap();
    assert!(!plain.is_relayed());
    let (listener, mut told) = Tells::new();
    plain
        .subscribe("route:state".to_owned(), None, listener)
        .unwrap();
    world.be_reached(Some(relay.url())).await;
    let address = told
        .until(|told| match told {
            Followed::Event(state) if state["joined"] == true => Some(state["address"].clone()),
            _ => None,
        })
        .await;
    let route: Route = serde_json::from_value(address).unwrap();
    plain.close().await;

    let nothing_there = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let away = |route: Route, pins: Pins| ConnectOptions {
        reach: phone.over_ssh(nothing_there, Some(route)),
        ..phone.options(nothing_there, pins)
    };
    // The way that led there is said, and is the first to be tried from then on.
    let led = {
        let (once, _) = phone.connection_with(away(route.clone(), connected.pins.clone()));
        let way = once.connect().await.unwrap().way;
        once.close().await;
        way
    };
    assert!(led.by_route && led.relay_ms.is_some());
    assert_eq!(
        led.relay.as_deref().map(|url| url.trim_end_matches('/')),
        Some(relay.url())
    );
    let (back, _) = phone.connection_with(ConnectOptions {
        last: led.clone(),
        ..away(route.clone(), connected.pins.clone())
    });
    let again = back.connect().await.unwrap();
    assert_eq!(again.way.relay, led.relay);
    assert_eq!(again.pins, connected.pins);
    assert!(back.probe(20_000).await);
    floti_mobile_core::network_changed();
    assert!(back.probe(20_000).await);
    back.close().await;

    // The key is checked on this way as on any other, and another one there
    // says nothing of the server at the user's own address.
    let mut pins = connected.pins.clone();
    pins.ssh_host_key = Some(authorized_key(&Phone::new(2).public_point(), "").unwrap());
    let (other, _) = phone.connection_with(away(route.clone(), pins));
    let refused = other.connect().await;
    assert!(
        matches!(refused, Err(ConnectError::RouteElsewhere { .. })),
        "{refused:?}"
    );

    // An address that is no longer the host's leaves the user's own.
    let old = Route {
        secret: "0".repeat(64),
        ..route
    };
    let (lost, _) = phone.connection_with(away(old, connected.pins));
    let refused = lost.connect().await;
    assert!(
        matches!(refused, Err(ConnectError::Unreachable { .. })),
        "{refused:?}"
    );
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_is_followed_as_it_is_said() {
    let world = World::start(0).await;
    let session = world
        .start_conversation("talk", "the first thing said")
        .await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, _) = phone.connect(&world, Pins::default()).await.unwrap();

    let (listener, mut conversation) = Tells::new();
    let key = json!({ "hostSessionId": session.id }).to_string();
    connection
        .subscribe("session:conversation".to_owned(), Some(key), listener)
        .unwrap();
    // The snapshot has it, or an event brings it: the agent may still have
    // been starting.
    let says = |text: &'static str| {
        move |told: &Followed| match told {
            Followed::Snapshot(told) | Followed::Event(told) => {
                told.to_string().contains(text).then_some(())
            }
            _ => None,
        }
    };
    conversation.until(says("the first thing said")).await;
    request(
        &connection,
        "session:enqueue",
        json!({ "hostSessionId": session.id, "text": "the second thing said" }),
    )
    .await;
    conversation.until(says("the second thing said")).await;

    let (listener, mut refused) = Tells::new();
    connection
        .subscribe("session:conversation".to_owned(), None, listener)
        .unwrap();
    let refused = refused.next().await;
    assert!(
        matches!(&refused, Followed::Ended(SubscriptionEnd::Refused { code, .. }) if code == "badPayload"),
        "{refused:?}"
    );
    connection.close().await;
    world.stop().await;
}

/// Answers one HTTP request with the body it came with, backwards.
async fn answer_backwards(server: TcpListener) {
    let (mut stream, _) = server.accept().await.unwrap();
    let mut read = Vec::new();
    let (head, len) = loop {
        assert_ne!(stream.read_buf(&mut read).await.unwrap(), 0);
        let Some(end) = read.windows(4).position(|four| four == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&read[..end]).to_lowercase();
        let len = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .map_or(0, |len| len.trim().parse().unwrap());
        break (end + 4, len);
    };
    while read.len() < head + len {
        assert_ne!(stream.read_buf(&mut read).await.unwrap(), 0);
    }
    let mut body = read.split_off(head);
    body.reverse();
    let line = format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(line.as_bytes()).await.unwrap();
    stream.write_all(&body).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugins_file_a_fetchs_bodies_and_a_channels_message_cross_as_bytes() {
    let world = World::start(0).await;
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", server.local_addr().unwrap());
    let picture = [0_u8, 159, 146, 150, 255];
    let folder = world.plugin_folder(
        &json!({ "apiVersion": 2, "id": "board", "name": "Board", "network": [origin] }),
        &[("picture.png", &picture)],
    );
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, _) = phone.connection_with(ConnectOptions {
        capabilities: vec!["pluginPages".to_owned()],
        ..phone.options(world.ssh().port(), Pins::default())
    });
    connection.connect().await.unwrap();
    let added = request(&connection, "plugins:add", json!({ "path": folder })).await;
    assert_eq!(added["error"], Value::Null, "{added}");

    let asked = json!({ "plugin": "board", "path": "picture.png" });
    let file = request_with(&connection, "plugins:file", asked, Vec::new()).await;
    let body = |path: &[&str], bytes: Vec<u8>| BytesAt {
        path: path.iter().map(|&step| step.to_owned()).collect(),
        bytes,
    };
    assert_eq!(file.bytes, [body(&["body"], picture.to_vec())]);

    let call = |method: &str, args: Value| {
        json!({
            "plugin": "board",
            "surface": "panel",
            "method": method,
            "args": args,
            "callId": method,
        })
    };
    let fetch = json!([{
        "url": format!("{origin}/upload"),
        "method": "POST",
        "headers": [],
        "body": null,
        "redirect": "follow",
    }]);
    let sent = vec![body(&["args", "0", "body"], vec![1, 0, 200])];
    let fetching = request_with(&connection, "plugins:call", call("fetch", fetch), sent);
    let (fetched, ()) = tokio::join!(fetching, answer_backwards(server));
    assert_eq!(
        fetched.bytes,
        [body(&["value", "body"], vec![200, 0, 1])],
        "{}",
        fetched.json
    );

    let (listener, mut delivered) = Tells::<Packed>::new();
    connection
        .subscribe("plugins:deliver".to_owned(), None, listener)
        .unwrap();
    let post = call("channel.post", json!(["room", null, "token"]));
    let sent = vec![body(&["args", "1"], vec![9, 255])];
    request_with(&connection, "plugins:call", post, sent).await;
    let bytes = delivered.next().await.bytes;
    assert_eq!(bytes, [body(&["data", "message"], vec![9, 255])]);
    connection.close().await;
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_is_typed_in_and_read_past_its_first_credit() {
    let world = World::start(0).await;
    let session = world.start_conversation("terminal", "ready").await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, _) = phone.connect(&world, Pins::default()).await.unwrap();

    let open = json!({ "id": session.id }).to_string();
    let (listener, mut terminal) = Tells::new();
    let stream = connection
        .open_stream("session:data".to_owned(), open, listener)
        .unwrap();
    let mut screen = String::new();
    read_until(&mut terminal, &mut screen, "You said: ready").await;
    // Twice the credit a stream opens with, so its end comes only to a
    // client that grants more.
    assert!(stream.write(b"/flood 9000\r"));
    read_until(&mut terminal, &mut screen, "flood done").await;

    // Another session's: the host carries one stream of a session to a client.
    let other = world.start_conversation("other terminal", "ready").await;
    let open = json!({ "id": other.id }).to_string();
    let (tell, mut ended) = Tells::new();
    let throws = Throws(Arc::into_inner(tell).unwrap());
    connection
        .open_stream("session:data".to_owned(), open, Arc::new(throws))
        .unwrap();
    assert_eq!(
        ended.next().await,
        StreamEnd::Failed {
            reason: "no screen".to_owned()
        }
    );

    // One stream's failure is not another's.
    stream.write(b"/exit\r");
    terminal
        .until(|told| matches!(told, Streamed::Ended(StreamEnd::Closed { .. })).then_some(()))
        .await;
    assert!(!stream.write(b"more"));
    connection.close().await;
    world.stop().await;
}

#[derive(Debug, PartialEq)]
enum Drawn {
    Shown,
    Sized(u16, u16),
    Ended(StreamEnd),
    LetGo,
}

#[async_trait::async_trait]
impl TerminalListener for Tells<Drawn> {
    async fn shown(&self) -> Result<(), ListenerError> {
        self.tell(Drawn::Shown)
    }

    async fn ready(&self) -> Result<(), ListenerError> {
        Ok(())
    }

    async fn sized(&self, cols: u16, rows: u16) -> Result<(), ListenerError> {
        self.tell(Drawn::Sized(cols, rows))
    }

    async fn ended(&self, reason: StreamEnd) -> Result<(), ListenerError> {
        self.tell(Drawn::Ended(reason))
    }

    async fn let_go(&self) -> Result<(), ListenerError> {
        self.tell(Drawn::LetGo)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_is_followed_in_the_core_past_its_first_credit() {
    let world = World::start(0).await;
    let session = world.start_conversation("drawn", "ready").await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (connection, _) = phone.connect(&world, Pins::default()).await.unwrap();

    let key = TerminalKey {
        host: "past its first credit".to_owned(),
        kind: TerminalKind::Session,
        id: session.id,
    };
    let open = json!({ "id": session.id }).to_string();
    let channel = "session:data".to_owned();
    // Opened again, it goes on from where it stands.
    let mut opened = None;
    for _ in 0..2 {
        let (listener, mut told) = Tells::new();
        let stream = connection
            .open_terminal(key.clone(), channel.clone(), open.clone(), listener)
            .unwrap();
        assert!(matches!(told.next().await, Drawn::Sized(..)));
        assert_eq!(told.next().await, Drawn::Shown);
        assert!(terminal_held(&key));
        if let Some((before, _)) = opened.replace((stream, told)) {
            before.close();
        }
    }
    let (stream, mut told) = opened.unwrap();
    // The end comes only behind all of it, which is more than twice the credit
    // a stream opens with.
    assert!(stream.write(b"/flood 9000\r/exit\r"));
    told.until(|told| matches!(told, Drawn::Ended(StreamEnd::Closed { .. })).then_some(()))
        .await;
    assert!(terminal_held(&key), "its screen stays");
    connection.close().await;
    world.stop().await;
}

/// Reads into `screen` until it holds `text`.
async fn read_until(terminal: &mut Told<Streamed>, screen: &mut String, text: &str) {
    while !screen.contains(text) {
        match terminal.next().await {
            Streamed::Data(bytes) => screen.push_str(&String::from_utf8_lossy(&bytes)),
            Streamed::Ended(reason) => panic!("the terminal ended: {reason:?}"),
        }
    }
}

#[tokio::test]
async fn a_connection_closed_while_it_is_made_says_so() {
    // It takes the connection and never says a word.
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = silent.local_addr().unwrap().port();
    let (connection, mut states) = Phone::new(1).connection(port, Pins::default());
    let connecting = tokio::spawn({
        let connection = Arc::clone(&connection);
        async move { connection.connect().await }
    });
    let _held = silent.accept().await.unwrap();
    connection.close().await;
    assert_eq!(
        connecting.await.unwrap(),
        Err(ConnectError::Closed {
            at: "127.0.0.1".to_owned()
        })
    );
    assert_eq!(states.next().await, ConnectionState::Connecting);
    assert_eq!(
        states.next().await,
        ConnectionState::Closed {
            reason: CloseReason::ByApp
        }
    );
}

/// Says it is an SSH server to the client on `stream`, and reads until the
/// client has begun the key exchange.
async fn begin_key_exchange(stream: &mut TcpStream) {
    stream.write_all(b"SSH-2.0-Quiet_1.0\r\n").await.unwrap();
    let mut read = Vec::new();
    // Its version line, then something more.
    while !matches!(read.iter().position(|byte| *byte == b'\n'), Some(end) if end + 1 < read.len())
    {
        let taken = tokio::time::timeout(PATIENCE, stream.read_buf(&mut read))
            .await
            .expect("the client begins the key exchange")
            .unwrap();
        assert_ne!(taken, 0, "the client left");
    }
}

#[tokio::test]
async fn closing_ends_the_socket_of_a_server_that_went_silent() {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    let (connection, _states) = Phone::new(1).connection(port, Pins::default());
    let connecting = tokio::spawn({
        let connection = Arc::clone(&connection);
        async move { connection.connect().await }
    });
    let (mut stream, _) = server.accept().await.unwrap();
    begin_key_exchange(&mut stream).await;
    connection.close().await;
    // A reset is an end too.
    let _ = tokio::time::timeout(PATIENCE, stream.read_to_end(&mut Vec::new()))
        .await
        .expect("the client's socket ends");
    assert_eq!(
        connecting.await.unwrap(),
        Err(ConnectError::Closed {
            at: "127.0.0.1".to_owned()
        })
    );
}

#[tokio::test]
async fn a_server_that_breaks_off_was_reached_only_once_it_spoke_ssh() {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    let serving = tokio::spawn(async move {
        let (mut stream, _) = server.accept().await.unwrap();
        begin_key_exchange(&mut stream).await;
        drop(stream);
        drop(server.accept().await.unwrap());
    });
    let phone = Phone::new(1);
    let (connection, _states) = phone.connection(port, Pins::default());
    let broken = connection.connect().await;
    assert!(
        matches!(broken, Err(ConnectError::Failed { .. })),
        "{broken:?}"
    );
    // The last step there is a time of is the one it was in.
    let times = connection.step_times();
    assert!(
        times.key_exchange_ms.is_some() && times.sign_in_ms.is_none(),
        "{times:?}"
    );
    let (connection, _states) = phone.connection(port, Pins::default());
    let silent = connection.connect().await;
    assert!(
        matches!(silent, Err(ConnectError::Unreachable { .. })),
        "{silent:?}"
    );
    serving.await.unwrap();
}

#[tokio::test]
async fn a_server_with_only_an_rsa_key_is_told_from_one_out_of_reach() {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    let serving = tokio::spawn(async move {
        let (mut stream, _) = server.accept().await.unwrap();
        stream.write_all(b"SSH-2.0-Old_1.0\r\n").await.unwrap();
        stream.write_all(&rsa_only_offer()).await.unwrap();
        // How the client leaves is not the server's to judge.
        let _ = stream.read_to_end(&mut Vec::new()).await;
    });
    let (connection, mut states) = Phone::new(1).connection(port, Pins::default());
    let error = connection.connect().await.unwrap_err();
    assert!(
        matches!(&error, ConnectError::NoCommonAlgorithm { at, reason }
            if at == "127.0.0.1" && reason.contains("rsa-sha2-512")),
        "{error:?}"
    );
    assert_eq!(states.next().await, ConnectionState::Connecting);
    assert_eq!(
        states.next().await,
        ConnectionState::Closed {
            reason: CloseReason::NotConnected { error }
        }
    );
    serving.await.unwrap();
}

/// The first packet of an SSH server whose only key is RSA: its KEXINIT (RFC
/// 4253, 7.1), unencrypted.
fn rsa_only_offer() -> Vec<u8> {
    const KEXINIT: u8 = 20;
    let mut payload = vec![KEXINIT];
    payload.extend([0; 16]);
    for names in [
        "curve25519-sha256",
        "rsa-sha2-512,rsa-sha2-256",
        "aes256-gcm@openssh.com",
        "aes256-gcm@openssh.com",
        "hmac-sha2-256",
        "hmac-sha2-256",
        "none",
        "none",
        "",
        "",
    ] {
        payload.extend(u32::try_from(names.len()).unwrap().to_be_bytes());
        payload.extend(names.as_bytes());
    }
    // No guessed packet follows, then the reserved word.
    payload.extend([0; 5]);
    // At least 4 bytes, up to a multiple of 8 with the 5 before the payload.
    let padding = 4 + (8 - (payload.len() + 5 + 4) % 8) % 8;
    let length = u32::try_from(1 + payload.len() + padding).unwrap();
    let mut packet = length.to_be_bytes().to_vec();
    packet.push(u8::try_from(padding).unwrap());
    packet.extend(payload);
    packet.extend(vec![0; padding]);
    packet
}
