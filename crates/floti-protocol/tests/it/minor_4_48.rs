//! Protocol 4.48 brings local models: `localModels:*`, their settings, which
//! backends run on them, and what a session on one waits for.

use floti_protocol::backend::{BackendDescriptor, BackendId};
use floti_protocol::channels::local_models::{
    LOCAL_MODEL_PREFIX, LocalModel, LocalModelFit, LocalModelOptions, LocalModelProgramStanding,
    LocalModelSetOptionsRequest, LocalModelStanding, local_model_id,
};
use floti_protocol::channels::sessions::SessionDoing;
use floti_protocol::channels::workspace::HostSettingsPatch;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_47: ProtocolVersion = ProtocolVersion::new(4, 47);
const V4_48: ProtocolVersion = ProtocolVersion::new(4, 48);

#[test]
fn protocol_4_48_adds_local_models() {
    assert!(PROTOCOL_VERSION >= V4_48);
    assert_eq!(negotiate(V4_48, V4_47), Ok(V4_47));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_48)
        .expect("4.48 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named = |added| {
        let mut names: Vec<_> = differences
            .iter()
            .filter(|difference| (difference.change == Change::Added) == added)
            .map(|difference| difference.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        named(true),
        [
            "LocalModel",
            "LocalModelCard",
            "LocalModelComputer",
            "LocalModelFit",
            "LocalModelFolder",
            "LocalModelOptions",
            "LocalModelProgram",
            "LocalModelProgramStanding",
            "LocalModelRequest",
            "LocalModelSetOptionsRequest",
            "LocalModelStanding",
            "LocalModelsState",
            "SessionDoing",
            "localModels:download",
            "localModels:look",
            "localModels:removeProgram",
            "localModels:setOptions",
            "localModels:status",
            "localModels:stopDownload",
            "localModels:unload",
        ]
    );
    assert_eq!(
        named(false),
        [
            "BackendDescriptor",
            "HostSettings",
            "HostSettingsPatch",
            "SessionActivityState",
        ]
    );
}

#[test]
fn a_model_has_the_shape_clients_build_against() {
    let model = LocalModel {
        id: "dir-one-1".into(),
        name: "One".into(),
        quantization: Some("Q4_K_M".into()),
        bytes: 9,
        fit: LocalModelFit::TooBig,
        standing: LocalModelStanding::Loading,
        progress: None,
        problem: None,
        context_max: None,
        options: Some(LocalModelOptions {
            keep_loaded_minutes: Some(0),
            ..LocalModelOptions::default()
        }),
        preset: None,
        server: None,
    };
    assert_eq!(
        serde_json::to_value(&model).unwrap(),
        json!({
            "id": "dir-one-1",
            "name": "One",
            "quantization": "Q4_K_M",
            "bytes": 9,
            "fit": "tooBig",
            "standing": "loading",
            "contextMax": null,
            "options": {
                "contextSize": null,
                "cardLimit": null,
                "memoryLimit": null,
                "keepLoadedMinutes": 0,
                "extra": null,
            },
        })
    );
    let failed = LocalModelProgramStanding::Failed {
        why: "The disk is full.".into(),
    };
    assert_eq!(
        serde_json::to_value(failed).unwrap(),
        json!({ "kind": "failed", "why": "The disk is full." })
    );
    assert_eq!(
        serde_json::to_value(SessionDoing::LoadingModel {
            model: "One".into()
        })
        .unwrap(),
        json!({ "kind": "loadingModel", "model": "One" })
    );
    // What is left out is automatic.
    let request: LocalModelSetOptionsRequest =
        serde_json::from_value(json!({ "id": "a", "options": { "contextSize": 4096 } })).unwrap();
    let options = request.options.unwrap();
    assert_eq!(options.context_size, Some(4096));
    assert_eq!(options.extra, None);
}

#[test]
fn a_launch_names_a_local_model_with_what_stands_before_its_id() {
    assert_eq!(LOCAL_MODEL_PREFIX, "local/");
    assert_eq!(local_model_id("local/dir-one-1"), Some("dir-one-1"));
    for other in ["opus", "local/", "locals/one", "ollama/local/one"] {
        assert_eq!(local_model_id(other), None, "{other}");
    }
}

#[test]
fn an_older_host_runs_no_local_models_and_a_limit_can_be_cleared() {
    let descriptor = BackendDescriptor::new(BackendId::new("codex"), "Codex", []);
    let mut older = serde_json::to_value(&descriptor).unwrap();
    assert_eq!(older["localModels"], false);
    older.as_object_mut().unwrap().remove("localModels");
    let read: BackendDescriptor = serde_json::from_value(older).unwrap();
    assert!(!read.local_models);

    let patch: HostSettingsPatch =
        serde_json::from_value(json!({ "localModelMemoryLimit": null })).unwrap();
    assert_eq!(patch.local_model_memory_limit, Some(None));
    assert_eq!(patch.local_model_program_folder, None);
}
