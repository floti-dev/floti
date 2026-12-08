//! A client on 4.5 still reads what a host on 4.6 sends, and that host still
//! reads what the client sends: protocol 4.6 adds one optional field to
//! `BackendDescriptor`, the command that reopens a conversation in the
//! agent's own CLI, and changes nothing else. A 4.5 client skips it, and a
//! 4.6 client reads a 4.5 host's descriptor as naming none.

use floti_protocol::backend::BackendFeature;
use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendDescriptor, BackendId};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_5: ProtocolVersion = ProtocolVersion::new(4, 5);
const V4_6: ProtocolVersion = ProtocolVersion::new(4, 6);
const FIELD: &str = "resumeCommand";

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_6_adds_one_optional_descriptor_field_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_6);
    let (before, after) = (record_text(V4_5), record_text(V4_6));
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![Difference {
            part: Part::Type,
            name: "BackendDescriptor".to_owned(),
            change: Change::Changed,
        }]
    );
    let before: Value = serde_json::from_str(&before).unwrap();
    let after: Value = serde_json::from_str(&after).unwrap();
    let mut changed = after["types"]["BackendDescriptor"].clone();
    changed["properties"]
        .as_object_mut()
        .unwrap()
        .remove(FIELD)
        .unwrap_or_else(|| panic!("4.6 adds BackendDescriptor.{FIELD}"));
    if let Some(required) = changed.get("required").and_then(Value::as_array) {
        assert!(
            !required.iter().any(|each| each == FIELD),
            "{FIELD} is optional"
        );
    }
    assert_eq!(before["types"]["BackendDescriptor"], changed);
}

#[test]
fn a_4_6_client_reads_a_4_5_hosts_descriptor_as_naming_no_command_and_a_4_6_host_names_it() {
    assert_eq!(negotiate(V4_6, V4_5), Ok(V4_5));
    let older: BackendDescriptor = from_payload(
        &to_payload(&json!({ "id": "codex", "name": "Codex", "features": ["run", "resume"] }))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(older.resume_command, None);

    let newer = BackendDescriptor::new(
        BackendId::new("codex"),
        "Codex",
        [BackendFeature::Run, BackendFeature::Resume],
    )
    .with_resume_command(Some("codex resume"));
    let wire: Value = from_payload(&to_payload(&newer).unwrap()).unwrap();
    assert_eq!(wire[FIELD], json!("codex resume"));
    let read: BackendDescriptor = from_payload(&to_payload(&newer).unwrap()).unwrap();
    assert_eq!(read, newer);
}
