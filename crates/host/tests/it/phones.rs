//! A phone added by a code, end to end: a real host joined to a relay on
//! loopback, a client beside it that shows the code, and the phone's end,
//! which dials the host's own door.
//!
//! Who is let in and until when is `src/phones/tests.rs`'s to show, and what
//! somebody there must say first `src/route/gate.rs`'s. No test reaches a
//! public relay.

use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use floti_host::agent::AgentBackend;
use floti_host::agent_cli::{SESSIONS_URL_VAR, TOKEN_VAR, URL_VAR};
use floti_host::client::{ClientError, ClientKeys, Connection};
use floti_host::fake_agent;
use floti_host::phones::PHONES_FILE;
use floti_host::platform::computer_name::{self, ComputerName};
use floti_host::push::PUSH_PHONES_FILE;
use floti_host::route::UNPROVEN_MAX;
use floti_host::server::{HostConfig, Occupancy, local_endpoint};
use floti_host::session::{LAUNCH_DIR_ENV, SESSION_ENV};
use floti_host::testkit::{
    FakeAgent, PATIENCE, RunningHost, TestClient, TestDirs, copies_turned_away, eventually,
    run_floti,
};
use floti_protocol::channel::{EventChannel, RequestChannel, from_payload, to_payload};
use floti_protocol::channels::devices::{AttachedDevices, DevicesAttached};
use floti_protocol::channels::host::{HostPing, HostStopReason};
use floti_protocol::channels::panels::{GroupAddRequest, GroupsAdd, GroupsList};
use floti_protocol::channels::phones::{
    AddedPhone, PhonesChanged, PhonesCode, PhonesRemove, RemovePhone,
};
use floti_protocol::channels::push::{PushAddress, PushRegister, PushRegistration};
use floti_protocol::channels::route::{HostWire, RouteNewAddress, RouteState, RouteStateChanged};
use floti_protocol::channels::sessions::{
    PtermOpen, PtermOpenRequest, PtermStreamOpen, SessionCrashed, SessionList,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, WriteSettings};
use floti_protocol::message::{ClientInfo, ClientKind, Hello, Payload, Request, Subscribe};
use floti_protocol::noise::{Initiator, InitiatorStep, KeyPair, Transport};
use floti_protocol::phone_code::PhoneCode;
use floti_protocol::{Bytes, Capability, FrameDecoder, Message, PROTOCOL_VERSION, encode_frame};
use floti_route::testkit::{HeldRelay, Relay, Strangers, go_with};
use floti_route::{Closing, DoorRefusal, Kept, RouteStream, Trying, dial_host};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;

/// The subscriptions of the client beside the host.
const ROUTE: u64 = 1;
const PHONES: u64 = 2;

struct World {
    client: TestClient,
    route: RouteState,
    phones: Vec<AddedPhone>,
    occupancy: watch::Receiver<Occupancy>,
    /// Holds up every read of the host's store until what it answers is dropped.
    hold_store: Box<dyn Fn() -> mpsc::Sender<()> + Send>,
    host: RunningHost,
    _relay: Relay,
    /// In place until the host that uses it has stopped.
    _agent: FakeAgent,
    dirs: TestDirs,
}

/// A phone, with its key and the host it pinned in a folder of its own.
struct Phone {
    keys: ClientKeys,
    name: &'static str,
    /// What it reaches the host by: the code it was shown.
    code: PhoneCode,
}

impl Phone {
    fn new(dirs: &TestDirs, name: &'static str, code: &PhoneCode) -> Self {
        let mut keys = ClientKeys::open(&dirs.folder(name)).unwrap();
        keys.pin_host(code.host).unwrap();
        Self {
            keys,
            name,
            code: code.clone(),
        }
    }

    /// Comes to the host's door, with the code's secret or without it: its
    /// handshake, and how its connection ends.
    async fn comes(&self, coded: bool) -> (Result<Connection, ClientError>, Closing) {
        let PhoneCode {
            endpoint,
            relays,
            secret,
            ..
        } = &self.code;
        let dialled = dial_host(endpoint, relays, coded.then_some(secret), Trying::default());
        let stream = tokio::time::timeout(PATIENCE, dialled)
            .await
            .expect("the dial comes to something")
            .map_err(|err| err.to_string())
            .unwrap();
        let closing = stream.closing();
        let connected = self.keys.connect_over(Box::pin(stream), "the door").await;
        (connected, closing)
    }

    async fn gets_in(&self, coded: bool) -> (TestClient, Closing) {
        let (connected, closing) = self.comes(coded).await;
        let connection = connected.unwrap_or_else(|err| panic!("{err}: {:?}", closing.refusal()));
        let client = TestClient::over_named(connection, Some(self.name), &[]).await;
        (client, closing)
    }

    /// Why it is not let in, before the host has answered its handshake.
    async fn refused(&self, coded: bool) -> Option<DoorRefusal> {
        let (connected, closing) = self.comes(coded).await;
        assert!(connected.is_err(), "the host answered");
        closing.refusal()
    }
}

impl World {
    async fn start() -> Self {
        let dirs = TestDirs::new();
        let agent = fake_agent!(&dirs);
        let relay = Relay::start().await;
        let endpoint = local_endpoint(&dirs.folders());
        let config = HostConfig {
            run: Default::default(),
            folders: dirs.folders(),
            endpoint: endpoint.clone(),
            backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
            inherited_env: inherited_env(&dirs),
        };
        let (host, (occupancy, hold_store)) = RunningHost::start_with(config, |host| {
            let hold: Box<dyn Fn() -> mpsc::Sender<()> + Send> = Box::new(host.store_hold());
            (host.occupancy(), hold)
        });
        let mut client = TestClient::connect(&endpoint, &[]).await;
        for (subscription, channel) in [
            (ROUTE, RouteStateChanged::NAME),
            (PHONES, PhonesChanged::NAME),
        ] {
            let Message::Snapshot(_) = client.subscribe_on(subscription, channel).await else {
                panic!("{channel} starts with its state");
            };
        }
        let mut world = Self {
            client,
            route: RouteState::default(),
            phones: Vec::new(),
            occupancy,
            hold_store,
            host,
            _relay: relay,
            _agent: agent,
            dirs,
        };
        let relay = world._relay.url().to_owned();
        world
            .set(HostSettingsPatch {
                reach_relay: Some(relay),
                ..HostSettingsPatch::default()
            })
            .await;
        world
    }

    async fn set(&mut self, patch: HostSettingsPatch) {
        let written = self.client.request::<WriteSettings>(&patch).await;
        written.expect("change the settings");
    }

    /// Follows the route and the list until they are what `wanted` takes.
    async fn until(&mut self, wanted: impl Fn(&RouteState, &[AddedPhone]) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !wanted(&self.route, &self.phones) {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.client.next(left).await {
                Some(Message::Event(event)) if event.subscription == ROUTE => {
                    self.route = from_payload(&event.payload).unwrap();
                }
                Some(Message::Event(event)) if event.subscription == PHONES => {
                    self.phones = from_payload(&event.payload).unwrap();
                }
                Some(_) => {}
                None => panic!("it stays at {:?} and {:?}", self.route.joined, self.phones),
            }
        }
    }

    /// Until the list is these phones, each connected or not.
    async fn until_listed(&mut self, wanted: &[(&str, bool)]) {
        self.until(|_, phones| {
            let now = phones.iter().map(|p| (p.name.as_str(), p.connected));
            now.eq(wanted.iter().copied())
        })
        .await;
    }

    /// The code the client beside the host is shown, once a phone can come
    /// with it.
    async fn code(&mut self) -> PhoneCode {
        let shown = self.client.request::<PhonesCode>(&()).await.unwrap();
        self.until(|route, _| route.joined).await;
        assert!(shown.rows.len() > 40);
        PhoneCode::parse(&shown.text).expect("a code")
    }

    async fn turn(&mut self, on: bool) {
        self.set(HostSettingsPatch {
            reach_anywhere: Some(on),
            ..HostSettingsPatch::default()
        })
        .await;
        self.until(|route, _| route.joined == on && route.address.is_some() == on)
            .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_lets_one_phone_in_which_then_comes_back_without_it_and_nobody_else_gets_in() {
    let mut world = World::start().await;
    // Asking turned the setting on.
    let code = world.code().await;
    assert_eq!(code.relays, [world._relay.url()]);
    let pixel = Phone::new(&world.dirs, "Pixel", &code);
    let other = Phone::new(&world.dirs, "Other", &code);
    assert_eq!(pixel.refused(false).await, Some(DoorRefusal::NotLetIn));

    let (mut inside, _) = pixel.gets_in(true).await;
    assert!(inside.welcome.away);
    assert_eq!(inside.welcome.computer, computer_name::Native.read());
    assert!(inside.request::<SessionList>(&()).await.unwrap().is_empty());
    world.until_listed(&[("Pixel", true)]).await;
    assert_eq!(
        Some(&world.phones[0].id),
        inside.welcome.device.as_ref(),
        "by its key"
    );
    assert_eq!(other.refused(true).await, Some(DoorRefusal::CodeSpent));
    assert_eq!(other.refused(false).await, Some(DoorRefusal::NotLetIn));

    drop(inside);
    world.until_listed(&[("Pixel", false)]).await;
    drop(pixel.gets_in(false).await);

    // Those who come and say nothing keep nobody out.
    let address = world.route.address.clone().unwrap();
    let strangers = Strangers::come(&address, HostWire::PROTOCOL, UNPROVEN_MAX).await;
    drop(pixel.gets_in(false).await);
    drop(strangers);

    // A code goes with the connection that asked for it.
    let endpoint = local_endpoint(&world.dirs.folders());
    let mut asker = TestClient::connect_device(&endpoint, &KeyPair::generate().unwrap(), &[]).await;
    let shown = asker.request::<PhonesCode>(&()).await.unwrap();
    let late = Phone::new(&world.dirs, "Late", &PhoneCode::parse(&shown.text).unwrap());
    drop(asker);
    let alone = world.occupancy.wait_for(|now| now.clients == 1);
    tokio::time::timeout(PATIENCE, alone)
        .await
        .expect("the asker has gone")
        .unwrap();
    assert_eq!(late.refused(true).await, Some(DoorRefusal::CodeSpent));
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_phone_is_put_out_at_once_and_kept_out_and_told_of_nothing_more() {
    let mut world = World::start().await;
    let code = world.code().await;
    let pixel = Phone::new(&world.dirs, "Pixel", &code);
    let (mut inside, closing) = pixel.gets_in(true).await;
    let registered = inside
        .request::<PushRegister>(&PushRegistration {
            address: PushAddress {
                kind: "test".into(),
                value: "nowhere".into(),
            },
            key: Bytes(vec![7; 32]),
        })
        .await;
    registered.expect("registered");
    let push = world.dirs.data.join(PUSH_PHONES_FILE);
    let key = pixel.keys.device_key().to_hex();
    let told = |file: &std::path::Path| std::fs::read_to_string(file).unwrap().contains(&key);
    assert!(told(&push));
    // One that has got in and not said a word since.
    let (early, early_closing) = pixel.comes(false).await;
    let mut early = early.expect("let in");
    world.until_listed(&[("Pixel", true)]).await;

    let id = world.phones[0].id.clone();
    let phone = RemovePhone { id };
    let removed = world.client.request::<PhonesRemove>(&phone).await;
    removed.expect("removed");
    assert!(inside.wait_closed(PATIENCE).await);
    let ended = tokio::time::timeout(PATIENCE, early.next()).await;
    assert!(!matches!(ended.expect("it ends"), Ok(Some(_))));
    assert_eq!(closing.refusal(), Some(DoorRefusal::NotLetIn));
    assert_eq!(early_closing.refusal(), Some(DoorRefusal::NotLetIn));
    world.until_listed(&[]).await;
    assert_eq!(pixel.refused(false).await, Some(DoorRefusal::NotLetIn));
    assert_eq!(pixel.refused(true).await, Some(DoorRefusal::CodeSpent));
    eventually("its notifications are forgotten", || {
        (!told(&push)).then_some(())
    })
    .await;
    assert!(!told(&world.dirs.data.join(PHONES_FILE)));
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_added_phone_gets_in_after_off_and_on_and_after_a_new_address() {
    let mut world = World::start().await;
    let code = world.code().await;
    let pixel = Phone::new(&world.dirs, "Pixel", &code);
    let (mut inside, closing) = pixel.gets_in(true).await;

    // A new address leaves it where it is.
    let next = world.client.request::<RouteNewAddress>(&()).await.unwrap();
    assert!(next.joined && next.address != world.route.address);
    inside.request::<SessionList>(&()).await.unwrap();
    drop(pixel.gets_in(false).await);

    world.turn(false).await;
    assert!(inside.wait_closed(PATIENCE).await);
    assert_eq!(closing.refusal(), None, "it may try again");
    world.turn(true).await;
    drop(pixel.gets_in(false).await);
    world.host.stop(HostStopReason::Stop).await;
}

/// A phone whose first message is the test's own, to send or to send again.
struct Sender {
    pair: KeyPair,
    code: PhoneCode,
}

/// What goes on after the host has answered a first message.
struct Talk {
    stream: RouteStream,
    transport: Transport,
    decoder: FrameDecoder,
}

impl Sender {
    /// One that was added by the code the host shows now, and has left.
    async fn added(world: &mut World) -> Self {
        let sender = Self {
            pair: KeyPair::generate().unwrap(),
            code: world.code().await,
        };
        let (initiator, first) = sender.first(&[]);
        let (stream, _) = sender.sends(true, &first).await;
        let mut talk = Talk::begun(stream, initiator).await;
        talk.say(&hello()).await;
        assert!(matches!(talk.next().await, Message::Welcome(_)));
        world.until_listed(&[("Pixel", true)]).await;
        drop(talk);
        world.until_listed(&[("Pixel", false)]).await;
        sender
    }

    /// A first message with `early` in it.
    fn first(&self, early: &[Message]) -> (Initiator, Vec<u8>) {
        let frames = early.iter().map(|each| encode_frame(each).unwrap());
        let early = frames.collect::<Vec<_>>().concat();
        Initiator::start_early(&self.pair, &self.code.host, &early).unwrap()
    }

    /// Goes to the host's door and says `first`, as anybody can who has it.
    async fn sends(&self, coded: bool, first: &[u8]) -> (RouteStream, Closing) {
        let secret = coded.then_some(&self.code.secret);
        let trying = Trying::default();
        let dialled = dial_host(&self.code.endpoint, &self.code.relays, secret, trying).await;
        let mut stream = dialled.map_err(|err| err.to_string()).unwrap();
        stream.write_all(first).await.unwrap();
        let closing = stream.closing();
        (stream, closing)
    }

    /// Why the host ends the connection of whoever says `first`, without a
    /// byte.
    async fn unanswered(&self, coded: bool, first: &[u8]) -> Option<DoorRefusal> {
        let (mut stream, closing) = self.sends(coded, first).await;
        assert_eq!(rest_of(&mut stream).await, 0);
        closing.refusal()
    }
}

/// How many bytes come until the host ends the connection.
async fn rest_of(stream: &mut RouteStream) -> usize {
    let mut bytes = Vec::new();
    let ended = tokio::time::timeout(PATIENCE, stream.read_to_end(&mut bytes)).await;
    let _ = ended.expect("the host ends it");
    bytes.len()
}

impl Talk {
    async fn begun(mut stream: RouteStream, mut initiator: Initiator) -> Self {
        let mut buf = vec![0; 1 << 16];
        loop {
            let read = tokio::time::timeout(PATIENCE, stream.read(&mut buf)).await;
            let n = read.expect("the host answers").unwrap();
            assert_ne!(n, 0, "the host ended it");
            match initiator.push(&buf[..n]).unwrap() {
                InitiatorStep::Pending(next) => initiator = next,
                InitiatorStep::Done {
                    mut transport,
                    used,
                } => {
                    let mut decoder = FrameDecoder::new();
                    decoder.push(&transport.open(&buf[used..n]).unwrap());
                    return Self {
                        stream,
                        transport,
                        decoder,
                    };
                }
            }
        }
    }

    async fn say(&mut self, message: &Message) {
        let sealed = self.transport.seal(&encode_frame(message).unwrap());
        self.stream.write_all(&sealed.unwrap()).await.unwrap();
    }

    async fn next(&mut self) -> Message {
        let mut buf = vec![0; 1 << 16];
        loop {
            if let Some(message) = self.decoder.next_message().unwrap() {
                return message;
            }
            let read = tokio::time::timeout(PATIENCE, self.stream.read(&mut buf)).await;
            let n = read.expect("the host says more").unwrap();
            assert_ne!(n, 0, "the host ended it");
            self.decoder.push(&self.transport.open(&buf[..n]).unwrap());
        }
    }
}

fn hello() -> Message {
    Message::Hello(Hello {
        protocol: PROTOCOL_VERSION,
        client: ClientInfo {
            name: "Floti phone".into(),
            kind: ClientKind::Phone,
            device_name: Some("Pixel".into()),
        },
        capabilities: vec![Capability::Early.name().into()],
    })
}

fn ask(id: u64, channel: &str) -> Message {
    Message::Request(Request {
        id,
        channel: channel.into(),
        payload: Payload::Null,
    })
}

fn follow(subscription: u64, channel: &str) -> Message {
    Message::Subscribe(Subscribe {
        subscription,
        channel: channel.into(),
        key: None,
    })
}

impl World {
    /// Nobody but the client beside the host counts as being there.
    async fn is_alone(&mut self) {
        assert_eq!(self.occupancy.borrow().clients, 1);
        let now = self.client.subscribe_on(3, DevicesAttached::NAME).await;
        let Message::Snapshot(now) = now else {
            panic!("the devices start with their state");
        };
        let now: AttachedDevices = from_payload(&now.state).unwrap();
        assert_eq!(now.devices.len(), 1);
        self.until_listed(&[("Pixel", false)]).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_early_message_is_answered_at_once_and_its_phone_is_in_once_it_says_more() {
    let mut world = World::start().await;
    let phone = Sender::added(&mut world).await;
    let (initiator, first) = phone.first(&[
        hello(),
        ask(1, SessionList::NAME),
        follow(2, GroupsList::NAME),
        ask(3, SessionCrashed::NAME),
    ]);
    let (stream, closing) = phone.sends(false, &first).await;
    let mut talk = Talk::begun(stream, initiator).await;
    let Message::Welcome(welcome) = talk.next().await else {
        panic!("the welcome comes first");
    };
    assert_eq!(welcome.capabilities, [Capability::Early]);
    let mut answers = [talk.next().await, talk.next().await, talk.next().await];
    answers.sort_by_key(|answer| match answer {
        Message::Response(response) => response.id,
        _ => u64::MAX,
    });
    assert!(matches!(&answers[0], Message::Response(response) if response.id == 1));
    assert!(matches!(&answers[1], Message::Response(response) if response.id == 3));
    let Message::Snapshot(groups) = &answers[2] else {
        panic!("{answers:?}");
    };
    assert_eq!(groups.subscription, 2);
    world.is_alone().await;

    // What changes meanwhile is told once it is in, after the state it had.
    let group = GroupAddRequest {
        name: "Together".into(),
        sessions: Vec::new(),
    };
    world.client.request::<GroupsAdd>(&group).await.unwrap();
    talk.say(&ask(4, HostPing::NAME)).await;
    world.until_listed(&[("Pixel", true)]).await;
    let mut told = [false; 2];
    while told != [true; 2] {
        match talk.next().await {
            Message::Event(event) => {
                assert_eq!((event.subscription, event.seq), (2, groups.seq + 1));
                told[0] = true;
            }
            Message::Response(response) => {
                assert_eq!(response.id, 4);
                told[1] = true;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(closing.refusal(), None);
    drop(talk);
    world.until_listed(&[("Pixel", false)]).await;
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_of_an_early_message_is_nobody_and_has_a_strangers_limits() {
    let mut world = World::start().await;
    let phone = Sender::added(&mut world).await;
    let asks = [hello(), ask(1, SessionList::NAME)];
    // The host has not seen it before, so nothing tells it from the phone's.
    let (_, kept) = phone.first(&asks);
    let (mut copy, _) = phone.sends(false, &kept).await;
    copy.read_u8().await.expect("an answer nobody can read");
    world.is_alone().await;
    // The same again, while that one is there.
    assert_eq!(phone.unanswered(false, &kept).await, None);

    // Whatever its sender makes up proves nothing.
    let (_, another) = phone.first(&asks);
    let (mut made_up, closing) = phone.sends(false, &another).await;
    let noise = [&[0, 40][..], &[7; 40]].concat();
    made_up.write_all(&noise).await.unwrap();
    rest_of(&mut made_up).await;
    assert_eq!(closing.refusal(), None);
    world.is_alone().await;

    // It holds a place that newcomers take.
    let address = world.route.address.clone().unwrap();
    let strangers = Strangers::come(&address, HostWire::PROTOCOL, UNPROVEN_MAX).await;
    rest_of(&mut copy).await;
    drop(strangers);
    world.is_alone().await;
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_early_message_with_anything_else_or_from_anybody_else_is_not_answered() {
    let mut world = World::start().await;
    let phone = Sender::added(&mut world).await;
    let list = ask(1, SessionList::NAME);
    for last in [
        ask(2, "client:used"),
        ask(2, "host:stop"),
        follow(2, PhonesChanged::NAME),
        list.clone(),
    ] {
        let (_, first) = phone.first(&[hello(), list.clone(), last]);
        assert_eq!(phone.unanswered(false, &first).await, None);
    }
    let early = [hello(), list];
    let code = world.code().await;
    let stranger = Sender {
        pair: KeyPair::generate().unwrap(),
        code,
    };
    let (_, first) = stranger.first(&early);
    let refused = stranger.unanswered(false, &first).await;
    assert_eq!(refused, Some(DoorRefusal::NotLetIn));
    // A code works once, so nothing comes early beside one, nor uses it up.
    let refused = stranger.unanswered(true, &first).await;
    assert_eq!(refused, Some(DoorRefusal::OtherKey));
    world.is_alone().await;
    let (initiator, first) = stranger.first(&[]);
    let (stream, _) = stranger.sends(true, &first).await;
    drop(Talk::begun(stream, initiator).await);
    world.host.stop(HostStopReason::Stop).await;
}

/// What a phone says in QUIC's own first packet is there before the handshake is
/// through, and until then whoever sends it may have it from somebody else.
#[tokio::test(flavor = "multi_thread")]
async fn before_the_ways_handshake_is_through_only_an_early_message_is_answered() {
    let mut world = World::start().await;
    let mut phone = Sender::added(&mut world).await;
    let way = HeldRelay::to(&world._relay).await;
    phone.code.relays = vec![way.url().to_owned()];
    let (endpoint, relays) = (phone.code.endpoint, phone.code.relays.clone());
    let kept = Kept::by_relays_alone(&endpoint, &relays).await;
    let along = async |opening: &[u8]| {
        let gone = go_with(&endpoint, &relays, opening, &kept).await;
        gone.map_err(|err| err.to_string()).unwrap()
    };
    let known = |first: &[u8]| [&[HostWire::KNOWN], first].concat();

    // A ticket goes along once, and the host gives new ones to who gets through.
    let gets_tickets = async |world: &mut World| {
        let (initiator, first) = phone.first(&[hello()]);
        let (mut stream, said) = along(&known(&first)).await;
        if !said {
            stream.write_all(&first).await.unwrap();
        }
        let mut talk = Talk::begun(stream, initiator).await;
        talk.say(&ask(1, HostPing::NAME)).await;
        assert!(matches!(talk.next().await, Message::Welcome(_)));
        // The welcome may come before the handshake is through. The tickets come
        // after it, and before the answer to what is said once it is.
        let answer = talk.next().await;
        assert!(matches!(answer, Message::Response(answer) if answer.id == 1));
        world.until_listed(&[("Pixel", true)]).await;
        drop(talk);
        world.until_listed(&[("Pixel", false)]).await;
    };

    // Neither would be let in twice, so neither is once.
    let code = world.code().await;
    let newcomer = Sender {
        pair: KeyPair::generate().unwrap(),
        code: code.clone(),
    };
    let (_, first) = newcomer.first(&[]);
    let coded = [&[HostWire::CODE][..], &code.secret, &first].concat();
    let (_, first) = phone.first(&[]);
    for opening in [coded, known(&first)] {
        gets_tickets(&mut world).await;
        way.hold(true);
        let mut turned_away = copies_turned_away();
        let before = *turned_away.borrow();
        let handled = turned_away.wait_for(|now| *now > before);
        tokio::select! {
            _ = along(&opening) => panic!("nothing of the host's gets through"),
            handled = tokio::time::timeout(PATIENCE, handled) => {
                handled.expect("the host turns it away").unwrap();
            }
        }
        world.is_alone().await;
        way.hold(false);
    }

    // What may come twice is answered, and is nobody's until the phone says more.
    gets_tickets(&mut world).await;
    way.hold(true);
    let (initiator, first) = phone.first(&[hello()]);
    let opening = known(&first);
    let going = along(&opening);
    let alone = async {
        world.is_alone().await;
        way.hold(false);
    };
    let ((stream, said), ()) = tokio::join!(going, alone);
    assert!(said);
    let mut talk = Talk::begun(stream, initiator).await;
    assert!(matches!(talk.next().await, Message::Welcome(_)));
    world.is_alone().await;
    talk.say(&ask(1, HostPing::NAME)).await;
    world.until_listed(&[("Pixel", true)]).await;
    drop(talk);

    // The code still lets one phone in.
    let (initiator, first) = newcomer.first(&[]);
    let (stream, _) = newcomer.sends(true, &first).await;
    drop(Talk::begun(stream, initiator).await);
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_removed_while_its_early_message_is_answered_hears_nothing_more() {
    let mut world = World::start().await;
    let phone = Sender::added(&mut world).await;
    let held = (world.hold_store)();
    let (initiator, first) = phone.first(&[hello(), ask(1, SessionList::NAME)]);
    let (stream, closing) = phone.sends(false, &first).await;
    let mut talk = Talk::begun(stream, initiator).await;
    assert!(matches!(talk.next().await, Message::Welcome(_)));
    // Its list is still being read.
    let id = world.phones[0].id.clone();
    let removed = world
        .client
        .request::<PhonesRemove>(&RemovePhone { id })
        .await;
    removed.expect("removed");
    assert_eq!(rest_of(&mut talk.stream).await, 0);
    assert_eq!(closing.refusal(), Some(DoorRefusal::NotLetIn));
    drop(held);
    world.until_listed(&[]).await;
    assert_eq!(world.occupancy.borrow().clients, 1);
    world.host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn no_more_lists_are_read_for_early_messages_than_there_are_strangers_places() {
    let mut world = World::start().await;
    let phone = Sender::added(&mut world).await;
    let asks = [hello(), ask(1, SessionList::NAME)];
    let held = (world.hold_store)();
    for _ in 0..UNPROVEN_MAX {
        let (initiator, first) = phone.first(&asks);
        let (stream, _) = phone.sends(false, &first).await;
        let mut talk = Talk::begun(stream, initiator).await;
        assert!(matches!(talk.next().await, Message::Welcome(_)));
    }
    // They have gone, and their lists are still being read.
    let (_, first) = phone.first(&asks);
    assert_eq!(phone.unanswered(false, &first).await, None);
    let (initiator, first) = phone.first(&[]);
    let (stream, _) = phone.sends(false, &first).await;
    drop(Talk::begun(stream, initiator).await);

    drop(held);
    let answered = async {
        loop {
            let (_, first) = phone.first(&asks);
            let (mut stream, _) = phone.sends(false, &first).await;
            if stream.read_u8().await.is_ok() {
                return;
            }
        }
    };
    let answered = tokio::time::timeout(PATIENCE, answered).await;
    answered.expect("a place is free again");
    world.host.stop(HostStopReason::Stop).await;
}

/// What the host's sessions and terminals inherit: this test's own folders,
/// `floti` on `PATH`, and the mark of a session the host was started in.
fn inherited_env(dirs: &TestDirs) -> Vec<(OsString, OsString)> {
    let floti = Path::new(env!("CARGO_BIN_EXE_floti"));
    let own = dirs.floti_command(floti);
    let mut env: Vec<(OsString, OsString)> = (own.get_envs())
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
        .map(|(name, value)| {
            if name != "PATH" {
                return (name, value);
            }
            let first = floti.parent().unwrap().to_owned();
            let all = std::iter::once(first).chain(std::env::split_paths(&value));
            (name, std::env::join_paths(all).unwrap())
        })
        .collect();
    let set = |name: &OsString| env.iter().any(|(own, _)| own.eq_ignore_ascii_case(name));
    let rest: Vec<_> = std::env::vars_os().filter(|(name, _)| !set(name)).collect();
    env.extend(rest);
    env.push((SESSION_ENV.into(), "outside".into()));
    env
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_terminal_may_run_floti_phone() {
    let world = World::start().await;
    let endpoint = local_endpoint(&world.dirs.folders());
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let opened = client
        .request::<PtermOpen>(&PtermOpenRequest {
            path: world.dirs.folder("a project").display().to_string(),
            cols: 120,
            rows: 24,
            shell: None,
            separate: false,
        })
        .await
        .unwrap();
    assert_eq!(opened.problem, None);
    let stream = to_payload(&PtermStreamOpen {
        id: opened.id,
        watch: false,
        follow: None,
    })
    .unwrap();
    client.open_on(11, "pterm:data", stream).await;
    client.type_into(11, b"floti phone remove nobody\r").await;
    client
        .read_stream_until(11, |bytes| {
            let said = String::from_utf8_lossy(bytes);
            assert!(!said.contains("agent's session"), "{said}");
            said.contains("no phone is called nobody")
        })
        .await;
    world.host.stop(HostStopReason::Stop).await;
}

/// `floti phone` with `args`, in a terminal of the user's own.
fn floti_phone(dirs: &TestDirs, args: &[&str]) -> Command {
    let mut command = dirs.floti_command(env!("CARGO_BIN_EXE_floti"));
    for name in [
        SESSION_ENV,
        LAUNCH_DIR_ENV,
        TOKEN_VAR,
        URL_VAR,
        SESSIONS_URL_VAR,
    ] {
        command.env_remove(name);
    }
    command.arg("phone").args(args);
    command
}

#[tokio::test(flavor = "multi_thread")]
async fn floti_phone_adds_lists_and_removes_a_phone_and_not_from_an_agents_session() {
    let mut world = World::start().await;
    let mut inside = floti_phone(&world.dirs, &["add"]);
    inside.env(SESSION_ENV, "1");
    let refused = run_floti(inside).await;
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("agent's session"));

    let mut adding = floti_phone(&world.dirs, &["add"]).spawn().unwrap();
    let mut said = BufReader::new(adding.stdout.take().unwrap()).lines();
    let (text, said) = tokio::task::spawn_blocking(move || {
        let text = said.find_map(|line| line.ok().filter(|line| line.starts_with("floti:")));
        (text.expect("the code as text"), said)
    })
    .await
    .unwrap();
    world.until(|route, _| route.joined).await;
    let code = PhoneCode::parse(&text).unwrap();
    let (_inside, _) = Phone::new(&world.dirs, "Pixel", &code).gets_in(true).await;
    let rest = tokio::task::spawn_blocking(move || {
        let rest: Vec<String> = said.map_while(Result::ok).collect();
        (rest, adding.wait().unwrap())
    });
    let (rest, status) = tokio::time::timeout(PATIENCE, rest)
        .await
        .expect("it ends")
        .unwrap();
    assert!(status.success());
    assert_eq!(rest.last().map(String::as_str), Some("Added Pixel."));

    let listed = run_floti(floti_phone(&world.dirs, &["list"])).await;
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    assert!(
        listed.contains("Pixel") && listed.contains("Connected"),
        "{listed}"
    );
    let removed = run_floti(floti_phone(&world.dirs, &["remove", "pixel"])).await;
    assert_eq!(String::from_utf8_lossy(&removed.stdout), "Removed Pixel.\n");
    world.until_listed(&[]).await;
    world.host.stop(HostStopReason::Stop).await;
}
