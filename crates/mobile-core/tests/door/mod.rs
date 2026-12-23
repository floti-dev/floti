//! A host reached by its own door, by a phone that was added by a code.

use floti_mobile_core::{
    CloseReason, ConnectError, ConnectOptions, ConnectionState, Door, HostCode, Pins, Reach,
    read_code,
};
use floti_protocol::noise::{KeyPair, PrivateKey};
use floti_route::testkit::Relay;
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

    let (again, mut told) = phone.connection_with(phone.at_the_door(&door, &key, None));
    again.connect().await.unwrap();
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
