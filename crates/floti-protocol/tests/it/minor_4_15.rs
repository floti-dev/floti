//! A client on 4.14 still reads what a host on 4.15 sends, and a client on
//! 4.15 reads a 4.14 host: protocol 4.15 says which of a host's agent
//! backends it has now, read from the disk alone (`AgentsListing.found`),
//! optional, and changes nothing else. A 4.14 client skips it and narrows by
//! `setup:status` as it did; from a 4.14 host it reads as not said, and the
//! client asks `setup:status`.

use floti_protocol::BackendId;
use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::agents::AgentsListing;
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_14: ProtocolVersion = ProtocolVersion::new(4, 14);
const V4_15: ProtocolVersion = ProtocolVersion::new(4, 15);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

fn listing(found: Option<Vec<BackendId>>) -> AgentsListing {
    AgentsListing {
        folder: "agents".into(),
        read_only: None,
        agents: Vec::new(),
        bad: Vec::new(),
        shipped: Vec::new(),
        installed: None,
        found,
        starts_on: None,
    }
}

#[test]
fn protocol_4_15_adds_an_optional_found_list_to_the_agents_listing_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_15);
    let (before, after) = (record_text(V4_14), record_text(V4_15));
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![Difference {
            part: Part::Type,
            name: "AgentsListing".to_owned(),
            change: Change::Changed,
        }]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    let schema = &after["types"]["AgentsListing"];
    assert!(schema["properties"].get("found").is_some());
    assert!(
        !schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "found"),
        "AgentsListing.found is optional"
    );
}

#[test]
fn a_4_14_client_is_welcomed_and_reads_a_4_15_listing_with_found_as_it_always_did() {
    assert_eq!(negotiate(V4_15, V4_14), Ok(V4_14));
    let sent: Value =
        from_payload(&to_payload(&listing(Some(vec![BackendId::new("codex")]))).unwrap()).unwrap();
    let before: Value = serde_json::from_str(&record_text(V4_14)).unwrap();
    let schema = &before["types"]["AgentsListing"];
    assert_ne!(schema.get("additionalProperties"), Some(&json!(false)));
    for field in schema["required"].as_array().unwrap() {
        let field = field.as_str().unwrap();
        assert!(sent.get(field).is_some(), "{field} is sent: {sent}");
    }
    assert_eq!(sent["found"], json!(["codex"]));
}

#[test]
fn a_4_15_client_reads_a_4_14_listing_as_not_saying_which_backends_are_found() {
    let older: AgentsListing = from_payload(
        &to_payload(&json!({
            "folder": "agents", "readOnly": null, "agents": [], "bad": [], "shipped": []
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(older.found, None);
    // Not said is not "none found".
    let none = listing(Some(Vec::new()));
    let wire: Value = from_payload(&to_payload(&none).unwrap()).unwrap();
    assert_eq!(wire["found"], json!([]));
}
