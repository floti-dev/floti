//! Protocol 4.46 lets a client send its sound at a quarter of its size.

use floti_protocol::channels::speech::{SoundEncoding, SoundForm, SpeechStartRequest};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_46: ProtocolVersion = ProtocolVersion::new(4, 46);

#[test]
fn protocol_4_46_only_changes_how_a_sound_may_be_written() {
    assert!(PROTOCOL_VERSION >= V4_46);
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_46)
        .expect("4.46 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named: Vec<_> = differences
        .iter()
        .map(|difference| (difference.name.as_str(), difference.change == Change::Added))
        .collect();
    assert_eq!(named, [("SoundEncoding", false)]);
}

#[test]
fn a_sound_in_ima_adpcm_is_asked_for_by_its_name() {
    let request = SpeechStartRequest {
        form: SoundForm {
            encoding: SoundEncoding::ImaAdpcm,
            ..SoundForm::SPEECH
        },
    };
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        json!({ "form": { "encoding": "imaAdpcm", "rate": 16000, "channels": 1 } })
    );
}
