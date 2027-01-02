//! Protocol 4.51 brings timings: how long a phone's connections and its
//! openings of a chat took, and how long the host took with a conversation.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::{ConversationSnapshot, ConversationState};
use floti_protocol::channels::timings::{SentTiming, Timing};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_50: ProtocolVersion = ProtocolVersion::new(4, 50);
const V4_51: ProtocolVersion = ProtocolVersion::new(4, 51);

#[test]
fn protocol_4_51_only_adds_to_what_4_50_had() {
    assert!(PROTOCOL_VERSION >= V4_51);
    assert_eq!(negotiate(V4_51, V4_50), Ok(V4_50));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_51)
        .expect("4.51 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let mut changed: Vec<_> = differences
        .iter()
        .map(|difference| {
            assert_ne!(difference.change, Change::Removed, "{}", difference.name);
            difference.name.as_str()
        })
        .collect();
    changed.sort_unstable();
    assert_eq!(
        changed,
        [
            "ConnectionSteps",
            "ConversationSnapshot",
            "SentTiming",
            "Timing",
            "TimingNetwork",
            "TimingWay",
            "timings:add",
            "timings:wanted",
        ]
    );
}

/// As the host reads one: from the protocol's own form.
fn read(timing: &Value) -> Result<Timing, String> {
    from_payload(&to_payload(timing).unwrap())
}

fn connection() -> Value {
    json!({
        "kind": "connection", "made": true, "steps": { "tcp": 80, "list": 20 },
        "bytes": 5_000, "way": "relayed", "network": "mobile",
    })
}

fn opening() -> Value {
    json!({
        "kind": "opening", "connected": true, "had": false, "askedMs": 4, "firstMs": 90,
        "wholeMs": 210, "drawnMs": 300, "hostMs": 12, "bytes": 46_000, "way": "direct",
        "network": "wifi",
    })
}

#[test]
fn a_timing_is_read_and_written_as_it_was_sent() {
    for timing in [connection(), opening()] {
        let read = read(&timing).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), timing);
    }
}

#[test]
fn a_timing_is_sent_with_how_long_ago_it_was_and_nothing_else() {
    let sent = |value: Value| from_payload::<SentTiming>(&to_payload(&value).unwrap());
    let timing = opening();
    assert_eq!(
        sent(json!({ "agoMs": 40, "timing": timing }))
            .unwrap()
            .ago_ms,
        40
    );
    assert!(sent(json!({ "agoMs": 40, "timing": timing, "session": 4 })).is_err());
    assert!(sent(json!({ "agoMs": "a while", "timing": timing })).is_err());
}

#[test]
fn a_timing_with_anything_but_numbers_booleans_and_fixed_words_is_refused() {
    let with = |mut timing: Value, at: &str, value: Value| {
        *timing.pointer_mut(at).expect("a field") = value;
        timing
    };
    // Every field there is, with a text in its place.
    for timing in [connection(), opening()] {
        for field in timing.as_object().unwrap().keys() {
            let spoilt = with(timing.clone(), &format!("/{field}"), json!("a name"));
            assert!(read(&spoilt).is_err(), "{field}");
        }
        let mut more = timing.clone();
        more["session"] = json!(4);
        assert!(read(&more).is_err(), "a field of no timing");
    }
    assert!(read(&with(connection(), "/steps/tcp", json!("studio"))).is_err());
    let mut steps = connection();
    steps["steps"]["host"] = json!(1);
    assert!(read(&steps).is_err(), "a step of none");
    assert!(read(&with(opening(), "/askedMs", json!(-1))).is_err());
    assert!(read(&json!({ "kind": "message" })).is_err());
}

#[test]
fn an_older_host_does_not_say_how_long_it_took() {
    let told = json!({
        "state": "none", "conversationId": null, "blocks": [], "hasEarlier": false,
    });
    let snapshot: ConversationSnapshot = serde_json::from_value(told.clone()).unwrap();
    assert_eq!(snapshot.state, ConversationState::None);
    assert_eq!(snapshot.took_ms, None);
    assert_eq!(serde_json::to_value(snapshot).unwrap(), told);
}
