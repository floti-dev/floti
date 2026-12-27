//! A client on 4.15 still reads what a host on 4.16 sends, and a host on
//! 4.16 reads what that client sends: protocol 4.16 adds keyed channels (a
//! subscription may name a `key`, optional), the conversation of a session
//! and the messages clients queue for it, and changes nothing else. A 4.15
//! client sends no key, and what it sends is the same bytes as before.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::{
    BlockBody, ConversationBlock, ConversationEvent, HostSessionKey, SessionConversation,
    SessionMessages, ToolOutput, ToolState,
};
use floti_protocol::message::{ErrorCode, Subscribe};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{
    Catalogue, ClientChannels, EventChannel, PROTOCOL_VERSION, Payload, ProtocolVersion,
};
use serde_json::{Value, json};

const V4_15: ProtocolVersion = ProtocolVersion::new(4, 15);
const V4_16: ProtocolVersion = ProtocolVersion::new(4, 16);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

fn subscribe(subscription: u64, channel: &str, key: Option<Value>) -> Subscribe {
    Subscribe {
        subscription,
        channel: channel.to_owned(),
        key: key.map(|key| to_payload(&key).unwrap()),
    }
}

fn topic(session: u64) -> Payload {
    to_payload(&HostSessionKey {
        host_session_id: session,
    })
    .unwrap()
}

#[test]
fn protocol_4_16_adds_the_conversation_channels_and_a_subscriptions_key_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_16);
    let (before, after) = (record_text(V4_15), record_text(V4_16));
    let differences = differences(&before, &after).unwrap();
    let channels: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.part == Part::Channel)
        .map(|difference| {
            assert_eq!(difference.change, Change::Added, "{difference}");
            difference.name.as_str()
        })
        .collect();
    assert_eq!(
        channels,
        [
            "conversation:before",
            "session:cancelQueued",
            "session:conversation",
            "session:enqueue",
            "session:messages",
        ]
    );
    let changed: Vec<&Difference> = differences
        .iter()
        .filter(|difference| difference.change != Change::Added)
        .collect();
    assert!(
        changed
            .iter()
            .all(|difference| difference.part == Part::Type
                && ["Message", "Subscribe"].contains(&difference.name.as_str())),
        "{changed:?}"
    );
}

#[test]
fn a_4_15_client_is_welcomed_and_its_subscriptions_are_the_same_on_the_wire() {
    assert_eq!(negotiate(V4_16, V4_15), Ok(V4_15));
    let wire: Value =
        from_payload(&to_payload(&subscribe(7, "session:exit", None)).unwrap()).unwrap();
    assert_eq!(
        wire,
        json!({ "subscription": 7, "channel": "session:exit" })
    );
    let read: Subscribe = from_payload(&to_payload(&wire).unwrap()).unwrap();
    assert_eq!(read.key, None);
    let catalogue = Catalogue::protocol();
    let mut client = ClientChannels::new(&catalogue, floti_protocol::CapabilitySet::default());
    client.subscribe(&read).unwrap();
    assert_eq!(client.subscriptions_to("session:exit"), [7]);
    assert_eq!(client.subscriptions_to_topic("session:exit", None), [7]);
}

#[test]
fn each_keyed_subscription_follows_its_own_topic() {
    let catalogue = Catalogue::protocol();
    let mut client = ClientChannels::new(&catalogue, floti_protocol::CapabilitySet::default());
    let name = SessionConversation::NAME;
    client
        .subscribe(&subscribe(1, name, Some(json!({ "hostSessionId": 4 }))))
        .unwrap();
    // A field this version does not know leaves it the same topic.
    client
        .subscribe(&subscribe(
            2,
            name,
            Some(json!({ "later": true, "hostSessionId": 4 })),
        ))
        .unwrap();
    client
        .subscribe(&subscribe(3, name, Some(json!({ "hostSessionId": 9 }))))
        .unwrap();
    client
        .subscribe(&subscribe(
            4,
            SessionMessages::NAME,
            Some(json!({ "hostSessionId": 9 })),
        ))
        .unwrap();
    assert_eq!(client.subscriptions_to_topic(name, Some(&topic(4))), [1, 2]);
    assert_eq!(client.subscriptions_to_topic(name, Some(&topic(9))), [3]);
    assert_eq!(client.key_of(3), Some(&topic(9)));
    let followed: Vec<u64> = client
        .keys::<SessionConversation>()
        .into_iter()
        .map(|key| key.host_session_id)
        .collect();
    assert_eq!(followed, [4, 4, 9]);
    client.unsubscribe(3);
    assert!(
        client
            .subscriptions_to_topic(name, Some(&topic(9)))
            .is_empty()
    );
}

#[test]
fn a_keyed_channel_refuses_a_subscription_with_no_key_or_one_that_does_not_fit() {
    let catalogue = Catalogue::protocol();
    let mut client = ClientChannels::new(&catalogue, floti_protocol::CapabilitySet::default());
    for key in [None, Some(json!({ "hostSessionId": "four" }))] {
        let refused = client
            .subscribe(&subscribe(1, SessionConversation::NAME, key))
            .unwrap_err();
        assert_eq!(refused.code, ErrorCode::BadPayload);
        assert!(client.keys::<SessionConversation>().is_empty());
    }
}

#[test]
fn a_block_carries_its_kind_beside_its_id() {
    let event = ConversationEvent::Update {
        block: ConversationBlock {
            id: "a:1".to_owned(),
            at: 1_767_225_600_000,
            body: BlockBody::Tool {
                name: "Read".to_owned(),
                summary: "src/main.rs".to_owned(),
                state: ToolState::Done,
                output: Some(ToolOutput {
                    text: "fn main() {}".to_owned(),
                    truncated: false,
                }),
                edits: Vec::new(),
                todos: Vec::new(),
                artifact: None,
            },
            pictures: Vec::new(),
        },
    };
    let payload = to_payload(&event).unwrap();
    assert_eq!(
        from_payload::<Value>(&payload).unwrap(),
        json!({
            "event": "update",
            "block": {
                "id": "a:1",
                "at": 1_767_225_600_000_u64,
                "kind": "tool",
                "name": "Read",
                "summary": "src/main.rs",
                "state": "done",
                "output": { "text": "fn main() {}", "truncated": false },
            },
        })
    );
    assert_eq!(from_payload::<ConversationEvent>(&payload).unwrap(), event);
}
