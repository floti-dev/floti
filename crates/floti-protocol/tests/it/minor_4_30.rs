//! A client on 4.29 and a host on 4.30 talk as before: protocol 4.30 adds the
//! pages agents made that a host keeps, with the switch for the tools that make
//! them, the artifact a tool call published and an artifact for the desktop to
//! open, and names a past conversation's session.

use floti_protocol::channels::agent_desktop::DesktopOpen;
use floti_protocol::channels::artifacts::{
    ArtifactFileRequest, ArtifactPictureRequest, KeptArtifact, KeptArtifactKind, KeptArtifacts,
};
use floti_protocol::channels::sessions::{BlockBody, PublishedArtifact, ToolState};
use floti_protocol::channels::workspace::HostSettings;
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendId, PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_29: ProtocolVersion = ProtocolVersion::new(4, 29);
const V4_30: ProtocolVersion = ProtocolVersion::new(4, 30);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_30_adds_the_artifacts_a_host_keeps_and_a_conversations_session() {
    assert!(PROTOCOL_VERSION >= V4_30);
    assert_eq!(negotiate(V4_30, V4_29), Ok(V4_29));
    let differences = differences(&record_text(V4_29), &record_text(V4_30)).unwrap();
    let changed: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.change != Change::Added)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(
        changed,
        [
            "ConversationBlock",
            "DesktopOpen",
            "HistorySession",
            "HostSettings",
            "HostSettingsPatch",
        ]
    );
    let mut channels: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.part == Part::Channel)
        .map(|difference| difference.name.as_str())
        .collect();
    channels.sort_unstable();
    assert_eq!(
        channels,
        [
            "artifacts:delete",
            "artifacts:file",
            "artifacts:files",
            "artifacts:list",
            "artifacts:picture",
            "artifacts:versions",
        ]
    );
}

#[test]
fn an_artifact_has_the_shape_clients_build_against() {
    let list = KeptArtifacts {
        artifacts: vec![KeptArtifact {
            id: "3f9a0c21be".into(),
            title: "Which way to sync".into(),
            summary: String::new(),
            kind: KeptArtifactKind::Markdown,
            version: 2,
            session: Some(3),
            thread: None,
            session_title: None,
            backend: BackendId::new("codex"),
            created_at: "2026-12-26T10:00:00.000Z".into(),
            updated_at: "2026-12-26T11:00:00.000Z".into(),
            picture: false,
        }],
    };
    assert_eq!(
        serde_json::to_value(list).unwrap(),
        json!({ "artifacts": [{
            "id": "3f9a0c21be",
            "title": "Which way to sync",
            "summary": "",
            "kind": "markdown",
            "version": 2,
            "session": 3,
            "sessionTitle": null,
            "backend": "codex",
            "createdAt": "2026-12-26T10:00:00.000Z",
            "updatedAt": "2026-12-26T11:00:00.000Z",
            "picture": false,
        }] })
    );
}

#[test]
fn a_file_starts_at_its_first_byte_and_a_picture_is_asked_for_unless_one_is_given() {
    let file: ArtifactFileRequest =
        serde_json::from_value(json!({ "artifact": "a", "version": 1, "path": "index.html" }))
            .unwrap();
    assert_eq!(file.offset, 0);
    let asked = json!({ "artifact": "a", "version": 1 });
    let picture: ArtifactPictureRequest = serde_json::from_value(asked.clone()).unwrap();
    assert_eq!(picture.draw, None);
    assert_eq!(serde_json::to_value(picture).unwrap(), asked);
}

#[test]
fn a_publish_and_the_artifact_to_open_have_the_shape_clients_build_against() {
    let call = |artifact| BlockBody::Tool {
        name: "mcp__floti-artifacts__artifact_publish".into(),
        summary: "index.md".into(),
        state: ToolState::Done,
        output: None,
        edits: Vec::new(),
        todos: Vec::new(),
        artifact,
    };
    let mut plain = json!({
        "kind": "tool",
        "name": "mcp__floti-artifacts__artifact_publish",
        "summary": "index.md",
        "state": "done",
        "output": null,
    });
    assert_eq!(serde_json::to_value(call(None)).unwrap(), plain);
    let made = call(Some(PublishedArtifact {
        id: "3f9a0c21be".into(),
        version: 2,
    }));
    plain["artifact"] = json!({ "id": "3f9a0c21be", "version": 2 });
    assert_eq!(serde_json::to_value(made).unwrap(), plain);

    assert_eq!(
        serde_json::to_value(DesktopOpen::Artifact {
            id: "3f9a0c21be".into(),
            version: 2,
        })
        .unwrap(),
        json!({ "view": "artifact", "id": "3f9a0c21be", "version": 2 })
    );
}

#[test]
fn a_host_that_says_nothing_of_the_artifact_tools_reads_as_having_them_on() {
    // What a 4.29 host sends.
    let settings: HostSettings = serde_json::from_value(json!({
        "scanRoots": [], "pinnedProjects": [], "firstRunCompletedAt": null,
        "backendPaths": {}, "terminalShell": null, "transcriptArchiveMaxBytes": 1,
        "browserMcp": true, "browserMcpLocalOnly": false, "sessionMcp": true,
        "restoreWithoutAsking": false,
    }))
    .unwrap();
    assert!(settings.artifacts);
}
