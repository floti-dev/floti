//! A client on 4.23 and a host on 4.24 talk as before: protocol 4.24 adds
//! reading what an ended command last printed, and changes nothing else.

use floti_protocol::channels::sessions::{SessionLastLinesRequest, SessionLastLinesResult};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_23: ProtocolVersion = ProtocolVersion::new(4, 23);
const V4_24: ProtocolVersion = ProtocolVersion::new(4, 24);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_24_adds_an_ended_commands_last_lines_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_24);
    assert_eq!(negotiate(V4_24, V4_23), Ok(V4_23));
    let added = |part: Part, name: &str| Difference {
        part,
        name: name.to_owned(),
        change: Change::Added,
    };
    let mut found = differences(&record_text(V4_23), &record_text(V4_24)).unwrap();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(
        found,
        [
            added(Part::Type, "SessionLastLinesRequest"),
            added(Part::Type, "SessionLastLinesResult"),
            added(Part::Channel, "session:lastLines"),
        ]
    );
}

#[test]
fn the_question_and_its_answer_have_the_shape_clients_build_against() {
    assert_eq!(
        serde_json::to_value(SessionLastLinesRequest { host_session_id: 4 }).unwrap(),
        json!({ "hostSessionId": 4 })
    );
    assert_eq!(
        serde_json::to_value(SessionLastLinesResult {
            lines: vec!["1 failed".into()],
        })
        .unwrap(),
        json!({ "lines": ["1 failed"] })
    );
}
