//! What comes of the rules' orders: a loopback stand-in for the relay, and
//! sessions that are only said to be. What is told and when is `rules.rs`'s
//! to show, and real sessions are `tests/it/contract`'s.

use floti_protocol::BackendId;
use floti_protocol::channels::common::NotifyLevel;
use floti_protocol::channels::push::PushAddress;
use floti_protocol::push::{PushKind, PushMessage};

use super::rules::Doing;
use super::*;
use crate::testkit::{PushRelay, TestDirs, eventually};

/// Sessions nobody looks at, whose agent keeps no record Floti reads.
struct Unread;

impl Sessions for Unread {
    fn watching(&self, _session: u64) -> Phones {
        Phones::new()
    }

    fn who(&self, session: u64) -> Option<Who> {
        Some(Who {
            name: format!("session {session}"),
            agent: BackendId::claude_code(),
            folder: "shop".to_owned(),
            level: NotifyLevel::Every,
            read: false,
        })
    }

    fn conversation(&self, _session: u64) -> Option<(Arc<dyn AgentBackend>, String)> {
        None
    }

    fn resumed(&self, _session: u64) -> bool {
        false
    }
}

struct World {
    push: Push,
    relay: PushRelay,
    host: PublicKey,
    /// The phones' keys, each device's own among them.
    phones: [KeyPair; 2],
    dirs: TestDirs,
}

impl World {
    async fn new() -> Self {
        let dirs = TestDirs::new();
        let relay = PushRelay::start().await;
        let host = KeyPair::generate().unwrap();
        let world = Self {
            host: host.public(),
            push: Push::new(host, dirs.data.join(PUSH_PHONES_FILE), Box::new(Unread)),
            relay,
            phones: [KeyPair::generate().unwrap(), KeyPair::generate().unwrap()],
            dirs,
        };
        world.push.follow(world.relay.url(), false);
        world.push.observe(vec![]);
        world
    }

    /// Phone `phone` registers at `address`.
    fn register(&self, phone: usize, address: &str) {
        let key = self.phones[phone].public();
        let registration = PushRegistration {
            address: PushAddress {
                kind: "fcm".to_owned(),
                value: address.to_owned(),
            },
            key: Bytes(key.as_bytes().to_vec()),
        };
        self.push.register(key, registration).unwrap();
    }

    /// `session` works and has then finished.
    fn finishes(&self, session: u64) {
        for doing in [Doing::Working, Doing::Idle] {
            self.push.observe(vec![Now {
                id: session,
                doing: Some(doing),
                since: None,
                prompt: None,
                waiting_for: None,
            }]);
        }
    }

    /// The next message, as phone `phone` reads it, and where it went.
    async fn next(&mut self, phone: usize) -> (String, PushMessage) {
        let handed = self.relay.next().await;
        let opened = PushMessage::open(&handed.sealed, &self.phones[phone], &[self.host]);
        let (_, message) = opened.expect("the phone opens it");
        let other = PushMessage::open(&handed.sealed, &self.phones[1 - phone], &[self.host]);
        assert!(other.is_err(), "another phone cannot");
        assert_eq!(handed.urgent, message.kind != PushKind::Gone);
        (handed.to, message)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_leaves_the_host_before_a_phone_registers_or_after_it_unregisters() {
    let mut world = World::new().await;
    world.finishes(1);
    world.register(0, "first");
    world.finishes(2);
    let (to, message) = world.next(0).await;
    assert_eq!((to.as_str(), message.session), ("first", 2));
    assert_eq!((message.kind, message.text), (PushKind::Finished, None));
    // Session 1 ended, which nobody was told of.

    world.register(1, "second");
    world.push.unregister(&world.phones[0].public()).unwrap();
    world.finishes(3);
    let (to, message) = world.next(1).await;
    assert_eq!((to.as_str(), message.session), ("second", 3));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_whose_address_is_gone_is_forgotten_and_a_new_one_takes_its_place() {
    let mut world = World::new().await;
    world.register(0, "old");
    world.register(1, "other");
    world.relay.answer(410);
    world.finishes(1);
    world.relay.next().await;
    world.relay.next().await;
    let file = world.dirs.data.join(PUSH_PHONES_FILE);
    eventually("both to be forgotten", || {
        let kept = std::fs::read_to_string(&file).ok()?;
        (!kept.contains("old") && !kept.contains("other")).then_some(())
    })
    .await;

    world.relay.answer(202);
    world.register(0, "new");
    world.finishes(2);
    // Session 1, which the phone was told of, has ended.
    for (session, kind) in [(1, PushKind::Gone), (2, PushKind::Finished)] {
        let (to, message) = world.next(0).await;
        assert_eq!((to.as_str(), message.session), ("new", session));
        assert_eq!(message.kind, kind);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_writes_is_sent_with_its_text_or_it_hears_why_not() {
    let mut world = World::new().await;
    let write = |world: &World| world.push.write(1, "All done.".to_owned(), false);
    assert_eq!(write(&world), Err(Unsent::NoPhone));
    world.register(0, "first");
    assert_eq!(write(&world), Ok(()));
    let (to, message) = world.next(0).await;
    assert_eq!((to.as_str(), message.kind), ("first", PushKind::Message));
    assert_eq!(message.name, "session 1");
    assert_eq!(message.text.as_deref(), Some("All done."));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_device_last_used_decides_unless_the_setting_or_the_user_says_otherwise() {
    let mut world = World::new().await;
    let computer = KeyPair::generate().unwrap().public();
    let write = |world: &World, asked| world.push.write(1, "Look.".to_owned(), asked);
    world.register(0, "phone");
    world.push.used(computer).unwrap();
    world.finishes(1);
    assert_eq!(write(&world, false), Err(Unsent::AtComputer));
    assert_eq!(write(&world, true), Ok(()));
    // The first to come: the end of the turn was not sent.
    assert_eq!(world.next(0).await.1.kind, PushKind::Message);

    world.push.follow(world.relay.url(), true);
    world.finishes(2);
    assert_eq!(world.next(0).await.1.kind, PushKind::Finished);
    world.push.follow(world.relay.url(), false);
    world.finishes(2);
    assert_eq!(world.next(0).await.1.kind, PushKind::Gone);

    world.push.used(world.phones[0].public()).unwrap();
    world.finishes(2);
    assert_eq!(world.next(0).await.1.kind, PushKind::Finished);
}

#[test]
fn a_turns_last_text_is_the_one_its_record_ends_with() {
    let block = |at: u64, body| ConversationBlock {
        id: at.to_string(),
        at,
        body,
        pictures: Vec::new(),
    };
    let user = |at| {
        let text = "do it".to_owned();
        block(at, BlockBody::User { text })
    };
    let says = |at, text: &str| {
        let text = text.to_owned();
        block(at, BlockBody::Assistant { text })
    };
    let thinks = |at| {
        let text = "so".to_owned();
        block(at, BlockBody::Thinking { text })
    };
    let began = 50_000;
    let last = |blocks: &[ConversationBlock]| last_said(blocks, began);
    let done = Some("Done.".to_owned());
    assert_eq!(last(&[user(50_000), says(51_000, " Done.\n")]), done);
    assert_eq!(last(&[says(51_000, "Done."), thinks(51_001)]), done);
    // The turn before's, and none yet.
    assert_eq!(last(&[says(40_000, "Done.")]), None);
    assert_eq!(last(&[says(51_000, "Done."), user(52_000)]), None);
    assert_eq!(last(&[says(51_000, " ")]), None);
    assert_eq!(last(&[]), None);
}
