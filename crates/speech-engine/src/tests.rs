use floti_speech_cleanup::{Case, Kind, Mark};

use super::*;

const TAG: Tag = Tag {
    kind: Kind::Cue,
    sure: 0.75,
    case: Case::AllCapitals,
    mark: Some(Mark::Colon),
};

#[test]
fn what_one_side_writes_the_other_reads() {
    let sent = [
        ToEngine::Begin(Form::SPEECH),
        ToEngine::Sound(vec![1, 2, 3]),
        ToEngine::Sound(Vec::new()),
        ToEngine::Finish,
        ToEngine::Begin(Form {
            encoding: Encoding::Pcm16,
            rate: 48_000,
            channels: 2,
        }),
        ToEngine::Cancel,
        ToEngine::Mark("Où est-il ?".into()),
    ];
    let mut wire = Vec::new();
    for frame in &sent {
        frame.write(&mut wire).unwrap();
    }
    let mut from = wire.as_slice();
    for frame in sent {
        assert_eq!(ToEngine::read(&mut from).unwrap(), Some(frame));
    }
    assert_eq!(ToEngine::read(&mut from).unwrap(), None);

    let answered = [
        FromEngine::Loaded("0.2.0".into()),
        FromEngine::Text("Où est-il ?".into()),
        FromEngine::Text(String::new()),
        FromEngine::Failed("The model’s file is not there.".into()),
        FromEngine::Tags(Some(vec![Tag::default(), TAG])),
        FromEngine::Tags(Some(Vec::new())),
        FromEngine::Tags(None),
    ];
    let mut wire = Vec::new();
    for frame in &answered {
        frame.write(&mut wire).unwrap();
    }
    let mut from = wire.as_slice();
    for frame in answered {
        assert_eq!(FromEngine::read(&mut from).unwrap(), Some(frame));
    }
    assert_eq!(FromEngine::read(&mut from).unwrap(), None);
}

#[test]
fn a_frame_is_its_length_its_kind_and_its_bytes() {
    let mut wire = Vec::new();
    ToEngine::Begin(Form::SPEECH).write(&mut wire).unwrap();
    ToEngine::Sound(vec![7, 8]).write(&mut wire).unwrap();
    assert_eq!(
        wire,
        [6, 0, 0, 0, 1, 0, 1, 0x80, 0x3e, 0, 0, 2, 0, 0, 0, 2, 7, 8]
    );
}

#[test]
fn what_is_cut_off_or_no_frame_is_an_error() {
    let mut whole = Vec::new();
    ToEngine::Sound(vec![1, 2, 3]).write(&mut whole).unwrap();
    for end in 1..whole.len() {
        let cut = ToEngine::read(&mut &whole[..end]).unwrap_err();
        assert_eq!(cut.kind(), io::ErrorKind::UnexpectedEof, "cut at {end}");
    }
    for wrong in [
        // A kind, a form and an encoding nobody knows.
        &[0, 0, 0, 0, 99][..],
        &[1, 0, 0, 0, BEGIN, 0],
        &[6, 0, 0, 0, BEGIN, 9, 1, 0, 0, 0, 0],
        // Far longer than any frame, refused before it is made room for.
        &[0xff, 0xff, 0xff, 0xff, SOUND],
    ] {
        let refused = ToEngine::read(&mut &*wrong).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData, "{wrong:?}");
    }
    assert!(FromEngine::read(&mut &[1, 0, 0, 0, TEXT, 0xff][..]).is_err());
}

#[test]
fn a_frame_carries_no_more_than_the_most() {
    let mut wire = Vec::new();
    ToEngine::Sound(vec![0; MOST_BYTES])
        .write(&mut wire)
        .unwrap();
    assert!(ToEngine::read(&mut wire.as_slice()).unwrap().is_some());
    wire.clear();
    assert!(
        ToEngine::Sound(vec![0; MOST_BYTES + 1])
            .write(&mut wire)
            .is_err()
    );
    assert!(wire.is_empty(), "nothing of it was written");
}

#[test]
fn a_loaded_frame_without_a_version_is_read_as_0_1_sends_it() {
    let loaded = FromEngine::read(&mut &[0, 0, 0, 0, LOADED][..]).unwrap();
    assert_eq!(loaded, Some(FromEngine::Loaded(String::new())));
}

#[test]
fn the_tags_of_the_longest_text_fit_in_a_frame_and_a_longer_text_is_refused() {
    let text = "a ".repeat(MOST_TEXT / 2);
    let tags = vec![TAG; text.split_whitespace().count()];
    let mut wire = Vec::new();
    ToEngine::Mark(text.clone()).write(&mut wire).unwrap();
    assert!(ToEngine::read(&mut wire.as_slice()).unwrap().is_some());
    wire.clear();
    FromEngine::Tags(Some(tags)).write(&mut wire).unwrap();

    wire.clear();
    assert!(ToEngine::Mark(text.clone() + "a").write(&mut wire).is_err());
    assert!(wire.is_empty(), "nothing of it was written");
    write(&mut wire, MARK, (text + "a").as_bytes()).unwrap();
    assert!(ToEngine::read(&mut wire.as_slice()).is_err());
}

#[test]
fn neither_sound_nor_text_is_printed() {
    assert_eq!(
        format!("{:?}", ToEngine::Sound(vec![42; 3])),
        "Sound(3 bytes)"
    );
    assert_eq!(
        format!("{:?}", FromEngine::Text("a secret".into())),
        "Text(8 bytes)"
    );
    assert_eq!(
        format!("{:?}", ToEngine::Mark("a secret".into())),
        "Mark(8 bytes)"
    );
    assert_eq!(
        format!("{:?}", FromEngine::Tags(Some(vec![TAG]))),
        "Tags(1 words)"
    );
}
