//! A client on 4.30 and a host on 4.31 talk as before: protocol 4.31 adds the
//! panels and groups a host keeps, and names a session for as long as its work
//! goes on.

use floti_protocol::channels::panels::{
    GroupAddRequest, KeptPanel, KeptPanels, OwnerPanels, PanelAddRequest, PanelOwner, PanelSession,
    PanelShows,
};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{BackendId, PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_30: ProtocolVersion = ProtocolVersion::new(4, 30);
const V4_31: ProtocolVersion = ProtocolVersion::new(4, 31);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_31_adds_panels_and_groups_and_a_sessions_lasting_id() {
    assert!(PROTOCOL_VERSION >= V4_31);
    assert_eq!(negotiate(V4_31, V4_30), Ok(V4_30));
    let differences = differences(&record_text(V4_30), &record_text(V4_31)).unwrap();
    let changed: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.change != Change::Added)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(changed, ["KeptArtifact", "SessionRecord"]);
    let mut channels: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.part == Part::Channel)
        .map(|difference| difference.name.as_str())
        .collect();
    channels.sort_unstable();
    assert_eq!(
        channels,
        [
            "groups:add",
            "groups:list",
            "groups:order",
            "groups:remove",
            "groups:rename",
            "panels:add",
            "panels:keep",
            "panels:list",
            "panels:order",
            "panels:remove",
        ]
    );
}

#[test]
fn a_list_of_panels_has_the_shape_clients_build_against() {
    let panel = |id, shows, session| KeptPanel {
        id,
        shows,
        maker: None,
        kept: id == 1,
        opened_at: "2026-12-27T10:00:00.000Z".into(),
        session,
    };
    let terminal = PanelShows::Terminal {
        id: 3,
        started_at_ms: 1_798_365_600_000,
    };
    let member = PanelSession {
        id: 7,
        name: "api".into(),
        conversation_id: None,
        backend: BackendId::new("codex"),
    };
    let list = KeptPanels {
        owners: vec![
            OwnerPanels {
                owner: PanelOwner::Session {
                    session: "a1".into(),
                },
                panels: vec![panel(1, terminal, None)],
            },
            OwnerPanels {
                owner: PanelOwner::Group { group: "g1".into() },
                panels: vec![panel(
                    2,
                    PanelShows::Session {
                        session: "a1".into(),
                    },
                    Some(member),
                )],
            },
        ],
    };
    assert_eq!(
        serde_json::to_value(list).unwrap(),
        json!({ "owners": [
            { "owner": { "kind": "session", "session": "a1" }, "panels": [{
                "id": 1,
                "shows": { "kind": "terminal", "id": 3, "startedAtMs": 1_798_365_600_000_u64 },
                "maker": null,
                "kept": true,
                "openedAt": "2026-12-27T10:00:00.000Z",
                "session": null,
            }] },
            { "owner": { "kind": "group", "group": "g1" }, "panels": [{
                "id": 2,
                "shows": { "kind": "session", "session": "a1" },
                "maker": null,
                "kept": false,
                "openedAt": "2026-12-27T10:00:00.000Z",
                "session": {
                    "id": 7,
                    "name": "api",
                    "conversationId": null,
                    "backend": "codex",
                },
            }] },
        ] })
    );
}

#[test]
fn what_a_request_leaves_out_is_nobodys_not_kept_and_takes_no_place() {
    let add: PanelAddRequest = serde_json::from_value(json!({
        "owner": { "kind": "session", "session": "a1" },
        "shows": { "kind": "file", "path": "/work/notes.md" },
    }))
    .unwrap();
    assert_eq!((add.maker, add.kept, add.replaces), (None, false, None));
    let group: GroupAddRequest = serde_json::from_value(json!({ "name": "Release" })).unwrap();
    assert!(group.sessions.is_empty());
}
