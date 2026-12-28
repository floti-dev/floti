//! A client on 4.3 still reads what a host on 4.4 sends, and that host still
//! reads what the client sends: protocol 4.4 adds four workspace parts, each
//! one agent's own (`.claude/skills`, `.codex`, `.pi` and `.agents/plugins`),
//! a backend's models, effort levels and whether it has Auto to
//! `BackendDescriptor`, a backend to `Profile` and `ProfileDraft`, and
//! `session:notTaken`, which a launcher asks before a launch, and changes
//! nothing else. `WorkspacePart` takes no name it does not know, so a host
//! leaves the new parts out of what it sends a connection that agreed 4.3:
//! the welcome's backends and a launch's `notTaken`. The three new descriptor
//! fields and the profile's backend are optional: a 4.3 client skips them, a
//! 4.4 client reads a 4.3 host's descriptor as offering no model, no effort
//! and no Auto, and a 4.4 host reads a 4.3 client's profile as running on
//! the launcher's default.

use floti_protocol::backend::{BackendFeature, WorkspaceSupport};
use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::common::{SessionRecord, SessionStatus};
use floti_protocol::channels::sessions::{
    EffortLevel, LaunchedSession, Profile, ProfileDraft, RestoreSessionsResult, RestoredSession,
};
use floti_protocol::message::{ClientInfo, ClientKind, Hello};
use floti_protocol::record::{Change, Difference, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendDescriptor, BackendId, HostIdentity, Message, WorkspacePart};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde::Deserialize;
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
fn protocol_4_4_adds_each_agents_own_workspace_parts_a_backends_choices_and_a_profiles_backend_and_nothing_else()
 {
    assert!(PROTOCOL_VERSION >= V4_4);
    let found = differences(&record_text(V4_3), &record_text(V4_4)).unwrap();
    let difference = |part, name: &str, change| Difference {
        part,
        name: name.to_owned(),
        change,
    };
    assert_eq!(
        found,
        vec![
            difference(Part::Channel, "session:notTaken", Change::Added),
            difference(Part::Type, "BackendDescriptor", Change::Changed),
            difference(Part::Type, "NotTakenRequest", Change::Added),
            difference(Part::Type, "Profile", Change::Changed),
            difference(Part::Type, "ProfileDraft", Change::Changed),
            difference(Part::Type, "WorkspacePart", Change::Changed),
        ]
    );
    // A profile changes only by an optional backend.
    let (before, after) = (record_of(V4_3), record_of(V4_4));
    for name in ["Profile", "ProfileDraft"] {
        let mut changed = after["types"][name].clone();
        changed["properties"]
            .as_object_mut()
            .unwrap()
            .remove("backend")
            .unwrap_or_else(|| panic!("4.4 adds {name}.backend"));
        if let Some(required) = changed.get("required").and_then(Value::as_array) {
            assert!(
                !required.iter().any(|each| each == "backend"),
                "{name}.backend is optional"
            );
        }
        assert_eq!(before["types"][name], changed, "{name}");
    }

    // A descriptor changes only by its workspace's default, which lists every
    // part it cannot take (the new ones too), and by three optional fields.
    let without_default = |record: &Value| {
        let mut descriptor = record["types"]["BackendDescriptor"].clone();
        descriptor["properties"]["workspace"]
            .as_object_mut()
            .unwrap()
            .remove("default")
            .expect("the workspace has a default");
        descriptor
    };
    let mut changed = without_default(&after);
    for field in ["models", "efforts", "auto"] {
        changed["properties"]
            .as_object_mut()
            .unwrap()
            .remove(field)
            .unwrap_or_else(|| panic!("4.4 adds BackendDescriptor.{field}"));
        if let Some(required) = changed.get("required").and_then(Value::as_array) {
            assert!(
                !required.iter().any(|each| each == field),
                "BackendDescriptor.{field} is optional"
            );
        }
    }
    assert_eq!(without_default(&before), changed);

    // The part names only grow: every 4.3 name is still there.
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
fn a_4_4_client_reads_a_4_3_hosts_descriptor_as_offering_no_choices() {
    let older: BackendDescriptor = from_payload(
        &to_payload(&json!({
            "id": "claude-code",
            "name": "Claude Code",
            "features": ["run"],
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(older.models.is_empty());
    assert!(older.efforts.is_empty());
    assert!(!older.auto);

    // A 4.4 host's descriptor carries them on the wire, and reads back whole.
    let newer = claude_code();
    let read: BackendDescriptor = from_payload(&to_payload(&newer).unwrap()).unwrap();
    assert_eq!(read, newer);
    let wire = serde_json::to_value(&newer).unwrap();
    assert_eq!(wire["models"], json!(["opus"]));
    assert_eq!(wire["efforts"], json!(["low", "max"]));
    assert_eq!(wire["auto"], json!(true));
}

/// `WorkspacePart` as a 4.3 client has it: five names and no others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum WorkspacePartV43 {
    Instructions,
    Skills,
    Commands,
    Subagents,
    Workflows,
}

/// What a 4.3 client reads of a welcome's backends.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WelcomeV43 {
    protocol: ProtocolVersion,
    backends: Vec<BackendV43>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackendV43 {
    id: BackendId,
    workspace: WorkspaceSupportV43,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceSupportV43 {
    instruction_files: Vec<String>,
    takes: Vec<WorkspacePartV43>,
    cannot_take: Vec<WorkspacePartV43>,
}

/// What a 4.3 client reads of a launch's answer.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchedV43 {
    overlays: Vec<String>,
    not_taken: Vec<WorkspacePartV43>,
}

#[derive(Debug, Deserialize)]
struct RestoredV43 {
    launched: LaunchedV43,
}

#[derive(Debug, Deserialize)]
struct RestoreResultV43 {
    restored: Vec<RestoredV43>,
}

/// A host on 4.4 whose Claude Code takes its own `.claude` parts and names
/// every other agent's as not taken, as the host's does.
fn host() -> HostIdentity {
    HostIdentity {
        protocol: V4_4,
        host_version: "4.4.0".into(),
        backends: vec![claude_code()],
        computer: None,
    }
}

/// Claude Code as a 4.4 host describes it: its own `.claude` parts taken,
/// with a model, two effort levels and Auto.
fn claude_code() -> BackendDescriptor {
    BackendDescriptor::new(
        BackendId::claude_code(),
        "Claude Code",
        [BackendFeature::Run],
    )
    .with_workspace(WorkspaceSupport::taking(
        ["CLAUDE.md", "AGENTS.md"],
        [
            WorkspacePart::Instructions,
            WorkspacePart::Skills,
            WorkspacePart::ClaudeSkills,
            WorkspacePart::Commands,
            WorkspacePart::Subagents,
            WorkspacePart::Workflows,
        ],
    ))
    .with_choices(
        ["opus"],
        [EffortLevel::new("low"), EffortLevel::new("max")],
        true,
    )
}

fn welcome_to(protocol: ProtocolVersion) -> Value {
    let hello = Hello {
        protocol,
        client: ClientInfo {
            name: "a client".into(),
            kind: ClientKind::Tui,
            device_name: None,
        },
        capabilities: vec!["terminal".into()],
    };
    match host().answer(&hello).0 {
        Message::Welcome(welcome) => serde_json::to_value(&welcome).unwrap(),
        other => panic!("a hello at {protocol} was not welcomed: {other:?}"),
    }
}

#[test]
fn a_4_3_client_reads_a_4_4_hosts_welcome_which_names_only_the_parts_4_3_knows() {
    // What the host would send a 4.4 client is what a 4.3 one cannot read.
    let full = welcome_to(V4_4);
    assert_eq!(
        full["backends"][0]["workspace"]["cannotTake"],
        json!(["codex", "pi", "agentsPlugins"])
    );
    assert!(serde_json::from_value::<WelcomeV43>(full).is_err());

    // It carries the backend's choices, which a 4.3 client skips.
    let older = welcome_to(V4_3);
    assert_eq!(older["backends"][0]["models"], json!(["opus"]));
    let welcome: WelcomeV43 =
        serde_json::from_value(older).expect("a 4.3 client reads its welcome");
    assert_eq!(welcome.protocol, V4_3);
    let [claude] = welcome.backends.as_slice() else {
        panic!("one backend: {:?}", welcome.backends);
    };
    assert_eq!(claude.id, BackendId::claude_code());
    assert_eq!(
        claude.workspace.instruction_files,
        ["CLAUDE.md", "AGENTS.md"]
    );
    // As a 4.3 host said it: every part it knew taken, nothing it could not.
    assert_eq!(
        claude.workspace.takes,
        [
            WorkspacePartV43::Instructions,
            WorkspacePartV43::Skills,
            WorkspacePartV43::Commands,
            WorkspacePartV43::Subagents,
            WorkspacePartV43::Workflows,
        ]
    );
    assert!(claude.workspace.cannot_take.is_empty());
}

#[test]
fn a_4_3_client_reads_a_4_4_launch_and_restore_which_name_only_the_parts_4_3_knows() {
    let launched = LaunchedSession {
        session: session(),
        overlays: vec!["dev".into()],
        composed_instructions: false,
        warnings: Vec::new(),
        not_taken: vec![
            WorkspacePart::Commands,
            WorkspacePart::Codex,
            WorkspacePart::Pi,
            WorkspacePart::AgentsPlugins,
        ],
    };
    let full = to_payload(&launched).unwrap();
    assert!(from_payload::<LaunchedV43>(&full).is_err());

    let as_4_4 = launched.clone().known_at(V4_4);
    assert_eq!(as_4_4, launched, "a 4.4 client is told every part");

    let read: LaunchedV43 = from_payload(&to_payload(&launched.clone().known_at(V4_3)).unwrap())
        .expect("a 4.3 client reads its launch");
    assert_eq!(read.overlays, ["dev"]);
    assert_eq!(read.not_taken, [WorkspacePartV43::Commands]);

    let restore = RestoreSessionsResult {
        restored: vec![RestoredSession { from: 7, launched }],
        failed: Vec::new(),
        running: Vec::new(),
    };
    let read: RestoreResultV43 = from_payload(&to_payload(&restore.known_at(V4_3)).unwrap())
        .expect("a 4.3 client reads its restore");
    assert_eq!(
        read.restored[0].launched.not_taken,
        [WorkspacePartV43::Commands]
    );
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
        notify: None,
        thread: None,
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

#[test]
fn a_4_3_client_and_a_4_4_host_read_each_others_profiles() {
    // A 4.3 client's draft names no backend: the launcher's default.
    let draft = json!({
        "name": "API work",
        "root": "C:/work/api",
        "overlays": [],
        "access": [],
        "model": null,
        "effort": null,
        "permissionMode": null,
        "agent": null,
        "mcp": [],
        "openingPrompt": null,
        "pinnedOrder": null,
    });
    let read: ProfileDraft = from_payload(&to_payload(&draft).unwrap()).unwrap();
    assert_eq!(read.backend, None);

    // A 4.4 host's profile with a backend still reads as a 4.3 one: the
    // record of 4.3 has no field it would trip on, and serde skips it.
    let profile = Profile {
        id: 4,
        name: "API work".into(),
        root: "C:/work/api".into(),
        overlays: vec![],
        access: vec![],
        model: None,
        effort: None,
        permission_mode: None,
        agent: None,
        mcp: vec![],
        opening_prompt: None,
        pinned_order: None,
        session_agents: None,
        remote_control: None,
        backend: Some(BackendId::new("other-agent")),
        created_at: "2026-12-07T09:00:00Z".into(),
        updated_at: "2026-12-07T09:00:00Z".into(),
        models: Default::default(),
        efforts: Default::default(),
        pi: None,
    };
    let sent: Value = from_payload(&to_payload(&profile).unwrap()).unwrap();
    assert_eq!(sent["backend"], json!("other-agent"));
    let without: Value = {
        let mut older = sent.clone();
        older.as_object_mut().unwrap().remove("backend");
        older
    };
    let read: Profile = from_payload(&to_payload(&without).unwrap()).unwrap();
    assert_eq!(read.backend, None);
    let known_at_4_3 = record_of(V4_3)["types"]["Profile"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    assert!(!known_at_4_3.iter().any(|key| key == "backend"));
}
