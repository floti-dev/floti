//! Protocol 4.39 says who provides each of a backend's models and which of
//! them are the user's favorites.

use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{
    BackendDescriptor, BackendFeature, BackendId, PROTOCOL_VERSION, ProtocolVersion,
};
use serde_json::json;

const V4_39: ProtocolVersion = ProtocolVersion::new(4, 39);

#[test]
fn protocol_4_39_adds_the_providers_and_favorites_of_models_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_39);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_39)
        .expect("4.39 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    assert_eq!(named, [("BackendDescriptor", Change::Changed)]);
}

#[test]
fn a_4_38_hosts_descriptor_names_neither_and_one_with_neither_leaves_them_out() {
    let plain = BackendDescriptor::new(BackendId::new("codex"), "Codex", [BackendFeature::Run]);
    let sent = serde_json::to_value(&plain).unwrap();
    assert_eq!(sent.get("modelProviders"), None);
    assert_eq!(sent.get("favoriteModels"), None);
    let read: BackendDescriptor = serde_json::from_value(sent).unwrap();
    assert_eq!(read, plain);

    let grouped = plain.with_model_groups(
        [("local".to_owned(), "Ollama".to_owned())],
        ["ollama/qwen2.5-coder:7b".to_owned()],
    );
    let sent = serde_json::to_value(&grouped).unwrap();
    assert_eq!(sent["modelProviders"], json!({ "local": "Ollama" }));
    assert_eq!(sent["favoriteModels"], json!(["ollama/qwen2.5-coder:7b"]));
    let read: BackendDescriptor = serde_json::from_value(sent).unwrap();
    assert_eq!(read, grouped);
}
