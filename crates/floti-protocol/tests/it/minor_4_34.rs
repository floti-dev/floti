//! A client on 4.33 and a host on 4.34 talk as before: protocol 4.34 says
//! which file what an agent runs in the background writes to.

use floti_protocol::channels::sessions::BackgroundTask;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_33: ProtocolVersion = ProtocolVersion::new(4, 33);
const V4_34: ProtocolVersion = ProtocolVersion::new(4, 34);

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

#[test]
fn protocol_4_34_adds_the_output_of_a_background_task_and_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_34);
    assert_eq!(negotiate(V4_34, V4_33), Ok(V4_33));
    let differences = differences(&record_text(V4_33), &record_text(V4_34)).unwrap();
    let named: Vec<(&str, Change)> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change))
        .collect();
    assert_eq!(named, [("BackgroundTask", Change::Changed)]);
}

#[test]
fn a_task_whose_output_is_not_known_reads_as_a_4_33_hosts() {
    let plain = json!({
        "id": "b1",
        "kind": "command",
        "name": "pnpm build",
        "nameIsCommandLine": true,
        "startedAtMs": 7,
    });
    let mut task: BackgroundTask = serde_json::from_value(plain.clone()).unwrap();
    assert_eq!(task.output, None);
    assert_eq!(serde_json::to_value(&task).unwrap(), plain);
    task.output = Some("/tmp/b1.output".into());
    assert_eq!(
        serde_json::to_value(&task).unwrap()["output"],
        "/tmp/b1.output"
    );
}
