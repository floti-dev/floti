//! A client on 4.27 and a host on 4.28 talk as before: protocol 4.28 adds the
//! list of crashed sessions, and has a resume name the ended session it goes on
//! from.

use floti_protocol::channels::sessions::ResumeSessionRequest;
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
fn protocol_4_28_adds_the_crashed_sessions_and_the_session_a_resume_goes_on_from_and_nothing_else()
{
    assert!(PROTOCOL_VERSION >= V4_28);
    assert_eq!(negotiate(V4_28, V4_27), Ok(V4_27));
    let mut found: Vec<(Part, Change, String)> =
        differences(&record_text(V4_27), &record_text(V4_28))
            .unwrap()
            .into_iter()
            .map(|difference| (difference.part, difference.change, difference.name))
            .collect();
    found.sort_by(|a, b| a.2.cmp(&b.2));
    assert_eq!(
        found,
        [
            (
                Part::Type,
                Change::Changed,
                "ResumeSessionRequest".to_owned()
            ),
            (Part::Type, Change::Changed, "ResumedSession".to_owned()),
            (Part::Channel, Change::Added, "session:crashed".to_owned()),
        ]
    );
}

#[test]
fn a_4_27_clients_resume_names_no_session() {
    let older = json!({ "sessionId": "0b9c", "cols": 80, "rows": 24 });
    let request: ResumeSessionRequest = serde_json::from_value(older.clone()).unwrap();
    assert_eq!(request.session, None);
    assert_eq!(serde_json::to_value(request).unwrap(), older);
}
