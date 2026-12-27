//! A client on 4.31 and a host on 4.32 talk as before: protocol 4.32 shares an
//! artifact by a link.

use floti_protocol::channels::shares::{
    ArtifactShare, ArtifactShareLink, ShareAsker, SharePhase, SharesState,
};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_31: ProtocolVersion = ProtocolVersion::new(4, 31);
const V4_32: ProtocolVersion = ProtocolVersion::new(4, 32);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_32_adds_the_links_of_artifacts() {
    assert!(PROTOCOL_VERSION >= V4_32);
    assert_eq!(negotiate(V4_32, V4_31), Ok(V4_31));
    let differences = differences(&record_text(V4_31), &record_text(V4_32)).unwrap();
    let changed: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.change != Change::Added)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(changed, ["SharesState"]);
    let channels: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.part == Part::Channel)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(channels, ["artifacts:share"]);
}

#[test]
fn the_artifacts_shared_are_told_apart_from_the_servers_and_left_out_when_there_are_none() {
    let mut state = SharesState {
        on: true,
        ..SharesState::default()
    };
    let plain = json!({ "on": true, "problem": null, "shares": [] });
    assert_eq!(serde_json::to_value(&state).unwrap(), plain);
    // What a 4.31 host sends.
    assert_eq!(serde_json::from_value::<SharesState>(plain).unwrap(), state);
    state.artifacts.push(ArtifactShare {
        artifact: "3f9a0c21be".into(),
        tailnet: None,
        public: Some(ArtifactShareLink {
            phase: SharePhase::Shared,
            address: Some("https://computer.example.ts.net/k7mx/".into()),
            asked_by: ShareAsker::Agent,
            problem: None,
            allow_at: None,
            settling: true,
        }),
    });
    assert_eq!(
        serde_json::to_value(&state).unwrap()["artifacts"],
        json!([{
            "artifact": "3f9a0c21be",
            "tailnet": null,
            "public": {
                "phase": "shared",
                "address": "https://computer.example.ts.net/k7mx/",
                "askedBy": "agent",
                "problem": null,
                "allowAt": null,
                "settling": true,
            },
        }])
    );
}
