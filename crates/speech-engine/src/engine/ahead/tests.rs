use super::*;

const LOUD_ONE: [i16; FRAME] = [5_000; FRAME];
const SOFT: [i16; FRAME] = [20; FRAME];

/// What is said after each of `frames`, with the place it was said at. A cut is
/// made in the middle.
fn events(watcher: &mut Watcher, frame: &[i16], count: usize) -> Vec<(usize, Event)> {
    let said = (1..=count).filter_map(|at| {
        let event = watcher.hear(frame)?;
        if event == Event::Cut {
            watcher.begin(PIECE / 2);
        }
        Some((at, event))
    });
    said.collect()
}

/// One that has heard a little room and then talk.
fn talking(frames: usize) -> Watcher {
    let mut watcher = Watcher::default();
    assert_eq!(events(&mut watcher, &SOFT, 50), []);
    assert_eq!(events(&mut watcher, &LOUD_ONE, frames), []);
    watcher
}

#[test]
fn it_is_heard_half_a_second_into_a_pause_and_given_up_when_the_talk_goes_on() {
    let mut watcher = talking(50);
    assert_eq!(events(&mut watcher, &SOFT, 100), [(25, Event::Hear)]);
    assert!(watcher.is_ahead());
    assert_eq!(events(&mut watcher, &LOUD_ONE, 10), [(3, Event::GoOn)]);
    assert!(!watcher.is_ahead());
    assert_eq!(events(&mut watcher, &SOFT, 30), [(25, Event::Hear)]);
}

#[test]
fn a_click_alone_leaves_what_was_heard_ahead() {
    let mut watcher = talking(50);
    events(&mut watcher, &SOFT, 30);
    assert_eq!(events(&mut watcher, &LOUD_ONE, 2), []);
    assert_eq!(events(&mut watcher, &SOFT, 30), []);
    assert!(watcher.is_ahead());
    // A third is talk, however long after.
    assert_eq!(events(&mut watcher, &LOUD_ONE, 1), [(1, Event::GoOn)]);
}

#[test]
fn a_pause_goes_on_over_a_click() {
    let mut watcher = talking(50);
    events(&mut watcher, &SOFT, 10);
    events(&mut watcher, &LOUD_ONE, 2);
    assert_eq!(events(&mut watcher, &SOFT, 30), [(13, Event::Hear)]);
}

#[test]
fn without_a_pause_it_is_cut_before_it_is_too_long() {
    let mut watcher = Watcher::default();
    let most = PIECE / FRAME + 1;
    let said = events(&mut watcher, &LOUD_ONE, 2 * most);
    assert_eq!(said[0], (most, Event::Cut));
    assert!(said.iter().all(|(_, event)| *event == Event::Cut));
    // The talk went on over the cut, so its rest is worth hearing.
    assert_eq!(events(&mut watcher, &SOFT, 25), [(25, Event::Hear)]);
}

#[test]
fn what_was_said_between_a_cut_and_the_pause_it_is_made_in_counts() {
    let mut watcher = talking(PIECE / FRAME - 60);
    events(&mut watcher, &SOFT, 10);
    watcher.begin(PIECE - 30 * FRAME);
    assert!(watcher.may_have_words(&[]));
    watcher.begin(20 * FRAME);
    assert!(!watcher.may_have_words(&[]), "a pause alone");
}

#[test]
fn a_word_stands_out_from_the_room_before_it() {
    let watcher = talking(50);
    let of = |sample: i16, frames: usize| vec![sample; frames * FRAME];
    let room = of(20, 25);
    assert!(watcher.stands_out(&room, &of(90, 3)));
    for (sample, frames) in [(90, 2), (40, 50), (20, 50), (0, 50), (5_000, 0)] {
        assert!(!watcher.stands_out(&room, &of(sample, frames)), "{sample}");
    }
    // A microphone that gives nothing in a pause.
    assert!(!watcher.stands_out(&of(0, 25), &of(3, 10)));
    assert!(watcher.stands_out(&of(0, 25), &of(90, 3)));
}

#[test]
fn nothing_is_heard_ahead_where_nobody_talks() {
    let mut watcher = Watcher::default();
    assert_eq!(events(&mut watcher, &[0; FRAME], 400), []);
    assert_eq!(events(&mut watcher, &SOFT, 400), []);
}

#[test]
fn talk_goes_up_and_down_however_soft_it_is() {
    let of = |parts: &[(i16, usize)]| {
        let samples = parts
            .iter()
            .flat_map(|&(sample, frames)| vec![sample; frames * FRAME]);
        is_lively(&samples.collect::<Vec<_>>())
    };
    assert!(of(&[(3, 50), (15, 10)]));
    assert!(of(&[(20, 50), (5_000, 50)]));
    assert!(!of(&[(3, 50), (60, 2)]), "a click");
    assert!(!of(&[(20, 50), (60, 50)]), "a room");
    for even in [0, 3, 300, 5_000] {
        assert!(!of(&[(even, 50)]), "{even}");
    }
    assert!(!of(&[]));
}
