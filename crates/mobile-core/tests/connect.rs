//! The core against a real isolated host, through an SSH server on loopback
//! that runs `floti connect` (`support`). The keystore is a P-256 key in
//! memory that answers in DER, as the OS's do.

mod support;

use std::sync::Arc;

use floti_mobile_core::{
    ConnectError, ConnectOptions, Connection, Pins, SignError, SshSigner, authorized_key, connect,
    new_device_key,
};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{DerSignature, SigningKey};
use support::World;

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

    async fn connect(&self, world: &World, pins: Pins) -> Result<Arc<Connection>, ConnectError> {
        let options = ConnectOptions {
            host: "127.0.0.1".to_owned(),
            port: world.ssh().port(),
            user: "me".to_owned(),
            ssh_public_point: self.public_point(),
            device_key: self.device_key.clone(),
            device_name: Some("test phone".to_owned()),
            pins,
        };
        connect(options, Arc::clone(&self.keystore) as Arc<dyn SshSigner>).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_lists_the_hosts_sessions_and_connects_again_by_its_pins() {
    let world = World::start(0).await;
    let session = world.start_session("my project").await;
    let phone = Phone::new(1);
    phone.install_on(&world);

    let first = phone.connect(&world, Pins::default()).await.unwrap();
    let listed = first
        .request("session:list".to_owned(), "null".to_owned())
        .await
        .unwrap();
    let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(listed[0]["id"], session.id);
    assert_eq!(listed[0]["cwd"], session.cwd);
    let pins = first.pins();
    assert_eq!(
        pins.ssh_host_key,
        Some(world.ssh().key().to_openssh().unwrap())
    );
    first.close().await;

    let again = phone.connect(&world, pins.clone()).await.unwrap();
    assert_eq!(again.pins(), pins);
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
            at: "127.0.0.1".to_owned()
        })
    );
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_or_a_host_with_another_key_than_the_pinned_one_is_refused() {
    let world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let connection = phone.connect(&world, Pins::default()).await.unwrap();
    let pins = connection.pins();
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
        })
    );
    world.stop().await;
}
