//! A host reached by its own door, by a phone that was added by a code.

use floti_host::testkit::PATIENCE;
use floti_mobile_core::{
    CloseReason, ConnectError, ConnectOptions, ConnectionState, Door, HostCode, Pins, Reach,
    read_code,
};
use floti_protocol::channel::RequestChannel as _;
use floti_protocol::channels::host::HostPing;
use floti_protocol::channels::route::HostWire;
use floti_protocol::early::{EARLY_EVENTS, EARLY_REQUESTS, Early, EarlyAsk};
use floti_protocol::message::{Hello, Response};
use floti_protocol::noise::{KeyPair, PrivateKey, Responder, ResponderStep};
use floti_protocol::{
    Capability, FrameDecoder, HostIdentity, Message, PROTOCOL_VERSION, Payload, ProtocolVersion,
    encode_frame,
};
use floti_route::testkit::Relay;
use floti_route::{Connection as RouteConnection, Host, RecvStream, SendStream, bind_host};
use serde_json::{Value, json};

use super::support::World;
use super::{Phone, request};

impl Phone {
    /// What goes to the host's `door`, held to `floti_host_key`: with a code's
    /// `secret`, or as a phone the host knows.
    pub fn at_the_door(
        &self,
        door: &Door,
        floti_host_key: &str,
        secret: Option<&str>,
    ) -> ConnectOptions {
        let pins = Pins {
            ssh_host_key: None,
            floti_host_key: Some(floti_host_key.to_owned()),
            ..Pins::default()
        };
        ConnectOptions {
            reach: Reach::Door {
                door: door.clone(),
                secret: secret.map(str::to_owned),
            },
            ..self.options(0, pins)
        }
    }

    /// What the host's list of phones has it by.
    fn id(&self) -> String {
        let key = <[u8; 32]>::try_from(&self.device_key[..]).unwrap();
        let pair = KeyPair::from_private(PrivateKey::from_bytes(key)).unwrap();
        pair.public().fingerprint()
    }
}

/// A phone that expects another key at the door is told so, and neither goes in
/// nor uses up the code.
#[tokio::test(flavor = "multi_thread")]
async fn a_door_is_gone_through_only_to_the_pinned_key() {
    let relay = Relay::start().await;
    let world = World::start(0).await;
    world.be_reached(Some(relay.url())).await;
    let (asked_by, code) = world.phone_code().await;
    let code = read_code(&code).unwrap();
    let phone = Phone::new(1);

    let another = KeyPair::generate().unwrap().public();
    let to_another = phone.at_the_door(&code.door, &another.to_hex(), Some(&code.secret));
    let (held, _) = phone.connection_with(to_another.clone());
    let changed = ConnectError::HostKeyChanged {
        at: "the computer".to_owned(),
        pinned: another.fingerprint(),
        offered: None,
    };
    assert_eq!(held.connect().await.err(), Some(changed));

    let (unheld, _) = phone.connection_with(ConnectOptions {
        pins: Pins::default(),
        ..to_another
    });
    let refused = unheld.connect().await.err();
    assert!(
        matches!(refused, Some(ConnectError::InvalidOptions { .. })),
        "{refused:?}"
    );

    let right = phone.at_the_door(&code.door, &code.floti_host_key, Some(&code.secret));
    let (first, _) = phone.connection_with(right);
    first.connect().await.unwrap();
    first.close().await;
    drop(asked_by);
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_added_by_a_code_and_comes_back_by_its_key_until_it_is_removed() {
    let relay = Relay::start().await;
    let world = World::start(0).await;
    world.be_reached(Some(relay.url())).await;
    let (asked_by, code) = world.phone_code().await;
    let code = read_code(&code).unwrap();
    let HostCode {
        door,
        floti_host_key: key,
        secret,
    } = code;

    let phone = Phone::new(1);
    let (first, _) = phone.connection_with(phone.at_the_door(&door, &key, Some(&secret)));
    let connected = first.connect().await.unwrap();
    assert_eq!(connected.pins.floti_host_key.as_ref(), Some(&key));
    assert_eq!(connected.pins.ssh_host_key, None);
    assert_eq!(connected.fingerprints.ssh_host_key, None);
    let sessions = request(&first, "session:list", Value::Null).await;
    assert_eq!(sessions, json!([]));
    first.close().await;

    // The host said that it takes the first asks in the first message.
    let mut known = phone.at_the_door(&door, &key, None);
    known.pins = connected.pins;
    assert!(known.pins.takes_early);
    let (again, mut told) = phone.connection_with(known);
    assert!(again.connect().await.unwrap().pins.takes_early);
    let sessions = request(&again, "session:list", Value::Null).await;
    assert_eq!(sessions, json!([]));
    assert!(again.probe(20_000).await);
    assert_eq!(world.ssh().times_asked("connect"), 0);

    // The code has let its one phone in, and nobody comes without one.
    let at = || "the computer".to_owned();
    let stranger = Phone::new(2);
    for (secret, refused) in [
        (Some(&secret[..]), ConnectError::CodeSpent { at: at() }),
        (None, ConnectError::NotLetIn { at: at() }),
    ] {
        let (late, _) = stranger.connection_with(stranger.at_the_door(&door, &key, secret));
        assert_eq!(late.connect().await.err(), Some(refused));
    }

    world.remove_phone(&phone.id()).await;
    let reason = told
        .until(|state| match state {
            ConnectionState::Closed { reason } => Some(reason.clone()),
            _ => None,
        })
        .await;
    assert_eq!(reason, CloseReason::Removed);
    let (back, _) = phone.connection_with(phone.at_the_door(&door, &key, None));
    let refused = back.connect().await.err();
    assert_eq!(refused, Some(ConnectError::NotLetIn { at: at() }));
    drop(asked_by);
    world.stop().await;
}

/// The key of a stand-in host's endpoint.
const ENDPOINT: [u8; 32] = [7; 32];

/// The door of a host of this test's own, which `relay` leads to.
struct StandIn {
    host: Host,
    pair: KeyPair,
    door: Door,
}

impl StandIn {
    async fn at(relay: &Relay) -> Self {
        let relays = vec![relay.url().to_owned()];
        let id = Host::public_key(&ENDPOINT);
        Self {
            host: bind_host(&ENDPOINT, &relays).await.unwrap(),
            pair: KeyPair::generate().unwrap(),
            door: Door {
                endpoint: id.iter().map(|byte| format!("{byte:02x}")).collect(),
                relays,
            },
        }
    }

    /// The next to come, who says that it is a phone the host knows.
    async fn comes(&self) -> (RouteConnection, SendStream, RecvStream) {
        let connection = self.host.accept().await.unwrap().await.unwrap();
        let (send, mut recv) = connection.accept_bi().await.unwrap();
        let mut said = [0];
        recv.read_exact(&mut said).await.unwrap();
        assert_eq!(said, [HostWire::KNOWN]);
        (connection, send, recv)
    }

    /// The welcome to `hello`, with the capabilities `capable` keeps.
    fn welcome(hello: &Hello, capable: impl Fn(Capability) -> bool) -> Message {
        let identity = HostIdentity {
            protocol: PROTOCOL_VERSION,
            host_version: "1.0.0".to_owned(),
            backends: Vec::new(),
            computer: None,
        };
        let (mut welcome, _) = identity.answer(hello);
        if let Message::Welcome(welcome) = &mut welcome {
            welcome.capabilities.retain(|each| capable(*each));
        }
        welcome
    }
}

/// One Noise message, with its length before it.
async fn noise(recv: &mut RecvStream) -> Vec<u8> {
    let mut len = [0; 2];
    recv.read_exact(&mut len).await.unwrap();
    let mut message = vec![0; u16::from_be_bytes(len).into()];
    recv.read_exact(&mut message).await.unwrap();
    [&len[..], &message].concat()
}

/// A phone that knows `host`, which said that it takes an early message.
fn known_to(phone: &Phone, host: &StandIn) -> ConnectOptions {
    let mut options = phone.at_the_door(&host.door, &host.pair.public().to_hex(), None);
    options.pins.takes_early = true;
    options
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_app_asks_for_first_comes_by_the_first_message() {
    let relay = Relay::start().await;
    let host = StandIn::at(&relay).await;
    let phone = Phone::new(1);
    let (connection, _) = phone.connection_with(known_to(&phone, &host));

    // It takes one connection and no more.
    let answers = async {
        let (connection, mut send, mut recv) = host.comes().await;
        let first = noise(&mut recv).await;
        let responder = Responder::taking_early(&host.pair).unwrap();
        let Ok(ResponderStep::Received { device, .. }) = responder.push(&first) else {
            panic!("a first message");
        };
        let early = Early::read(device.early()).unwrap();
        assert_eq!(early.asks.len(), EARLY_REQUESTS.len() + EARLY_EVENTS.len());
        let list = early.asks.iter().find_map(|ask| match ask {
            EarlyAsk::Request(request) => Some(request.id),
            EarlyAsk::Subscribe(_) => None,
        });
        let (mut transport, answer) = device.accept().unwrap();
        let answered = [
            StandIn::welcome(&early.hello, |each| each == Capability::Early),
            Message::Response(Response {
                id: list.unwrap(),
                payload: Payload::Array(vec!["the list".into()]),
            }),
        ];
        let answered = answered.map(|each| encode_frame(&each).unwrap()).concat();
        send.write_all(&answer).await.unwrap();
        send.write_all(&transport.seal(&answered).unwrap())
            .await
            .unwrap();
        // It says at once that it is there itself.
        let said = transport.open(&noise(&mut recv).await).unwrap();
        let mut decoder = FrameDecoder::new();
        decoder.push(&said);
        let said = decoder.next_message().unwrap();
        assert!(matches!(said, Some(Message::Request(ping)) if ping.channel == HostPing::NAME));
        (connection, send, recv)
    };
    let (_open, connected) = tokio::join!(answers, connection.connect());
    assert!(connected.unwrap().pins.takes_early);
    let sessions = request(&connection, "session:list", Value::Null).await;
    assert_eq!(sessions, json!(["the list"]));
    connection.close().await;
    host.host.close().await;
}

/// A host that took an early message once and is an older one now closes the
/// connection as it reads one's length. The phone comes again as it does to any
/// older host, and no error is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_no_longer_takes_an_early_message_is_come_to_without_one() {
    let relay = Relay::start().await;
    let host = StandIn::at(&relay).await;
    let phone = Phone::new(1);
    // It could not read it, or says nothing of why.
    for code in [HostWire::OTHER_KEY, 0] {
        comes_again(&phone, &host, code).await;
    }
    host.host.close().await;
}

async fn comes_again(phone: &Phone, host: &StandIn, code: u32) {
    let (connection, _) = phone.connection_with(known_to(phone, host));
    let older = async {
        let (first, _send, mut recv) = host.comes().await;
        assert!(noise(&mut recv).await.len() > 2 + 96);
        first.close(code.into(), b"");

        let (second, mut send, mut recv) = host.comes().await;
        let first = noise(&mut recv).await;
        let responder = Responder::new(&host.pair).unwrap();
        let Ok(ResponderStep::Received { device, .. }) = responder.push(&first) else {
            panic!("a first message with nothing in it");
        };
        let (mut transport, answer) = device.accept().unwrap();
        send.write_all(&answer).await.unwrap();
        let said = transport.open(&noise(&mut recv).await).unwrap();
        let mut decoder = FrameDecoder::new();
        decoder.push(&said);
        let Some(Message::Hello(hello)) = decoder.next_message().unwrap() else {
            panic!("hello comes next");
        };
        let welcome = StandIn::welcome(&hello, |each| each != Capability::Early);
        let welcome = transport.seal(&encode_frame(&welcome).unwrap()).unwrap();
        send.write_all(&welcome).await.unwrap();
        (second, send, recv)
    };
    let (_open, connected) = tokio::join!(older, connection.connect());
    assert!(!connected.unwrap().pins.takes_early);
    connection.close().await;
}

/// What a host has against a phone it says to the early message, and the phone
/// tells it and does not come again.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_host_has_against_the_phone_is_told_at_the_first_try() {
    let relay = Relay::start().await;
    let host = StandIn::at(&relay).await;
    let phone = Phone::new(1);
    let connect = async || {
        let (connection, _) = phone.connection_with(known_to(&phone, &host));
        let connected = tokio::time::timeout(PATIENCE, connection.connect()).await;
        connected.expect("it does not come again").err().unwrap()
    };
    let at = || "the computer".to_owned();

    let removed = async {
        let (connection, _send, mut recv) = host.comes().await;
        noise(&mut recv).await;
        connection.close(HostWire::NOT_LET_IN.into(), b"");
    };
    let ((), told) = tokio::join!(removed, connect());
    assert_eq!(told, ConnectError::NotLetIn { at: at() });

    let accepts = async || {
        let (connection, send, mut recv) = host.comes().await;
        let first = noise(&mut recv).await;
        let responder = Responder::taking_early(&host.pair).unwrap();
        let Ok(ResponderStep::Received { device, .. }) = responder.push(&first) else {
            panic!("a first message");
        };
        let early = Early::read(device.early()).unwrap();
        let (transport, answer) = device.accept().unwrap();
        ((connection, recv), send, early.hello, transport, answer)
    };
    let another = async {
        let (open, mut send, _, _, mut answer) = accepts().await;
        *answer.last_mut().unwrap() ^= 1;
        send.write_all(&answer).await.unwrap();
        (open, send)
    };
    let (_open, told) = tokio::join!(another, connect());
    let pinned = host.pair.public().fingerprint();
    assert_eq!(
        told,
        ConnectError::HostKeyChanged {
            at: at(),
            pinned,
            offered: None
        }
    );

    let newer = async {
        let (open, mut send, hello, mut transport, answer) = accepts().await;
        let identity = HostIdentity {
            protocol: ProtocolVersion::new(PROTOCOL_VERSION.major + 1, 0),
            host_version: "9.0.0".to_owned(),
            backends: Vec::new(),
            computer: None,
        };
        let refused = encode_frame(&identity.answer(&hello).0).unwrap();
        send.write_all(&answer).await.unwrap();
        let refused = transport.seal(&refused).unwrap();
        send.write_all(&refused).await.unwrap();
        (open, send)
    };
    let (_open, told) = tokio::join!(newer, connect());
    assert!(
        matches!(told, ConnectError::VersionMismatch { .. }),
        "{told:?}"
    );
    host.host.close().await;
}
