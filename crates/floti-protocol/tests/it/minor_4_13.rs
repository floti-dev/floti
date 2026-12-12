//! A client on 4.12 still reads what a host on 4.13 sends, and a client on
//! 4.13 reads a 4.12 host: protocol 4.13 gives each live session the key its
//! backend gives its record (`LiveSession.key`), says when its pid is a
//! process its agent shares between sessions (`LiveSession.sharedProcess`)
//! and when its agent has not yet recorded its folder
//! (`LiveSession.detailsPending`), all three optional, and changes nothing
//! else. A 4.12 client skips the three; a 4.13 client reads a 4.12 host's
//! sessions as keyed by their pid, each its own process.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::LiveSession;
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_12: ProtocolVersion = ProtocolVersion::new(4, 12);
const V4_13: ProtocolVersion = ProtocolVersion::new(4, 13);

const ADDED: [&str; 3] = ["key", "sharedProcess", "detailsPending"];

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_13_keys_each_live_session_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_13);
    let (before, after) = (record_text(V4_12), record_text(V4_13));
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![Difference {
            part: Part::Type,
            name: "LiveSession".to_owned(),
            change: Change::Changed,
        }]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    let live = &after["types"]["LiveSession"];
    let required = live.get("required").and_then(Value::as_array);
    for field in ADDED {
        assert!(live["properties"].get(field).is_some(), "{field}");
        assert!(
            !required.is_some_and(|names| names.iter().any(|name| name == field)),
            "LiveSession.{field} is optional"
        );
    }
}

#[test]
fn a_4_13_client_reads_a_4_12_hosts_session_with_no_key_and_sends_none_back() {
    assert_eq!(negotiate(V4_13, V4_12), Ok(V4_12));
    let older: LiveSession = from_payload(
        &to_payload(&json!({
            "hostSessionId": null,
            "backend": "claude-code",
            "pid": 4068,
            "registered": true,
            "cwd": null,
            "name": null,
            "activity": null,
            "waitingFor": null,
            "message": null,
            "statusSinceMs": null,
            "version": null,
            "entrypoint": null,
            "startedAtMs": null,
            "conversationId": null,
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(older.key, None);
    assert_eq!(older.shared_process, None);
    assert_eq!(older.details_pending, None);
    let wire: Value = from_payload(&to_payload(&older).unwrap()).unwrap();
    for field in ADDED {
        assert!(wire.get(field).is_none(), "{field} is left out: {wire}");
    }
}
