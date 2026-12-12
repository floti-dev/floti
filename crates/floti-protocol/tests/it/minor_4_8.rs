//! A client on 4.7 still reads what a host on 4.8 sends, and that host still
//! reads what the client sends: protocol 4.8 adds the host's default agent
//! CLI to its settings (`HostSettings.defaultBackend` and its patch field)
//! and the agent CLI a plugin's session runs on to the dialog that asks for
//! it (`PluginUiRequest`'s session: `backend`, `backendName`, `program`),
//! and changes nothing else. A 4.7 client skips them; a 4.8 client reads a
//! 4.7 host's settings as Claude Code the default and its dialog as naming
//! no agent CLI.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::plugins::PluginUiRequest;
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendId, PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_7: ProtocolVersion = ProtocolVersion::new(4, 7);
const V4_8: ProtocolVersion = ProtocolVersion::new(4, 8);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

/// Whether `field` is among `schema`'s properties and not required.
fn optional_in(schema: &Value, field: &str) -> bool {
    schema["properties"].get(field).is_some()
        && !schema
            .get("required")
            .and_then(Value::as_array)
            .is_some_and(|names| names.iter().any(|name| name == field))
}

#[test]
fn protocol_4_8_adds_the_default_agent_cli_and_the_plugin_sessions_agent_cli_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_8);
    let (before, after) = (record_text(V4_7), record_text(V4_8));
    let changed = |name: &str| Difference {
        part: Part::Type,
        name: name.to_owned(),
        change: Change::Changed,
    };
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![
            changed("HostSettings"),
            changed("HostSettingsPatch"),
            changed("PluginUiRequest"),
        ]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    for owner in ["HostSettings", "HostSettingsPatch"] {
        assert!(
            optional_in(&after["types"][owner], "defaultBackend"),
            "{owner}.defaultBackend is optional"
        );
    }
    let session = after["types"]["PluginUiRequest"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|variant| variant["properties"]["kind"]["const"] == "session")
        .expect("the session variant");
    for field in ["backend", "backendName", "program"] {
        assert!(optional_in(session, field), "session.{field} is optional");
    }
}

#[test]
fn a_4_8_client_reads_a_4_7_hosts_settings_as_claude_code_the_default() {
    assert_eq!(negotiate(V4_8, V4_7), Ok(V4_7));
    let older: HostSettings = from_payload(
        &to_payload(&json!({
            "scanRoots": [],
            "pinnedProjects": [],
            "firstRunCompletedAt": null,
            "backendPaths": {},
            "terminalShell": null,
            "transcriptArchiveMaxBytes": 1024,
            "browserMcp": true,
            "browserMcpLocalOnly": false,
            "sessionMcp": true,
            "restoreWithoutAsking": false,
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(older.default_backend, BackendId::claude_code());

    let patch = HostSettingsPatch {
        default_backend: Some(BackendId::new("codex")),
        ..HostSettingsPatch::default()
    };
    let wire: Value = from_payload(&to_payload(&patch).unwrap()).unwrap();
    assert_eq!(wire, json!({ "defaultBackend": "codex" }));
    let unset: Value = from_payload(&to_payload(&HostSettingsPatch::default()).unwrap()).unwrap();
    assert_eq!(
        unset,
        json!({}),
        "a 4.7 host is sent nothing it does not know"
    );
}

#[test]
fn a_4_8_client_reads_a_4_7_hosts_session_dialog_as_naming_no_agent_cli() {
    let older: PluginUiRequest = from_payload(
        &to_payload(&json!({
            "kind": "session",
            "requestId": "r-1",
            "plugin": "board",
            "cwd": "C:\\work",
            "prompt": "Triage.",
            "name": "board",
        }))
        .unwrap(),
    )
    .unwrap();
    let PluginUiRequest::Session {
        backend,
        backend_name,
        program,
        ..
    } = older
    else {
        panic!("a session ask")
    };
    assert_eq!((backend, backend_name, program), (None, None, None));
}
