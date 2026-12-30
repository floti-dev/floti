//! Protocol 4.47 has a phone put `hello` and its first asks in its first
//! message, to a host whose welcome said that it takes them there.

use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{Capability, PROTOCOL_VERSION, ProtocolVersion};

const V4_46: ProtocolVersion = ProtocolVersion::new(4, 46);
const V4_47: ProtocolVersion = ProtocolVersion::new(4, 47);

#[test]
fn protocol_4_47_adds_one_capability() {
    assert!(PROTOCOL_VERSION >= V4_47);
    assert_eq!(negotiate(V4_47, V4_46), Ok(V4_46));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_47)
        .expect("4.47 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let [only] = &differences[..] else {
        panic!("one thing differs: {differences:?}");
    };
    assert_eq!(only.name, "Capability");
    assert_ne!(only.change, Change::Added);
    assert_eq!(Capability::parse("early"), Some(Capability::Early));
}
