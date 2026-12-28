//! Protocol 4.37 lets a plugin be added switched off, as it stood before it was
//! removed.

use floti_protocol::channels::plugins::PluginAddRequest;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_37: ProtocolVersion = ProtocolVersion::new(4, 37);

#[test]
fn protocol_4_37_adds_how_a_plugin_starts_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_37);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_37)
        .expect("4.37 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    assert_eq!(named, [("PluginAddRequest", Change::Changed)]);
}

#[test]
fn a_client_on_4_36_adds_a_plugin_as_it_did() {
    let earlier = json!({ "path": "/plugins/factory" });
    let read: PluginAddRequest = serde_json::from_value(earlier.clone()).unwrap();
    assert_eq!(read, PluginAddRequest::on("/plugins/factory"));
    assert_eq!(serde_json::to_value(&read).unwrap(), earlier);
}
