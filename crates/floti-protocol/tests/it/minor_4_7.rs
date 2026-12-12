//! Protocol 4.7 opens `EffortLevel` from five words to any word a backend
//! defines, adds `BackendDescriptor.modelEfforts` (each model's own levels)
//! and `AgentsListing.installed` (the host's backends as they are now), and
//! changes nothing else.

use floti_protocol::backend::BackendFeature;
use floti_protocol::channels::sessions::EffortLevel;
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::{BackendDescriptor, BackendId, PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_6: ProtocolVersion = ProtocolVersion::new(4, 6);
const V4_7: ProtocolVersion = ProtocolVersion::new(4, 7);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

fn levels(words: &[&str]) -> Vec<EffortLevel> {
    words.iter().copied().map(EffortLevel::new).collect()
}

#[test]
fn protocol_4_7_opens_the_effort_and_adds_two_optional_fields_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_7);
    let (before, after) = (record_text(V4_6), record_text(V4_7));
    let changed = |name: &str| Difference {
        part: Part::Type,
        name: name.to_owned(),
        change: Change::Changed,
    };
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![
            changed("AgentsListing"),
            changed("BackendDescriptor"),
            changed("EffortLevel"),
        ]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    assert_eq!(after["types"]["EffortLevel"], json!({ "type": "string" }));
    for (owner, field) in [
        ("BackendDescriptor", "modelEfforts"),
        ("AgentsListing", "installed"),
    ] {
        let schema = &after["types"][owner];
        assert!(schema["properties"].get(field).is_some(), "{owner}.{field}");
        let required = schema.get("required").and_then(Value::as_array);
        assert!(
            !required.is_some_and(|names| names.iter().any(|name| name == field)),
            "{owner}.{field} is optional"
        );
    }
}

#[test]
fn a_model_takes_its_own_levels_or_else_the_backends() {
    let codex = BackendDescriptor::new(BackendId::new("codex"), "Codex", [BackendFeature::Run])
        .with_choices(
            ["gpt-6.3", "gpt-6.3-astra"],
            levels(&[
                "low",
                "medium",
                "high",
                "xhigh",
                "max",
                "ultra",
                "persistent",
            ]),
            true,
        )
        .with_model_efforts([
            ("gpt-6.3".to_owned(), levels(&["low", "high"])),
            (
                "gpt-6.3-astra".to_owned(),
                levels(&[
                    "low",
                    "medium",
                    "high",
                    "xhigh",
                    "max",
                    "ultra",
                    "persistent",
                ]),
            ),
        ]);
    // A model whose levels are all of the backend's is not named apart.
    assert_eq!(codex.model_efforts.len(), 1);
    assert_eq!(codex.efforts_of(Some("gpt-6.3")), levels(&["low", "high"]));
    assert_eq!(codex.efforts_of(Some("gpt-6.3-astra")), codex.efforts);
    assert_eq!(codex.efforts_of(None), codex.efforts);

}

#[test]
fn an_effort_is_one_word_as_written() {
    assert_eq!(
        EffortLevel::parse(" Ultra "),
        Some(EffortLevel::new("ultra"))
    );
    assert_eq!(EffortLevel::parse("very high"), None);
    assert_eq!(EffortLevel::parse("  "), None);
}
