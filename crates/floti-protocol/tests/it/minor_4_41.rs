//! Protocol 4.41 serves Pi's own configuration.

use floti_protocol::channels::pi_setup::{PiKey, PiRun, PiSettingsPatch};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_41: ProtocolVersion = ProtocolVersion::new(4, 41);

#[test]
fn protocol_4_41_only_adds_what_sets_pi_up() {
    assert!(PROTOCOL_VERSION >= V4_41);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_41)
        .expect("4.41 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    assert!(!differences.is_empty());
    for difference in &differences {
        assert_eq!(difference.change, Change::Added, "{}", difference.name);
        let name = difference.name.as_str();
        assert!(
            name.starts_with("Pi") || name.starts_with("piSetup:"),
            "{name}"
        );
    }
}

#[test]
fn a_key_is_told_by_its_kind_and_a_patch_may_give_part_of_the_settings() {
    assert_eq!(
        serde_json::to_value(PiKey::Variable { name: "LAB".into() }).unwrap(),
        json!({ "kind": "variable", "name": "LAB" })
    );
    assert_eq!(
        serde_json::to_value(PiRun::UpdatePackages).unwrap(),
        json!({ "command": "updatePackages" })
    );
    let patch: PiSettingsPatch = serde_json::from_value(json!({ "favorites": ["a/b"] })).unwrap();
    assert_eq!(patch.favorites, Some(vec!["a/b".to_owned()]));
    assert_eq!((patch.tools, patch.extensions), (None, None));
}
