//! Protocol 4.49 brings `agents:connectProvider`, the sign-in of an agent's
//! own program opened in a plain terminal, and which backends have one.

use floti_protocol::backend::{BackendDescriptor, BackendId};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};

const V4_48: ProtocolVersion = ProtocolVersion::new(4, 48);
const V4_49: ProtocolVersion = ProtocolVersion::new(4, 49);

#[test]
fn protocol_4_49_adds_connecting_a_provider() {
    assert!(PROTOCOL_VERSION >= V4_49);
    assert_eq!(negotiate(V4_49, V4_48), Ok(V4_48));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_49)
        .expect("4.49 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let added: Vec<_> = differences
        .iter()
        .filter(|difference| difference.change == Change::Added)
        .map(|difference| difference.name.as_str())
        .collect();
    for name in [
        "ConnectProviderRequest",
        "ProviderConnect",
        "agents:connectProvider",
    ] {
        assert!(added.contains(&name), "4.49 lacks {name}");
    }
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
