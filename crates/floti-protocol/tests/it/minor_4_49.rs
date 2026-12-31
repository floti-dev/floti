//! Protocol 4.49 lets a user locate a llama.cpp of their own (the setting
//! `localModelProgram`, and what the program's state says of it), and brings
//! `agents:connectProvider`, the sign-in of an agent's own program opened in a
//! plain terminal, with which backends have one.

use floti_protocol::backend::{BackendDescriptor, BackendId};
use floti_protocol::channels::local_models::LocalModelProgram;
use floti_protocol::channels::workspace::HostSettingsPatch;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_48: ProtocolVersion = ProtocolVersion::new(4, 48);
const V4_49: ProtocolVersion = ProtocolVersion::new(4, 49);

#[test]
fn protocol_4_49_only_adds_to_what_4_48_had() {
    assert!(PROTOCOL_VERSION >= V4_49);
    assert_eq!(negotiate(V4_49, V4_48), Ok(V4_48));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_49)
        .expect("4.49 has a record");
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
            "BackendDescriptor",
            "ConnectProviderRequest",
            "HostSettings",
            "HostSettingsPatch",
            "LocalModelProgram",
            "ProviderConnect",
            "agents:connectProvider",
        ]
    );
}

#[test]
fn an_older_host_has_located_nothing_and_a_located_program_can_be_cleared() {
    let program: LocalModelProgram = serde_json::from_value(json!({
        "standing": { "kind": "ready" },
        "own": true,
        "bytes": 0,
        "here": 0,
        "folder": "/usr/bin",
        "version": "1.2.0",
    }))
    .unwrap();
    assert!(!program.located && !program.lost);

    let patch: HostSettingsPatch =
        serde_json::from_value(json!({ "localModelProgram": null })).unwrap();
    assert_eq!(patch.local_model_program, Some(None));
}

#[test]
fn a_backend_says_it_connects_providers_only_where_it_does() {
    let descriptor = BackendDescriptor::new(BackendId::new("opencode"), "OpenCode", []);
    let without = serde_json::to_value(&descriptor).unwrap();
    assert_eq!(without.get("connectsProviders"), None);
    let older: BackendDescriptor = serde_json::from_value(without).unwrap();
    assert!(!older.connects_providers);
    let with = serde_json::to_value(descriptor.with_connects_providers(true)).unwrap();
    assert_eq!(with["connectsProviders"], true);
}
