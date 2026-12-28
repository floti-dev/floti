//! Protocol 4.42 gives a queued text to the agent during its turn.

use floti_protocol::channels::sessions::{ClientMessage, ClientMessageState};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_42: ProtocolVersion = ProtocolVersion::new(4, 42);

#[test]
fn protocol_4_42_adds_sending_a_queued_text_now_and_an_optional_field_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_42);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_42)
        .expect("4.42 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named = |change| {
        differences
            .iter()
            .filter(|difference| (difference.change == Change::Added) == change)
            .map(|difference| difference.name.as_str())
            .collect::<Vec<_>>()
    };
    let mut added = named(true);
    added.sort_unstable();
    assert_eq!(added, ["SendNowRequest", "SentNow", "session:sendNow"]);
    assert_eq!(named(false), ["ClientMessage"]);
}

#[test]
fn a_text_says_it_can_be_sent_now_only_when_it_can_and_one_of_an_older_host_cannot() {
    let older = json!({
        "id": 7,
        "text": "go on",
        "at": 1_791_536_000_000_u64,
        "state": "queued",
        "waitsFor": "working",
    });
    let mut message: ClientMessage = serde_json::from_value(older).unwrap();
    assert_eq!(message.state, ClientMessageState::Queued);
    assert!(!message.can_send_now);
    let said = serde_json::to_value(&message).unwrap();
    assert!(said.get("canSendNow").is_none(), "{said}");
    message.can_send_now = true;
    assert_eq!(
        serde_json::to_value(&message).unwrap()["canSendNow"],
        json!(true)
    );
}
