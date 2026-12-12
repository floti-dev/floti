//! A client on 4.10 still reads what a host on 4.11 sends, and a client on
//! 4.11 reads a 4.10 host: protocol 4.11 says what each agent CLI keeps in a
//! project (`ClaudeInventory.backends`, from each backend's
//! `WorkspaceSupport.project_files`) and which backend a start that names
//! none runs on (`AgentsListing.startsOn`), and changes nothing else. A 4.10
//! client skips the new fields; from a 4.10 host they read as not said.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::agents::AgentsListing;
use floti_protocol::channels::workspace::{BackendInventory, ClaudeInventory};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendId, PROTOCOL_VERSION, ProtocolVersion, WorkspaceSupport};
use serde_json::{Value, json};

const V4_10: ProtocolVersion = ProtocolVersion::new(4, 10);
const V4_11: ProtocolVersion = ProtocolVersion::new(4, 11);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_11_adds_what_each_agent_keeps_in_a_project_and_where_a_start_runs() {
    assert!(PROTOCOL_VERSION >= V4_11);
    let (before, after) = (record_text(V4_10), record_text(V4_11));
    let difference = |name: &str, change: Change| Difference {
        part: Part::Type,
        name: name.to_owned(),
        change,
    };
    assert_eq!(
        differences(&before, &after).unwrap(),
        vec![
            difference("AgentsListing", Change::Changed),
            difference("BackendInventory", Change::Added),
            difference("ClaudeInventory", Change::Changed),
            difference("WorkspaceSupport", Change::Changed),
        ]
    );
    let after: Value = serde_json::from_str(&after).unwrap();
    for (owner, field) in [
        ("AgentsListing", "startsOn"),
        ("ClaudeInventory", "backends"),
        ("WorkspaceSupport", "projectFiles"),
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

/// From a 4.10 host an inventory has no `backends` (it did not look, which
/// is not "none there") and a support no project files; a 4.10 client reads
/// a 4.11 inventory, skipping them.
#[test]
fn a_4_10_inventory_reads_as_not_looked_and_a_4_11_one_reads_on_a_4_10_client() {
    assert_eq!(negotiate(V4_11, V4_10), Ok(V4_10));
    let old = json!({
        "skills": 1, "commands": 0, "agents": 0,
        "hooks": false, "settings": false, "claudeMd": true, "mcp": false
    });
    let read: ClaudeInventory = from_payload(&to_payload(&old).unwrap()).unwrap();
    assert_eq!(read.backends, None);
    // And it is sent back in that shape.
    assert_eq!(serde_json::to_value(&read).unwrap(), old);

    let none_there = ClaudeInventory {
        backends: Some(Vec::new()),
        ..read.clone()
    };
    assert_eq!(
        serde_json::to_value(&none_there).unwrap()["backends"],
        json!([])
    );

    let codex = ClaudeInventory {
        backends: Some(vec![BackendInventory {
            backend: BackendId::new("codex"),
            files: vec!["AGENTS.md".into()],
            skills: 0,
            commands: None,
            agents: None,
        }]),
        ..read
    };
    let wire: Value = from_payload(&to_payload(&codex).unwrap()).unwrap();
    assert_eq!(
        wire["backends"],
        json!([{ "backend": "codex", "files": ["AGENTS.md"], "skills": 0, "commands": null, "agents": null }])
    );

    let support: WorkspaceSupport = serde_json::from_value(json!({
        "instructionFiles": ["AGENTS.md"], "takes": ["instructions"], "cannotTake": []
    }))
    .unwrap();
    assert!(support.project_files.is_empty());
    assert_eq!(support.project_markers().count(), 0);
}

#[test]
fn a_listing_from_a_4_10_host_names_no_backend_a_start_runs_on() {
    let listing: AgentsListing = serde_json::from_value(json!({
        "folder": "/agents", "readOnly": null, "agents": [], "bad": [], "shipped": []
    }))
    .unwrap();
    assert_eq!(listing.starts_on, None);
}

#[test]
fn the_markers_are_the_project_files_at_the_folders_top_level() {
    let support = WorkspaceSupport::default().keeping([
        ".claude/",
        "CLAUDE.md",
        ".claude/settings.json",
        ".claude/hooks/",
        ".mcp.json",
    ]);
    assert_eq!(
        support.project_markers().collect::<Vec<_>>(),
        [".claude", "CLAUDE.md", ".mcp.json"]
    );
}
