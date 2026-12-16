//! A client on 4.13 still reads what a host on 4.14 sends, and a client on
//! 4.14 reads a 4.13 host: protocol 4.14 gives the plugin secrets list a
//! sentence saying what the host's secret store is waiting on or was refused
//! by (`SecretsState.notice`), optional, and changes nothing else. A 4.13
//! client, such as a 3.3.0 desktop, is welcomed and skips it; a 4.14 client
//! reads a 4.13 host's list as having nothing to say.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::plugins::SecretsState;
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_13: ProtocolVersion = ProtocolVersion::new(4, 13);
const V4_14: ProtocolVersion = ProtocolVersion::new(4, 14);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_14_adds_an_optional_notice_to_the_secrets_list_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_14);
    let (before, after) = (record_text(V4_13), record_text(V4_14));
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![Difference {
            part: Part::Type,
            name: "SecretsState".to_owned(),
            change: Change::Changed,
        }]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    let state = &after["types"]["SecretsState"];
    assert!(state["properties"].get("notice").is_some());
    assert!(
        !state["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "notice"),
        "SecretsState.notice is optional"
    );
}

#[test]
fn a_4_13_client_is_welcomed_and_reads_a_4_14_hosts_list_with_a_notice_as_it_always_did() {
    assert_eq!(negotiate(V4_14, V4_13), Ok(V4_13));
    let sent: Value = from_payload(
        &to_payload(&SecretsState {
            available: true,
            secrets: Vec::new(),
            notice: Some("Floti is waiting for keychain permission.".into()),
        })
        .unwrap(),
    )
    .unwrap();
    // What 4.13 says the list is: its required fields are all there, with
    // their types, and it allows a field it does not name.
    let before: Value = serde_json::from_str(&record_text(V4_13)).unwrap();
    let state = &before["types"]["SecretsState"];
    assert_ne!(state.get("additionalProperties"), Some(&json!(false)));
    for field in state["required"].as_array().unwrap() {
        let field = field.as_str().unwrap();
        assert!(sent.get(field).is_some(), "{field} is sent: {sent}");
    }
    assert_eq!(sent["available"], json!(true));
    assert_eq!(sent["secrets"], json!([]));
}

#[test]
fn a_4_14_client_reads_a_4_13_hosts_list_as_having_nothing_to_say() {
    let older: SecretsState =
        from_payload(&to_payload(&json!({ "available": true, "secrets": [] })).unwrap()).unwrap();
    assert_eq!(older.notice, None);
    let wire: Value = from_payload(&to_payload(&older).unwrap()).unwrap();
    assert!(wire.get("notice").is_none(), "notice is left out: {wire}");
}
