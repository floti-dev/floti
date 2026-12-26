//! A client on 4.27 and a host on 4.28 talk as before: protocol 4.28 adds a
//! server's public link, beside the one on the tailnet.

use floti_protocol::channels::shares::{
    PublicLink, Share, ShareAsker, SharePhase, SharesAskRequest,
};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_27: ProtocolVersion = ProtocolVersion::new(4, 27);
const V4_28: ProtocolVersion = ProtocolVersion::new(4, 28);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_28_adds_a_servers_public_link_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_28);
    assert_eq!(negotiate(V4_28, V4_27), Ok(V4_27));
    let mut differences: Vec<(Part, Change, String)> =
        differences(&record_text(V4_27), &record_text(V4_28))
            .unwrap()
            .into_iter()
            .map(|difference| (difference.part, difference.change, difference.name))
            .collect();
    differences.sort_by(|a, b| a.2.cmp(&b.2));
    assert_eq!(
        differences,
        [
            (Part::Type, Change::Added, "PublicLink".to_owned()),
            (Part::Type, Change::Changed, "Share".to_owned()),
            (Part::Type, Change::Changed, "SharesAskRequest".to_owned()),
        ]
    );
}

#[test]
fn a_4_27_side_says_nothing_of_public_links_and_is_read_so() {
    let share: Share = serde_json::from_value(json!({
        "source": { "kind": "sessionPort", "session": 3, "port": 5173 },
        "scope": "tailnet",
        "phase": "private",
        "address": null,
        "askedBy": null,
    }))
    .unwrap();
    assert_eq!(share.public, None);
    let stop = json!({ "session": 3, "port": 5173, "share": false });
    let ask: SharesAskRequest = serde_json::from_value(stop.clone()).unwrap();
    assert_eq!(ask.public, None);
    assert_eq!(serde_json::to_value(ask).unwrap(), stop);
}

#[test]
fn a_public_link_has_the_shape_clients_build_against() {
    let link = PublicLink {
        phase: SharePhase::Shared,
        address: Some("https://computer.example.ts.net".into()),
        asked_by: ShareAsker::Agent,
        problem: None,
        allow_at: None,
        settling: true,
    };
    assert_eq!(
        serde_json::to_value(link).unwrap(),
        json!({
            "phase": "shared",
            "address": "https://computer.example.ts.net",
            "askedBy": "agent",
            "problem": null,
            "allowAt": null,
            "settling": true,
        })
    );
}
