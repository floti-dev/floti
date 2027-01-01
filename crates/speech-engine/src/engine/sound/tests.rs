use super::*;

/// Answers what it is told to, one try after the other, and keeps what it was
/// given.
struct Says(Vec<Option<&'static str>>, Vec<Vec<f32>>);

impl Model for Says {
    fn hear(&mut self, sound: &[f32], _: &Stop) -> Option<String> {
        self.1.push(sound.to_vec());
        self.0.remove(0).map(str::to_owned)
    }

    fn mark(&mut self, _: &str) -> Option<Vec<floti_speech_cleanup::Tag>> {
        None
    }
}

#[test]
fn a_long_sound_is_cut_in_the_middle_of_its_quietest_place() {
    let mut sound = vec![5_000; PIECE + RATE];
    // Quieter, but too early for a piece worth its while.
    sound[5 * RATE..6 * RATE].fill(0);
    // Too short to be a pause.
    sound[22 * RATE..22 * RATE + PAUSE / 4].fill(0);
    sound[25 * RATE..25 * RATE + PAUSE].fill(-40);
    assert_eq!(cut(&sound), 25 * RATE + PAUSE / 2);
}

#[test]
fn a_cut_leaves_a_piece_that_is_heard_at_once_however_loud_it_is() {
    for sample in [0, i16::MIN, i16::MAX] {
        let at = cut(&vec![sample; PIECE + 1]);
        assert!((PIECE * 2 / 3..=PIECE).contains(&at), "{at}");
    }
    let mut sound = vec![9_000; PIECE + 1];
    sound[PIECE - PAUSE..PIECE].fill(0);
    assert_eq!(cut(&sound), PIECE - PAUSE / 2);
}

fn heard(model: &mut Says, sound: &[i16]) -> Option<String> {
    hear(model, sound, false, &Stop::default())
}

/// The noise of a room, which is as loud all the time.
fn room(loud: i16) -> Vec<i16> {
    (0..3 * RATE).map(|at| (at % 41) as i16 * loud).collect()
}

#[test]
fn a_room_in_which_nobody_talks_is_not_given_to_the_model() {
    let mut model = Says(vec![], vec![]);
    for silent in [vec![], vec![0; RATE], vec![1, -1, 0], room(8)] {
        assert_eq!(heard(&mut model, &silent).as_deref(), Some(""));
    }
    assert!(model.1.is_empty());
}

#[test]
fn faint_talk_is_heard() {
    let mut model = Says(vec![Some("Yes.")], vec![]);
    let mut talk = room(1);
    for sample in &mut talk[RATE..2 * RATE] {
        *sample *= 5;
    }
    assert_eq!(heard(&mut model, &talk).as_deref(), Some("Yes."));
}

#[test]
fn an_empty_answer_is_asked_again_with_half_a_second_of_quiet_in_front() {
    let mut model = Says(vec![Some(" "), Some("Yes.")], vec![]);
    assert_eq!(heard(&mut model, &[16_384, -328]).as_deref(), Some("Yes."));
    assert_eq!(model.1[0], [0.5, -328.0 / 32_768.0]);
    let (quiet, sound) = model.1[1].split_at(RATE / 2);
    assert!(quiet.iter().all(|&sample| sample == 0.0));
    assert_eq!(sound, model.1[0]);
}

#[test]
fn the_longest_piece_is_whole_and_no_longer_than_the_model_takes_on_a_second_try() {
    let mut model = Says(vec![Some(""), Some("Yes.")], vec![]);
    let sound: Vec<i16> = (0..PIECE).map(|at| (at % 9_000) as i16).collect();
    assert_eq!(heard(&mut model, &sound).as_deref(), Some("Yes."));
    assert_eq!(model.1[0].len(), PIECE);
    assert_eq!(model.1[1].len(), 30 * RATE);
    assert_eq!(model.1[1][LEAD..], model.1[0]);
}

#[test]
fn loud_noise_of_which_the_model_makes_nothing_is_not_tried_again() {
    let mut model = Says(vec![Some("")], vec![]);
    assert_eq!(heard(&mut model, &room(100)).as_deref(), Some(""));
    assert_eq!(model.1.len(), 1);
}

#[test]
fn an_answer_and_a_failure_are_taken_as_they_are() {
    let mut model = Says(vec![Some("Yes."), None], vec![]);
    assert_eq!(heard(&mut model, &[9_000]).as_deref(), Some("Yes."));
    assert_eq!(heard(&mut model, &[9_000]), None);
    assert_eq!(model.1.len(), 2);
}

#[test]
fn a_piece_as_long_as_can_be_has_room_for_the_second_try() {
    let mut model = Says(vec![Some(""), Some("Yes.")], vec![]);
    let mut talk = vec![20; PIECE + RATE / 50 - 1];
    talk[..5 * RATE].fill(5_000);
    assert_eq!(heard(&mut model, &talk).as_deref(), Some("Yes."));
    let lengths: Vec<usize> = model.1.iter().map(Vec::len).collect();
    assert_eq!(lengths, [talk.len(), MOST]);
}

#[test]
fn a_room_in_which_something_was_said_is_heard_and_tried_again() {
    let mut model = Says(vec![Some(""), Some("Yes.")], vec![]);
    let text = hear(&mut model, &room(8), true, &Stop::default());
    assert_eq!(text.as_deref(), Some("Yes."));
}
