//! Protocol 4.45 brings voice typing: `speech:*` and its two settings.

use floti_protocol::bytes::Bytes;
use floti_protocol::channels::speech::{
    SoundEncoding, SoundForm, SpeechPart, SpeechSoundRequest, SpeechStanding, SpeechStartRequest,
    SpeechState, SpeechText, SpeechTurnOffRequest,
};
use floti_protocol::channels::workspace::{HostSettingsPatch, SpeechWord};
use floti_protocol::record::{Change, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde_json::json;

const V4_44: ProtocolVersion = ProtocolVersion::new(4, 44);
const V4_45: ProtocolVersion = ProtocolVersion::new(4, 45);

#[test]
fn protocol_4_45_adds_voice_typing_and_changes_only_the_settings() {
    assert!(PROTOCOL_VERSION >= V4_45);
    assert_eq!(negotiate(V4_45, V4_44), Ok(V4_44));
    let records = records(&records_dir()).unwrap();
    let at = records
        .iter()
        .position(|(version, _)| *version == V4_45)
        .expect("4.45 has a record");
    let differences = differences(&records[at - 1].1, &records[at].1).unwrap();
    let named = |added| {
        let mut names: Vec<_> = differences
            .iter()
            .filter(|difference| (difference.change == Change::Added) == added)
            .map(|difference| difference.name.as_str())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        named(true),
        [
            "SoundEncoding",
            "SoundForm",
            "SpeechPart",
            "SpeechPartName",
            "SpeechSoundRequest",
            "SpeechStanding",
            "SpeechStartRequest",
            "SpeechStarted",
            "SpeechState",
            "SpeechText",
            "SpeechTextRequest",
            "SpeechTurnOffRequest",
            "SpeechTurnOnRequest",
            "SpeechWord",
            "speech:cancel",
            "speech:finish",
            "speech:sound",
            "speech:start",
            "speech:status",
            "speech:turnOff",
            "speech:turnOn",
        ]
    );
    assert_eq!(named(false), ["HostSettings", "HostSettingsPatch"]);
}

#[test]
fn how_voice_typing_stands_has_the_shape_clients_build_against() {
    let state = SpeechState {
        speech: SpeechPart {
            standing: SpeechStanding::Failed {
                why: "The disk is full.".into(),
            },
            bytes: 9,
            here: 4,
            note: None,
        },
        cleanup: None,
    };
    assert_eq!(
        serde_json::to_value(&state).unwrap(),
        json!({
            "speech": {
                "standing": { "kind": "failed", "why": "The disk is full." },
                "bytes": 9,
                "here": 4,
            },
            "cleanup": null,
        })
    );
    assert_eq!(
        serde_json::to_value(SpeechStartRequest {
            form: SoundForm::SPEECH
        })
        .unwrap(),
        json!({ "form": { "encoding": "pcm16", "rate": 16000, "channels": 1 } })
    );
    assert_eq!(
        serde_json::to_value(SoundEncoding::ImaAdpcm).unwrap(),
        json!("imaAdpcm")
    );
    let off: SpeechTurnOffRequest = serde_json::from_value(json!({ "part": "speech" })).unwrap();
    assert!(!off.remove, "what was downloaded stays unless it is said");
}

#[test]
fn a_word_of_the_users_own_needs_only_the_word() {
    let patch: HostSettingsPatch =
        serde_json::from_value(json!({ "speechWords": [{ "word": "Trackr" }] })).unwrap();
    assert_eq!(
        patch.speech_words,
        Some(vec![SpeechWord {
            word: "Trackr".into(),
            heard: Vec::new(),
            what: None,
        }])
    );
}

#[test]
fn neither_sound_nor_text_is_printed() {
    let sound = SpeechSoundRequest {
        id: 1,
        sound: Bytes(vec![201, 202]),
    };
    assert!(!format!("{sound:?}").contains("201"));
    let text = SpeechText {
        heard: "um a secret".into(),
        text: "A secret".into(),
    };
    assert_eq!(format!("{text:?}"), "SpeechText(11 and 8 bytes)");
}
