//! A client on 4.21 and a host on 4.22 talk as before: protocol 4.22 adds the
//! phones added by a code and the computer's name in `welcome`, and changes
//! nothing else.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::phones::{AddedPhone, RemovePhone, ShownCode};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_21: ProtocolVersion = ProtocolVersion::new(4, 21);
const V4_22: ProtocolVersion = ProtocolVersion::new(4, 22);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_22_adds_the_phones_added_by_a_code_and_the_computers_name() {
    assert!(PROTOCOL_VERSION >= V4_22);
    assert_eq!(negotiate(V4_22, V4_21), Ok(V4_21));
    let differences = differences(&record_text(V4_21), &record_text(V4_22)).unwrap();
    let added = |part: Part| {
        let mut names: Vec<&str> = differences
            .iter()
            .filter(|difference| difference.part == part && difference.change == Change::Added)
            .map(|difference| difference.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        added(Part::Channel),
        [
            "phones:code",
            "phones:codeEnd",
            "phones:remove",
            "phones:state"
        ]
    );
    assert_eq!(
        added(Part::Type),
        ["AddedPhone", "RemovePhone", "ShownCode"]
    );
    let changed: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.change == Change::Changed)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(changed, ["Welcome"]);
    assert_eq!(differences.len(), 8);
}

#[test]
fn a_code_a_phone_and_its_removal_have_the_shape_clients_build_against() {
    let wire = |payload| from_payload::<Value>(&payload).unwrap();
    let shown = ShownCode {
        text: "floti:1:AAAA".into(),
        rows: vec!["10".into(), "01".into()],
        expires_at: "2027-01-01T00:10:00Z".into(),
    };
    assert_eq!(
        wire(to_payload(&shown).unwrap()),
        json!({
            "text": "floti:1:AAAA",
            "rows": ["10", "01"],
            "expiresAt": "2027-01-01T00:10:00Z",
        })
    );
    let phone = AddedPhone {
        id: "0011223344556677".into(),
        name: "Pixel".into(),
        added_at: "2027-01-01T00:00:00Z".into(),
        last_seen_at: "2027-01-02T00:00:00Z".into(),
        connected: true,
    };
    assert_eq!(
        wire(to_payload(&phone).unwrap()),
        json!({
            "id": "0011223344556677",
            "name": "Pixel",
            "addedAt": "2027-01-01T00:00:00Z",
            "lastSeenAt": "2027-01-02T00:00:00Z",
            "connected": true,
        })
    );
    let remove = RemovePhone { id: phone.id };
    assert_eq!(
        wire(to_payload(&remove).unwrap()),
        json!({ "id": "0011223344556677" })
    );
}
