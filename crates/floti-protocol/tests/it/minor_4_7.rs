//! A client on 4.6 still reads what a host on 4.7 sends, and that host still
//! reads what the client sends: protocol 4.7 opens `EffortLevel` from five
//! words to any word a backend defines, adds `BackendDescriptor.modelEfforts`
//! (each model's own levels) and `AgentsListing.installed` (the host's
//! backends as they are now), and changes nothing else. A 4.6 client is sent
//! only the five words it reads (`known_at`, `efforts_known_at`), and skips
//! the two new fields.

use std::collections::{BTreeMap, BTreeSet};

use floti_protocol::backend::BackendFeature;
use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::{
    EFFORT_CHANNELS, EFFORT_PROPERTIES, EffortLevel, efforts_known_at,
};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendDescriptor, BackendId, PROTOCOL_VERSION, ProtocolVersion};
use serde::Deserialize;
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

/// The effort as a 4.6 client declares it: five words and no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum EffortLevelV46 {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileV46 {
    name: String,
    effort: Option<EffortLevelV46>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DescriptorV46 {
    id: String,
    efforts: Vec<EffortLevelV46>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentFieldsV46 {
    efforts: BTreeMap<String, EffortLevelV46>,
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

/// Whether `schema` names `EffortLevel` anywhere in it.
fn mentions_effort(schema: &Value) -> bool {
    schema.to_string().contains("#/$defs/EffortLevel\"")
}

/// The types that hold an effort somewhere inside them.
fn holding_effort(types: &serde_json::Map<String, Value>) -> BTreeSet<String> {
    let mut holding: BTreeSet<String> = BTreeSet::from(["EffortLevel".to_owned()]);
    loop {
        let before = holding.len();
        for (name, schema) in types {
            let text = schema.to_string();
            if holding
                .iter()
                .any(|held| text.contains(&format!("#/$defs/{held}\"")))
            {
                holding.insert(name.clone());
            }
        }
        if holding.len() == before {
            return holding;
        }
    }
}

/// Every effort a host sends sits under one of the property names the
/// downgrade for a 4.6 client looks for, nothing else does under those
/// names, and every channel whose answers or events hold one is listed for
/// it. A field or channel added later without either fails here, naming it.
#[test]
fn every_effort_is_under_an_effort_property_on_a_listed_channel() {
    let record: Value = serde_json::from_str(&record_text(PROTOCOL_VERSION)).unwrap();
    let types = record["types"].as_object().unwrap();
    for (name, schema) in types {
        let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
            continue;
        };
        for (property, field) in properties {
            let named = EFFORT_PROPERTIES.contains(&property.as_str());
            if named {
                assert!(mentions_effort(field), "{name}.{property} holds no effort");
            } else {
                // Its own effort fields sit inside a named property, not here.
                let direct = field.get("$ref") == Some(&json!("#/$defs/EffortLevel"))
                    || field["items"].get("$ref") == Some(&json!("#/$defs/EffortLevel"))
                    || field["additionalProperties"].get("$ref")
                        == Some(&json!("#/$defs/EffortLevel"))
                    || field["anyOf"].as_array().is_some_and(|any| {
                        any.iter()
                            .any(|each| each.get("$ref") == Some(&json!("#/$defs/EffortLevel")))
                    });
                assert!(
                    !direct,
                    "{name}.{property} holds an effort under another name"
                );
            }
        }
    }
    let holding = holding_effort(types);
    let reaches = |schema: &Value| {
        let text = schema.to_string();
        holding
            .iter()
            .any(|held| text.contains(&format!("#/$defs/{held}\"")))
    };
    let sent: BTreeSet<&str> = record["channels"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, channel)| {
            ["response", "event", "snapshot"]
                .iter()
                .any(|part| channel.get(*part).is_some_and(reaches))
        })
        .map(|(name, _)| name.as_str())
        .collect();
    let listed: BTreeSet<&str> = EFFORT_CHANNELS.iter().copied().collect();
    assert_eq!(sent, listed, "the channels whose answers carry an effort");
}

#[test]
fn a_4_6_client_is_sent_only_the_five_levels_and_reads_a_level_past_them_as_none() {
    assert_eq!(negotiate(V4_7, V4_6), Ok(V4_6));
    let profiles = json!([
        { "name": "codex ultra", "effort": "ultra" },
        { "name": "claude max", "effort": "max" },
    ]);
    let mut payload = to_payload(&profiles).unwrap();
    // Unchanged, one word it does not know fails the whole frame for it.
    assert!(from_payload::<Vec<ProfileV46>>(&payload).is_err());
    efforts_known_at(&mut payload, V4_6);
    let read: Vec<ProfileV46> = from_payload(&payload).unwrap();
    assert_eq!(read[0].name, "codex ultra");
    assert_eq!(read[0].effort, None);
    assert_eq!(read[1].effort, Some(EffortLevelV46::Max));

    let fields = json!({ "efforts": { "codex": "persistent", "claude-code": "high" } });
    let mut payload = to_payload(&fields).unwrap();
    efforts_known_at(&mut payload, V4_6);
    let read: AgentFieldsV46 = from_payload(&payload).unwrap();
    assert_eq!(
        read.efforts,
        BTreeMap::from([("claude-code".to_owned(), EffortLevelV46::High)])
    );

    // A 4.7 client is sent every word as it is.
    let mut payload = to_payload(&profiles).unwrap();
    efforts_known_at(&mut payload, V4_7);
    let read: Value = from_payload(&payload).unwrap();
    assert_eq!(read, profiles);
}

#[test]
fn a_4_6_client_is_told_a_descriptor_with_the_five_levels_and_none_per_model() {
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

    let told = codex.known_at(V4_6);
    assert!(told.model_efforts.is_empty());
    let read: DescriptorV46 = from_payload(&to_payload(&told).unwrap()).unwrap();
    assert_eq!(read.id, "codex");
    assert_eq!(
        read.efforts,
        [
            EffortLevelV46::Low,
            EffortLevelV46::Medium,
            EffortLevelV46::High,
            EffortLevelV46::Xhigh,
            EffortLevelV46::Max,
        ]
    );
    // The descriptor inside an agents listing goes through the payload
    // downgrade the same way.
    let mut payload = to_payload(&json!({ "installed": [codex] })).unwrap();
    efforts_known_at(&mut payload, V4_6);
    let read: Value = from_payload(&payload).unwrap();
    assert!(read["installed"][0].get("modelEfforts").is_none());
    assert_eq!(read["installed"][0]["efforts"].as_array().unwrap().len(), 5);

    assert_eq!(codex.known_at(V4_7), codex);
}

#[test]
fn an_effort_is_one_word_as_written() {
    assert_eq!(
        EffortLevel::parse(" Ultra "),
        Some(EffortLevel::new("ultra"))
    );
    assert_eq!(EffortLevel::parse("very high"), None);
    assert_eq!(EffortLevel::parse("  "), None);
    assert!(EffortLevel::new("persistent").known_at(V4_7));
    assert!(!EffortLevel::new("persistent").known_at(V4_6));
    assert!(EffortLevel::new("xhigh").known_at(V4_6));
}
