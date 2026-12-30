use super::*;

fn request() -> Request {
    Request {
        id: 7,
        begins: "<begin>".into(),
        text: "où est “le secret”".into(),
        ends: "<end>".into(),
        most: 300,
        stops: vec!["\n".into(), String::new()],
    }
}

#[test]
fn every_frame_is_read_as_it_was_written() {
    let mut bytes = Vec::new();
    let sent = [
        ToEngine::Keep("<begin>".into()),
        ToEngine::Write(request()),
        ToEngine::Stop(7),
    ];
    for frame in &sent {
        frame.write(&mut bytes).unwrap();
    }
    let mut from = bytes.as_slice();
    for frame in sent {
        assert_eq!(ToEngine::read(&mut from).unwrap(), Some(frame));
    }
    assert_eq!(ToEngine::read(&mut from).unwrap(), None);

    let mut bytes = Vec::new();
    let answers = [
        FromEngine::Loaded,
        FromEngine::NotLoaded("Why.".into()),
        FromEngine::Text {
            id: 7,
            text: "Où ?".into(),
        },
        FromEngine::Failed {
            id: 8,
            why: "Why.".into(),
        },
    ];
    for frame in &answers {
        frame.write(&mut bytes).unwrap();
    }
    let mut from = bytes.as_slice();
    for frame in answers {
        assert_eq!(FromEngine::read(&mut from).unwrap(), Some(frame));
    }
    assert_eq!(FromEngine::read(&mut from).unwrap(), None);
}

#[test]
fn a_frame_that_is_not_whole_is_an_error() {
    let mut bytes = Vec::new();
    ToEngine::Write(request()).write(&mut bytes).unwrap();
    let inside = &bytes[5..];
    // The three texts have to be there; what follows them are stops.
    for end in 0..8 + 3 * 4 + "<begin>où est “le secret”<end>".len() {
        let mut cut = Vec::new();
        frames::write(&mut cut, WRITE, &inside[..end]).unwrap();
        assert!(ToEngine::read(&mut cut.as_slice()).is_err(), "cut at {end}");
    }
    let mut longer = Vec::new();
    frames::write(&mut longer, STOP, &[1, 0, 0, 0, 9]).unwrap();
    assert!(ToEngine::read(&mut longer.as_slice()).is_err());
}

#[test]
fn nothing_of_a_prompt_or_a_text_is_in_the_debug_of_a_frame() {
    let shown = format!(
        "{:?} {:?} {:?}",
        ToEngine::Keep("secret".into()),
        ToEngine::Write(request()),
        FromEngine::Text {
            id: 1,
            text: "secret".into()
        }
    );
    assert!(!shown.contains("secret"), "{shown}");
}
