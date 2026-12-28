//! Protocol 4.36 adds compressed frames, which only a side that named them is
//! sent.

use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};

const V4_36: ProtocolVersion = ProtocolVersion::new(4, 36);

#[test]
fn protocol_4_36_adds_a_capability_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_36);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_36)
        .expect("4.36 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    assert_eq!(named, [("Capability", Change::Changed)]);
}
