//! A client on 4.9 still reads what a host on 4.10 sends, and that host still
//! reads what the client sends: protocol 4.10 keys a profile's model and
//! effort by backend (`Profile.models`, `Profile.efforts`, and the same on
//! `ProfileDraft`, where they replace what the profile holds), and changes
//! nothing else. A 4.9 client reads `model` and `effort`, its backend's, and
//! skips the maps; a draft from it sends none, which the host reads as
//! "the other backends' stay as stored".

use std::collections::BTreeMap;

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::{EffortLevel, ProfileDraft};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_9: ProtocolVersion = ProtocolVersion::new(4, 9);
const V4_10: ProtocolVersion = ProtocolVersion::new(4, 10);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_10_adds_a_profiles_choices_by_backend_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_10);
    let (before, after) = (record_text(V4_9), record_text(V4_10));
    let changed = |name: &str| Difference {
        part: Part::Type,
        name: name.to_owned(),
        change: Change::Changed,
    };
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![changed("Profile"), changed("ProfileDraft")]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    for owner in ["Profile", "ProfileDraft"] {
        let schema = &after["types"][owner];
        for field in ["models", "efforts"] {
            assert!(schema["properties"].get(field).is_some(), "{owner}.{field}");
            let required = schema.get("required").and_then(Value::as_array);
            assert!(
                !required.is_some_and(|names| names.iter().any(|name| name == field)),
                "{owner}.{field} is optional"
            );
        }
    }
}

/// A 4.9 client's draft names one model and effort and no maps: it decodes
/// with none, which is how the host tells it from a 4.10 draft that sends the
/// whole set.
#[test]
fn a_4_9_clients_draft_reads_as_sending_no_choices_by_backend() {
    assert_eq!(negotiate(V4_10, V4_9), Ok(V4_9));
    let draft: ProfileDraft = from_payload(
        &to_payload(&json!({
            "name": "Acme",
            "root": "/work/acme",
            "overlays": [],
            "access": [],
            "model": "opus",
            "effort": "high",
            "permissionMode": null,
            "agent": null,
            "mcp": [],
            "openingPrompt": null,
            "pinnedOrder": null,
            "backend": "claude-code",
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(draft.model.as_deref(), Some("opus"));
    assert_eq!(draft.models, None);
    assert_eq!(draft.efforts, None);

    let mut whole = draft;
    whole.models = Some(BTreeMap::from([("codex".to_owned(), "gpt-6.3".to_owned())]));
    whole.efforts = Some(BTreeMap::from([(
        "codex".to_owned(),
        EffortLevel::new("ultra"),
    )]));
    let wire: Value = from_payload(&to_payload(&whole).unwrap()).unwrap();
    assert_eq!(wire["models"], json!({ "codex": "gpt-6.3" }));
    assert_eq!(wire["efforts"], json!({ "codex": "ultra" }));
}
