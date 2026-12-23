//! A client on 4.19 and a host on 4.20 talk as before: protocol 4.20 adds the
//! address a phone reaches a host by from anywhere, and the settings for it,
//! and changes nothing else.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::route::{RouteAddress, RouteState};
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_19: ProtocolVersion = ProtocolVersion::new(4, 19);
const V4_20: ProtocolVersion = ProtocolVersion::new(4, 20);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_20_adds_the_route_and_its_settings_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_20);
    let differences = differences(&record_text(V4_19), &record_text(V4_20)).unwrap();
    let named = |part: Part, change: Change| {
        let mut names: Vec<&str> = differences
            .iter()
            .filter(|difference| difference.part == part && difference.change == change)
            .map(|difference| difference.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        named(Part::Channel, Change::Added),
        ["route:newAddress", "route:state"]
    );
    assert_eq!(
        named(Part::Type, Change::Added),
        ["RouteAddress", "RouteState"]
    );
    // The ones that gained an optional field.
    assert_eq!(
        named(Part::Type, Change::Changed),
        ["HostSettings", "HostSettingsPatch"]
    );
    assert_eq!(differences.len(), 6);
}

#[test]
fn a_4_19_hosts_settings_read_as_not_reached_from_anywhere() {
    assert_eq!(negotiate(V4_20, V4_19), Ok(V4_19));
    let older: HostSettings = from_payload(
        &to_payload(&json!({
            "scanRoots": [],
            "pinnedProjects": [],
            "firstRunCompletedAt": null,
            "backendPaths": {},
            "terminalShell": null,
            "transcriptArchiveMaxBytes": 1024,
            "browserMcp": true,
            "browserMcpLocalOnly": false,
            "sessionMcp": true,
            "restoreWithoutAsking": false,
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(!older.reach_anywhere);
    assert_eq!((older.reach_ssh_port, older.reach_relay.as_str()), (22, ""));

    let patch = HostSettingsPatch {
        reach_anywhere: Some(true),
        ..HostSettingsPatch::default()
    };
    let wire: Value = from_payload(&to_payload(&patch).unwrap()).unwrap();
    assert_eq!(wire, json!({ "reachAnywhere": true }));
}

#[test]
fn an_address_travels_whole() {
    let state = RouteState {
        address: Some(RouteAddress {
            key: "ab".repeat(32),
            secret: "cd".repeat(32),
            relays: vec!["https://relay.example/".into()],
        }),
        joined: true,
        problem: None,
    };
    let payload = to_payload(&state).unwrap();
    assert_eq!(from_payload::<RouteState>(&payload).unwrap(), state);
    assert_eq!(
        from_payload::<Value>(&payload).unwrap(),
        json!({
            "address": {
                "key": "ab".repeat(32),
                "secret": "cd".repeat(32),
                "relays": ["https://relay.example/"],
            },
            "joined": true,
            "problem": null,
        })
    );
}
