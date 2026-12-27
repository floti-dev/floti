//! A client on 4.25 and a host on 4.26 talk as before: protocol 4.26 adds the
//! channel of what an agent runs in the background, and changes nothing else.

use floti_protocol::channels::sessions::{
    BackgroundTask, BackgroundTaskKind, BackgroundTasks, SessionTasks,
};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{EventChannel, PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_25: ProtocolVersion = ProtocolVersion::new(4, 25);
const V4_26: ProtocolVersion = ProtocolVersion::new(4, 26);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_26_adds_what_runs_in_the_background_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_26);
    assert_eq!(negotiate(V4_26, V4_25), Ok(V4_25));
    let found = differences(&record_text(V4_25), &record_text(V4_26)).unwrap();
    let added = |part, name: &str| Difference {
        part,
        name: name.to_owned(),
        change: Change::Added,
    };
    assert_eq!(
        found,
        [
            added(Part::Channel, SessionTasks::NAME),
            added(Part::Type, "BackgroundTask"),
            added(Part::Type, "BackgroundTaskKind"),
            added(Part::Type, "BackgroundTasks"),
        ]
    );
}

#[test]
fn what_runs_has_the_shape_clients_build_against_and_none_is_not_unknown() {
    let sent = |tasks| serde_json::to_value(BackgroundTasks { tasks }).unwrap();
    let task = BackgroundTask {
        id: "b1".into(),
        kind: BackgroundTaskKind::Command,
        name: "Build the app".into(),
        name_is_command_line: false,
        started_at_ms: 7,
        output: None,
    };
    assert_eq!(
        sent(Some(vec![task])),
        json!({ "tasks": [
            {
                "id": "b1",
                "kind": "command",
                "name": "Build the app",
                "nameIsCommandLine": false,
                "startedAtMs": 7,
            },
        ] })
    );
    assert_eq!(sent(Some(Vec::new())), json!({ "tasks": [] }));
    assert_eq!(sent(None), json!({ "tasks": null }));
}
