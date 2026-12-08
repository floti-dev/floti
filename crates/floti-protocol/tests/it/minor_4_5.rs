//! A client on 4.4 still reads what a host on 4.5 sends, and that host still
//! reads what the client sends: protocol 4.5 adds one optional field to
//! `BackendDescriptor`, whether the backend's sandbox runs actions inside the
//! workspace without asking in Ask and Accept edits, and changes nothing
//! else. A 4.4 client skips it, and a 4.5 client reads a 4.4 host's
//! descriptor as saying no.

use floti_protocol::backend::BackendFeature;
use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendDescriptor, BackendId};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_4: ProtocolVersion = ProtocolVersion::new(4, 4);
const V4_5: ProtocolVersion = ProtocolVersion::new(4, 5);
const FIELD: &str = "sandboxRunsWorkspaceActions";

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_5_adds_one_optional_descriptor_field_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_5);
    let (before, after) = (record_text(V4_4), record_text(V4_5));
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
        .unwrap_or_else(|| panic!("4.5 adds BackendDescriptor.{FIELD}"));
    if let Some(required) = changed.get("required").and_then(Value::as_array) {
        assert!(
            !required.iter().any(|each| each == FIELD),
            "{FIELD} is optional"
        );
    }
    assert_eq!(before["types"]["BackendDescriptor"], changed);
}

#[test]
fn a_4_5_client_reads_a_4_4_hosts_descriptor_as_saying_no_and_a_4_5_host_says_it() {
    assert_eq!(negotiate(V4_5, V4_4), Ok(V4_4));
    let older: BackendDescriptor = from_payload(
        &to_payload(&json!({ "id": "codex", "name": "Codex", "features": ["run"] })).unwrap(),
    )
    .unwrap();
    assert!(!older.sandbox_runs_workspace_actions);

    let newer = BackendDescriptor::new(BackendId::new("codex"), "Codex", [BackendFeature::Run])
        .with_sandbox_runs_workspace_actions(true);
    let wire: Value = from_payload(&to_payload(&newer).unwrap()).unwrap();
    assert_eq!(wire[FIELD], json!(true));
    let read: BackendDescriptor = from_payload(&to_payload(&newer).unwrap()).unwrap();
    assert_eq!(read, newer);
}
