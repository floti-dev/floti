//! A client on 4.24 and a host on 4.25 talk as before: protocol 4.25 adds how
//! far a program says it is, and what one in a plain terminal reports, and
//! changes nothing else.

use floti_protocol::channels::sessions::{
    PlainTerminal, SessionActivity, SessionActivityState, TerminalReport,
};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_24: ProtocolVersion = ProtocolVersion::new(4, 24);
const V4_25: ProtocolVersion = ProtocolVersion::new(4, 25);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_25_adds_what_a_program_reports_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_25);
    assert_eq!(negotiate(V4_25, V4_24), Ok(V4_24));
    let found = differences(&record_text(V4_24), &record_text(V4_25)).unwrap();
    assert!(
        found.contains(&Difference {
            part: Part::Type,
            name: "TerminalReport".to_owned(),
            change: Change::Added,
        }),
        "{found:?}"
    );
    let mut named: Vec<&str> = found.iter().map(|each| each.name.as_str()).collect();
    named.sort_unstable();
    named.dedup();
    assert_eq!(
        named,
        ["PlainTerminal", "SessionActivityState", "TerminalReport"]
    );
}

#[test]
fn a_session_says_how_far_its_program_is_only_where_it_does() {
    let state = |progress| SessionActivityState {
        id: 4,
        activity: Some(SessionActivity::Busy),
        waiting_for: None,
        message: None,
        progress,
        doing: None,
        conversation_id: None,
        prompt: None,
    };
    let said = serde_json::to_value(state(Some(40))).unwrap();
    assert_eq!(said["progress"], 40);
    let silent = serde_json::to_value(state(None)).unwrap();
    assert_eq!(silent.get("progress"), None);
    // As a host on 4.24 sends it.
    let read: SessionActivityState = serde_json::from_value(silent).unwrap();
    assert_eq!(read, state(None));
}

#[test]
fn a_terminals_report_has_the_shape_clients_build_against() {
    let terminal = |report| PlainTerminal {
        id: 3,
        folder: "a project".into(),
        shell: "a shell".into(),
        title: None,
        running: None,
        started_at_ms: None,
        opened_by: None,
        report,
    };
    let reported = terminal(Some(TerminalReport {
        activity: SessionActivity::Busy,
        progress: Some(40),
        waiting_for: None,
        message: None,
        since_ms: 7,
    }));
    assert_eq!(
        serde_json::to_value(&reported).unwrap()["report"],
        json!({ "activity": "busy", "progress": 40, "waitingFor": null, "message": null, "sinceMs": 7 })
    );
    let silent = serde_json::to_value(terminal(None)).unwrap();
    assert_eq!(silent.get("report"), None);
    let read: PlainTerminal = serde_json::from_value(silent).unwrap();
    assert_eq!(read, terminal(None));
}
