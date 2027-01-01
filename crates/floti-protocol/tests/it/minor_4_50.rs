//! Protocol 4.50 brings the model servers the user already runs: the setting
//! `localModelServers`, the servers in what is told of the local models, and
//! which of the models one of them runs. It brings their preset file for
//! llama.cpp too: `localModelPreset`, and what it sets of each model.

use floti_protocol::channels::local_models::{
    LocalModel, LocalModelServerStanding, LocalModelsState,
};
use floti_protocol::channels::workspace::HostSettingsPatch;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_49: ProtocolVersion = ProtocolVersion::new(4, 49);
const V4_50: ProtocolVersion = ProtocolVersion::new(4, 50);

#[test]
fn protocol_4_50_only_adds_to_what_4_49_had() {
    assert!(PROTOCOL_VERSION >= V4_50);
    assert_eq!(negotiate(V4_50, V4_49), Ok(V4_49));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_50)
        .expect("4.50 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let mut changed: Vec<_> = differences
        .iter()
        .map(|difference| {
            assert_ne!(difference.change, Change::Removed, "{}", difference.name);
            difference.name.as_str()
        })
        .collect();
    changed.sort_unstable();
    assert_eq!(
        changed,
        [
            "HostSettings",
            "HostSettingsPatch",
            "LocalModel",
            "LocalModelPreset",
            "LocalModelServer",
            "LocalModelServerStanding",
            "LocalModelsState",
        ]
    );
}

#[test]
fn an_older_host_has_no_servers_and_runs_every_model_itself() {
    let model = json!({
        "id": "one", "name": "One", "quantization": null, "bytes": 1, "fit": "card",
        "standing": "unloaded", "contextMax": null, "options": null,
    });
    let state: LocalModelsState = serde_json::from_value(json!({
        "program": {
            "standing": { "kind": "ready" }, "own": false, "bytes": 0, "here": 0,
            "folder": "/llama", "version": null,
        },
        "computer": {
            "cards": [], "cardKnown": true, "card": null, "memory": null, "memoryLimit": null,
        },
        "models": [model],
        "folders": [],
        "partial": false,
        "looking": false,
    }))
    .unwrap();
    assert!(state.servers.is_empty());
    assert_eq!(state.models[0].server, None);
    assert_eq!(state.preset, None);
    assert_eq!(state.models[0].preset, None);

    // One Floti runs is told as it was before.
    let told = serde_json::to_value(&state.models[0]).unwrap();
    assert_eq!(told, model);
    let on_a_server = LocalModel {
        server: Some("Ollama".into()),
        ..state.models[0].clone()
    };
    assert_eq!(
        serde_json::to_value(on_a_server).unwrap()["server"],
        "Ollama"
    );
    assert_eq!(
        serde_json::to_value(LocalModelServerStanding::WantsKey).unwrap(),
        "wantsKey"
    );
}

#[test]
fn the_servers_are_set_as_one_list() {
    let patch: HostSettingsPatch =
        serde_json::from_value(json!({ "localModelServers": [] })).unwrap();
    assert_eq!(patch.local_model_servers, Some(Vec::new()));
    assert_eq!(HostSettingsPatch::default().local_model_servers, None);
}

#[test]
fn the_preset_file_is_set_to_a_path_or_to_none() {
    let patch: HostSettingsPatch =
        serde_json::from_value(json!({ "localModelPreset": null })).unwrap();
    assert_eq!(patch.local_model_preset, Some(None));
    assert_eq!(HostSettingsPatch::default().local_model_preset, None);
}
