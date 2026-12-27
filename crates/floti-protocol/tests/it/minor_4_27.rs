//! A client on 4.26 and a host on 4.27 talk as before: protocol 4.27 adds the
//! channels of what a host shares and the setting that turns sharing on.

use floti_protocol::channels::shares::{
    Share, ShareAsker, SharePhase, ShareScope, ShareSource, SharesState,
};
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_26: ProtocolVersion = ProtocolVersion::new(4, 26);
const V4_27: ProtocolVersion = ProtocolVersion::new(4, 27);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_27_adds_what_a_host_shares_and_its_setting_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_27);
    assert_eq!(negotiate(V4_27, V4_26), Ok(V4_26));
    let differences = differences(&record_text(V4_26), &record_text(V4_27)).unwrap();
    let named = |part: Part, change: Change| {
        let mut names: Vec<&str> = differences
            .iter()
            .filter(|difference| difference.part == part && difference.change == change)
            .map(|difference| difference.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    let channels = named(Part::Channel, Change::Added);
    assert_eq!(channels, ["shares:ask", "shares:state"]);
    let added = named(Part::Type, Change::Added);
    assert_eq!(
        added,
        [
            "Share",
            "ShareAsker",
            "SharePhase",
            "ShareScope",
            "ShareSource",
            "SharesAskRequest",
            "SharesState",
        ]
    );
    // The ones that gained an optional field.
    let changed = named(Part::Type, Change::Changed);
    assert_eq!(changed, ["HostSettings", "HostSettingsPatch"]);
    assert_eq!(
        differences.len(),
        channels.len() + added.len() + changed.len()
    );
}

#[test]
fn a_4_26_hosts_settings_read_as_sharing_nothing() {
    let older: HostSettings = serde_json::from_value(json!({
        "scanRoots": [],
        "pinnedProjects": [],
        "firstRunCompletedAt": null,
        "backendPaths": {},
        "terminalShell": null,
        "transcriptArchiveMaxBytes": 1024,
        "browserMcp": true,
        "browserMcpLocalOnly": false,
        "sessionMcp": true,
        "restoreWithoutAsking": false,
    }))
    .unwrap();
    assert!(!older.share_pages);

    let patch = HostSettingsPatch {
        share_pages: Some(true),
        ..HostSettingsPatch::default()
    };
    assert_eq!(
        serde_json::to_value(patch).unwrap(),
        json!({ "sharePages": true })
    );
}

#[test]
fn what_is_shared_has_the_shape_clients_build_against() {
    let state = SharesState {
        on: true,
        problem: None,
        shares: vec![Share {
            source: ShareSource::SessionPort {
                session: 3,
                port: 5173,
            },
            scope: ShareScope::Tailnet,
            phase: SharePhase::Shared,
            address: Some("https://computer.example.ts.net:5173".into()),
            asked_by: Some(ShareAsker::Agent),
            public: None,
        }],
        artifacts: Vec::new(),
    };
    assert_eq!(
        serde_json::to_value(state).unwrap(),
        json!({
            "on": true,
            "problem": null,
            "shares": [{
                "source": { "kind": "sessionPort", "session": 3, "port": 5173 },
                "scope": "tailnet",
                "phase": "shared",
                "address": "https://computer.example.ts.net:5173",
                "askedBy": "agent",
                "public": null,
            }],
        })
    );
}
