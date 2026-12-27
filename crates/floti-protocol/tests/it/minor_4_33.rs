//! A client on 4.32 and a host on 4.33 talk as before: protocol 4.33 says
//! what the part of a conversation before its snapshot came to.

use floti_protocol::channels::sessions::ConversationSnapshot;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_32: ProtocolVersion = ProtocolVersion::new(4, 32);
const V4_33: ProtocolVersion = ProtocolVersion::new(4, 33);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_33_adds_what_the_blocks_before_a_snapshot_came_to() {
    assert!(PROTOCOL_VERSION >= V4_33);
    assert_eq!(negotiate(V4_33, V4_32), Ok(V4_32));
    let differences = differences(&record_text(V4_32), &record_text(V4_33)).unwrap();
    let named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    assert_eq!(
        named,
        [
            ("ConversationSnapshot", Change::Changed),
            ("EarlierWork", Change::Added),
        ]
    );
}

#[test]
fn a_snapshot_of_a_whole_conversation_reads_as_a_4_32_hosts() {
    let plain =
        json!({ "state": "ready", "conversationId": "c", "blocks": [], "hasEarlier": false });
    let snapshot: ConversationSnapshot = serde_json::from_value(plain.clone()).unwrap();
    assert_eq!(snapshot.before, None);
    assert_eq!(serde_json::to_value(&snapshot).unwrap(), plain);
}
