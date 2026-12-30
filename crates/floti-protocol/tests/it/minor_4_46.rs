//! Protocol 4.46 has the host clean up what was said: a setting, and a note
//! beside how a part of voice typing stands. A client may also send its sound
//! at a quarter of its size, and the desktop app can say that it stays open when
//! an update or a restart asks it to quit.

use floti_protocol::channels::speech::{
    SoundEncoding, SoundForm, SpeechPart, SpeechStanding, SpeechStartRequest,
};
use floti_protocol::channels::workspace::HostSettingsPatch;
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_45: ProtocolVersion = ProtocolVersion::new(4, 45);
const V4_46: ProtocolVersion = ProtocolVersion::new(4, 46);

#[test]
fn protocol_4_46_changes_the_settings_and_the_speech_and_adds_the_app_that_stays() {
    assert!(PROTOCOL_VERSION >= V4_46);
    assert_eq!(negotiate(V4_46, V4_45), Ok(V4_45));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_46)
        .expect("4.46 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named = |added: bool| {
        let mut names: Vec<_> = differences
            .iter()
            .filter(|each| (each.change == Change::Added) == added)
            .map(|each| each.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(named(true), ["update:appStays"]);
    assert_eq!(
        named(false),
        [
            "HostSettings",
            "HostSettingsPatch",
            "SoundEncoding",
            "SpeechPart"
        ]
    );
}

#[test]
fn a_note_is_there_only_where_there_is_something_to_say() {
    let older = json!({ "standing": { "kind": "unavailable" }, "bytes": 0, "here": 0 });
    let mut part: SpeechPart = serde_json::from_value(older.clone()).unwrap();
    assert_eq!(part.standing, SpeechStanding::Unavailable);
    assert_eq!(part.note, None);
    assert_eq!(serde_json::to_value(&part).unwrap(), older);
    part.note = Some("The processor is too old.".into());
    let told = serde_json::to_value(&part).unwrap();
    assert_eq!(told["note"], "The processor is too old.");
    let patch: HostSettingsPatch =
        serde_json::from_value(json!({ "speechCleanup": true })).unwrap();
    assert_eq!(patch.speech_cleanup, Some(true));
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
