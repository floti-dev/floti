use super::*;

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
        FromEngine::Loaded,
        FromEngine::Text("Où est-il ?".into()),
        FromEngine::Text(String::new()),
        FromEngine::Failed("The model’s file is not there.".into()),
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
fn neither_sound_nor_text_is_printed() {
    assert_eq!(
        format!("{:?}", ToEngine::Sound(vec![42; 3])),
        "Sound(3 bytes)"
    );
    assert_eq!(
        format!("{:?}", FromEngine::Text("a secret".into())),
        "Text(8 bytes)"
    );
}
