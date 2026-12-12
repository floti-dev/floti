//! A client on 4.11 still reads what a host on 4.12 sends, and a client on
//! 4.12 reads a 4.11 host: protocol 4.12 names the agent CLI whose config
//! folder a user scope is (`ConfigScope.backend`) and lets an effective view
//! be asked of one agent CLI (`EffectiveViewRequest.backend`), and changes
//! nothing else. A 4.11 client skips the scope's backend, and a 4.11
//! client's request, naming none, reads the first agent CLI with config
//! files, as a 4.11 host did.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::workspace::{ConfigScope, ConfigScopeKind, EffectiveViewRequest};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendId, PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_11: ProtocolVersion = ProtocolVersion::new(4, 11);
const V4_12: ProtocolVersion = ProtocolVersion::new(4, 12);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_12_names_each_scopes_agent_and_the_agent_a_view_is_read_through() {
    assert!(PROTOCOL_VERSION >= V4_12);
    let (before, after) = (record_text(V4_11), record_text(V4_12));
    let difference = |name: &str| Difference {
        part: Part::Type,
        name: name.to_owned(),
        change: Change::Changed,
    };
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![
            difference("ConfigScope"),
            difference("EffectiveViewRequest")
        ]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    for owner in ["ConfigScope", "EffectiveViewRequest"] {
        let schema = &after["types"][owner];
        assert!(schema["properties"].get("backend").is_some(), "{owner}");
        let required = schema.get("required").and_then(Value::as_array);
        assert!(
            !required.is_some_and(|names| names.iter().any(|name| name == "backend")),
            "{owner}.backend is optional"
        );
    }
}

#[test]
fn a_4_11_scope_and_request_read_as_naming_no_agent_and_a_4_12_scope_reads_on_4_11() {
    assert_eq!(negotiate(V4_12, V4_11), Ok(V4_11));
    let old_scope = json!({
        "kind": "user", "path": "/home/someone/.claude",
        "claudeDir": "/home/someone/.claude", "label": "User", "exists": true
    });
    let read: ConfigScope = from_payload(&to_payload(&old_scope).unwrap()).unwrap();
    assert_eq!(read.backend, None);
    assert_eq!(serde_json::to_value(&read).unwrap(), old_scope);

    let codex = ConfigScope {
        kind: ConfigScopeKind::User,
        path: "/home/someone/.codex".into(),
        claude_dir: "/home/someone/.codex".into(),
        label: "User".into(),
        exists: true,
        backend: Some(BackendId::new("codex")),
    };
    let wire: Value = from_payload(&to_payload(&codex).unwrap()).unwrap();
    assert_eq!(wire["backend"], "codex");

    let old_request: EffectiveViewRequest =
        from_payload(&to_payload(&json!({ "cwd": "/work", "overlays": [] })).unwrap()).unwrap();
    assert_eq!(old_request.backend, None);
    let asked: EffectiveViewRequest = from_payload(
        &to_payload(&json!({ "cwd": "/work", "overlays": [], "backend": "codex" })).unwrap(),
    )
    .unwrap();
    assert_eq!(asked.backend, Some(BackendId::new("codex")));
}
