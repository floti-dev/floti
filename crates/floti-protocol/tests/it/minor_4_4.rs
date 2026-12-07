//! A client on 4.3 still reads what a host on 4.4 sends, and that host still
//! reads what the client sends: protocol 4.4 adds four workspace parts, each
//! one agent's own (`.claude/skills`, `.codex`, `.pi` and `.agents/plugins`),
//! and changes nothing else.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::common::{SessionRecord, SessionStatus};
use floti_protocol::channels::sessions::LaunchedSession;
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendId, WorkspacePart};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::{Value, json};

const V4_3: ProtocolVersion = ProtocolVersion::new(4, 3);
const V4_4: ProtocolVersion = ProtocolVersion::new(4, 4);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

fn record_of(version: ProtocolVersion) -> Value {
    serde_json::from_str(&record_text(version)).unwrap()
}

/// The names a record's enum type takes, in its order.
fn names(record: &Value, name: &str) -> Vec<String> {
    let ty = &record["types"][name];
    ty["enum"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .map(|value| value.as_str().unwrap().to_owned())
                .collect()
        })
        .or_else(|| {
            ty["oneOf"].as_array().map(|values| {
                values
                    .iter()
                    .map(|value| value["const"].as_str().unwrap().to_owned())
                    .collect()
            })
        })
        .unwrap_or_else(|| panic!("{name} is not an enum: {ty}"))
}

#[test]
fn protocol_4_4_adds_each_agents_own_workspace_parts_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_4);
    let found = differences(&record_text(V4_3), &record_text(V4_4)).unwrap();
    assert_eq!(
        found,
        vec![Difference {
            part: Part::Type,
            name: "WorkspacePart".to_owned(),
            change: Change::Changed,
        }]
    );

    // The part names only grow: every 4.3 name is still there.
    let (before, after) = (record_of(V4_3), record_of(V4_4));
    let old = names(&before, "WorkspacePart");
    let new = names(&after, "WorkspacePart");
    let added: Vec<&String> = new.iter().filter(|name| !old.contains(name)).collect();
    assert!(
        old.iter().all(|name| new.contains(name)),
        "{old:?} in {new:?}"
    );
    assert_eq!(added, ["claudeSkills", "codex", "pi", "agentsPlugins"]);
}

#[test]
fn a_4_3_client_and_a_4_4_host_read_each_other() {
    assert_eq!(negotiate(V4_4, V4_3), Ok(V4_3));

    // What a 4.3 host said of a launch still reads.
    let launched = json!({
        "session": serde_json::to_value(session()).unwrap(),
        "overlays": ["dev"],
        "composedInstructions": true,
        "warnings": [],
        "notTaken": ["commands", "workflows"],
    });
    let read: LaunchedSession = from_payload(&to_payload(&launched).unwrap()).unwrap();
    assert_eq!(
        read.not_taken,
        [WorkspacePart::Commands, WorkspacePart::Workflows]
    );

    // A 4.4 launch names an agent's own part by a name of its own.
    let named = to_payload(&LaunchedSession {
        not_taken: vec![WorkspacePart::Codex, WorkspacePart::AgentsPlugins],
        ..read
    })
    .unwrap();
    let as_json: Value = from_payload(&named).unwrap();
    assert_eq!(as_json["notTaken"], json!(["codex", "agentsPlugins"]));
}

#[test]
fn only_instructions_and_shared_skills_are_portable() {
    let portable: Vec<WorkspacePart> = WorkspacePart::ALL
        .into_iter()
        .filter(|part| part.is_portable())
        .collect();
    assert_eq!(
        portable,
        [WorkspacePart::Instructions, WorkspacePart::Skills]
    );
}

fn session() -> SessionRecord {
    SessionRecord {
        id: 12,
        name: "dev".into(),
        label: None,
        title: None,
        cwd: "/work/a repo".into(),
        branch: None,
        project_path: None,
        profile_id: None,
        argv: Vec::new(),
        conversation_id: None,
        backend: BackendId::claude_code(),
        status: SessionStatus::Running,
        started_at: "2026-12-07T10:00:00Z".into(),
        ended_at: None,
        duration_ms: None,
        exit_code: None,
        parent_id: None,
        parent_name: None,
        agent: None,
        command: None,
        stopped: false,
        ended_by: None,
        kept: false,
        last_report: None,
        outlive: false,
        permission_mode: None,
        launched_as: None,
    }
}
