//! A client on 4.16 and a host on 4.17 talk as before: protocol 4.17 adds
//! what a client asks of a session it only watches, its terminal's size and a
//! stop of its agent's turn, and changes nothing else.

use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};

const V4_16: ProtocolVersion = ProtocolVersion::new(4, 16);
const V4_17: ProtocolVersion = ProtocolVersion::new(4, 17);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_17_adds_taking_a_size_giving_it_back_and_an_interrupt_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_17);
    let differences = differences(&record_text(V4_16), &record_text(V4_17)).unwrap();
    assert!(
        differences
            .iter()
            .all(|difference| difference.change == Change::Added),
        "{differences:?}"
    );
    let channels: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.part == Part::Channel)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(
        channels,
        ["session:giveSize", "session:interrupt", "session:takeSize"]
    );
}

#[test]
fn a_4_16_client_is_welcomed() {
    assert_eq!(negotiate(V4_17, V4_16), Ok(V4_16));
}
