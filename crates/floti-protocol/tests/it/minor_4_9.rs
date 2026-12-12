//! A client on 4.8 still reads what a host on 4.9 sends, and that host still
//! reads what the client sends: protocol 4.9 adds a live session's
//! background job (`LiveSession.background`, absent for any other session)
//! and two requests on one (`session:openBackground`,
//! `session:stopBackground`), and changes nothing else. A 4.8 client skips
//! the field and never asks either; a 4.9 client reads a 4.8 host's sessions
//! as none in the background.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::LiveSession;
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_8: ProtocolVersion = ProtocolVersion::new(4, 8);
const V4_9: ProtocolVersion = ProtocolVersion::new(4, 9);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_9_adds_background_sessions_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_9);
    let (before, after) = (record_text(V4_8), record_text(V4_9));
    let found = differences(&before, &after).unwrap();
    let part = |part: Part, name: &str, change: Change| Difference {
        part,
        name: name.to_owned(),
        change,
    };
    for expected in [
        part(Part::Channel, "session:openBackground", Change::Added),
        part(Part::Channel, "session:stopBackground", Change::Added),
        part(Part::Type, "LiveSession", Change::Changed),
    ] {
        assert!(found.contains(&expected), "{expected:?} in {found:?}");
    }
    for difference in &found {
        let added_type = difference.part == Part::Type && difference.change == Change::Added;
        let known = [
            "session:openBackground",
            "session:stopBackground",
            "LiveSession",
            "SessionsOverview",
        ]
        .contains(&difference.name.as_str());
        assert!(
            added_type || known,
            "4.9 changes nothing else: {difference:?}"
        );
        assert_ne!(difference.change, Change::Removed, "{difference:?}");
    }
    let after: Value = serde_json::from_str(&after).unwrap();
    let live = &after["types"]["LiveSession"];
    assert!(live["properties"].get("background").is_some());
    assert!(
        !live["required"]
            .as_array()
            .is_some_and(|names| names.iter().any(|name| name == "background")),
        "LiveSession.background is optional"
    );
}

#[test]
fn a_4_9_client_reads_a_4_8_hosts_session_as_none_in_the_background() {
    assert_eq!(negotiate(V4_9, V4_8), Ok(V4_8));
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
    assert_eq!(older.background, None);
    let wire: Value = from_payload(&to_payload(&older).unwrap()).unwrap();
    assert!(
        wire.get("background").is_none(),
        "a 4.8 client is sent nothing it does not know: {wire}"
    );
}
