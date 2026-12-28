//! A client on 4.34 and a host on 4.35 talk as before: protocol 4.35 brings
//! back an artifact or a profile an agent deleted, and names a past session to
//! open.

use floti_protocol::channels::agent_desktop::DesktopOpen;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_34: ProtocolVersion = ProtocolVersion::new(4, 34);
const V4_35: ProtocolVersion = ProtocolVersion::new(4, 35);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_35_brings_back_what_was_deleted_and_opens_a_past_session_and_adds_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_35);
    assert_eq!(negotiate(V4_35, V4_34), Ok(V4_34));
    let differences = differences(&record_text(V4_34), &record_text(V4_35)).unwrap();
    let named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    assert_eq!(
        named,
        [
            ("artifacts:restore", Change::Added),
            ("profile:restore", Change::Added),
            ("ArtifactRestoreRequest", Change::Added),
            ("DesktopOpen", Change::Changed)
        ]
    );
}

#[test]
fn history_with_no_past_session_reads_as_a_4_34_hosts() {
    let plain = json!({ "view": "history", "search": "login" });
    let open: DesktopOpen = serde_json::from_value(plain.clone()).unwrap();
    assert_eq!(
        open,
        DesktopOpen::History {
            search: "login".into(),
            conversation: None
        }
    );
    assert_eq!(serde_json::to_value(&open).unwrap(), plain);
}
