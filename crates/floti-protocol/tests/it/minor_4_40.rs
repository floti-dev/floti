//! Protocol 4.40 keeps Pi's options for one launch in a profile and a role.

use floti_protocol::channels::sessions::{PiOptions, ProfileDraft};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_40: ProtocolVersion = ProtocolVersion::new(4, 40);

#[test]
fn protocol_4_40_adds_pis_options_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_40);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_40)
        .expect("4.40 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let mut named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    named.sort_by_key(|(name, _)| *name);
    assert_eq!(
        named,
        [
            ("AgentFields", Change::Changed),
            ("PiOptions", Change::Added),
            ("Profile", Change::Changed),
            ("ProfileDraft", Change::Changed),
        ]
    );
}

#[test]
fn a_draft_from_a_4_39_client_says_nothing_of_pi_and_one_from_4_40_may_give_part_of_it() {
    let older = json!({
        "name": "API work", "root": "/work", "overlays": [], "access": [], "model": null,
        "effort": null, "permissionMode": null, "agent": null, "mcp": [],
        "openingPrompt": null, "pinnedOrder": null
    });
    let read: ProfileDraft = serde_json::from_value(older.clone()).unwrap();
    assert_eq!(read.pi, None);

    let mut newer = older;
    newer["pi"] = json!({ "tools": ["-bash"] });
    let read: ProfileDraft = serde_json::from_value(newer).unwrap();
    assert_eq!(
        read.pi,
        Some(PiOptions {
            tools: vec!["-bash".to_owned()],
            ..PiOptions::default()
        })
    );
}
