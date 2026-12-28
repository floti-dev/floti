//! Protocol 4.38 says which model a conversation is on and how full its
//! context is.

use floti_protocol::channels::sessions::{
    ContextUse, ConversationEvent, ConversationSnapshot, ModelUse,
};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_38: ProtocolVersion = ProtocolVersion::new(4, 38);

#[test]
fn protocol_4_38_adds_the_model_and_context_of_a_conversation_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_38);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_38)
        .expect("4.38 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    assert_eq!(
        named,
        [
            ("ContextUse", Change::Added),
            ("ConversationEvent", Change::Changed),
            ("ConversationSnapshot", Change::Changed),
            ("ModelUse", Change::Added),
        ]
    );
}

#[test]
fn what_a_4_37_host_says_reads_as_nothing_known_and_what_is_not_known_is_left_out() {
    let plain =
        json!({ "state": "ready", "conversationId": "c", "blocks": [], "hasEarlier": false });
    let snapshot: ConversationSnapshot = serde_json::from_value(plain.clone()).unwrap();
    assert_eq!(snapshot.using, None);
    assert_eq!(serde_json::to_value(&snapshot).unwrap(), plain);

    let plain = json!({ "event": "append", "blocks": [] });
    let event: ConversationEvent = serde_json::from_value(plain.clone()).unwrap();
    assert_eq!(serde_json::to_value(&event).unwrap(), plain);

    let using = ModelUse {
        model: None,
        context: Some(ContextUse {
            tokens: 84_000,
            window: None,
        }),
    };
    assert_eq!(
        serde_json::to_value(using).unwrap(),
        json!({ "context": { "tokens": 84_000 } })
    );
}
