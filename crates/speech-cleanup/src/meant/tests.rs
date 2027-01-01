use super::*;

/// Texts and what the rules alone make of them.
#[track_caller]
fn becomes(texts: &[(&str, &str)]) {
    for (said, expected) in texts {
        assert_eq!(meant(said, None), *expected, "from {said:?}");
    }
}

#[track_caller]
fn stays(texts: &[&str]) {
    let texts: Vec<_> = texts.iter().map(|&text| (text, text)).collect();
    becomes(&texts);
}

/// A tag for each word: `.` keeps, `o` opener, `f` filler, `r` restart, `t`
/// taken back, `c` cue.
fn tags(marked: &str) -> Vec<Tag> {
    let tag = |mark| {
        let kind = match mark {
            'o' => Kind::Opener,
            'f' => Kind::Filler,
            'r' => Kind::Restart,
            't' => Kind::TakenBack,
            'c' => Kind::Cue,
            _ => Kind::Keep,
        };
        let sure = if kind == Kind::Keep { 0.0 } else { 0.9 };
        Tag {
            kind,
            sure,
            ..Tag::default()
        }
    };
    marked
        .chars()
        .filter(|mark| !mark.is_whitespace())
        .map(tag)
        .collect()
}

#[track_caller]
fn tagged(cases: &[(&str, &str, &str)]) {
    for (said, marks, expected) in cases {
        let tags = tags(marks);
        assert_eq!(tags.len(), said.split_whitespace().count(), "{said:?}");
        assert_eq!(meant(said, Some(&tags)), *expected, "from {said:?}");
    }
}

#[test]
fn a_number_takes_the_place_of_a_number() {
    becomes(&[
        ("Order 20 chairs, no wait, 30.", "Order 30 chairs."),
        ("Meet at 4, actually no, 5.", "Meet at 5."),
        (
            "It takes 2 days, sorry no, 3 days to dry.",
            "It takes 3 days to dry.",
        ),
    ]);
    // A number of another kind takes no place.
    stays(&["We moved in May, no wait, 2 weeks later."]);
}

#[test]
fn what_is_said_again_takes_the_place_of_what_was() {
    becomes(&[
        (
            "The picnic is on Sunday, no wait, on Monday.",
            "The picnic is on Monday.",
        ),
        (
            "Paint it in the morning, or rather, in the evening.",
            "Paint it in the evening.",
        ),
        ("Don't stop, wait no, stop.", "Stop."),
    ]);
}

#[test]
fn a_name_takes_the_place_of_a_name() {
    becomes(&[("Give it to Maria, I mean Jonas.", "Give it to Jonas.")]);
}

#[test]
fn one_word_before_a_pause_takes_the_place_of_one() {
    becomes(&[("Paint the door green, no, blue.", "Paint the door blue.")]);
}

#[test]
fn scratch_that_takes_back_all_there_was() {
    becomes(&[
        (
            "Water roses today. Scratch that, the lawn needs it more.",
            "The lawn needs it more.",
        ),
        (
            "Bring bread. Buy more milk, never mind, we have plenty.",
            "Bring bread. We have plenty.",
        ),
    ]);
    // Of something named, it is a thing to do.
    stays(&["Please scratch that name from the list."]);
}

#[test]
fn an_explanation_takes_nothing_back() {
    stays(&[
        "By soon I mean this week.",
        "The garden, I mean it is lovely.",
        "I am sorry about the noise.",
    ]);
}

#[test]
fn a_weak_cue_needs_the_taggers_word() {
    stays(&["Meet on Friday, sorry, on Saturday."]);
    tagged(&[(
        "Meet on Friday, sorry, on Saturday.",
        ". . t c . .",
        "Meet on Saturday.",
    )]);
}

#[test]
fn a_tagger_has_to_say_so_of_a_cue_that_begins_with_i() {
    let said = "Take the red one, I mean the green one.";
    tagged(&[
        (said, ". . . . . . . . .", said),
        (said, ". . t t c c . . .", "Take the green one."),
    ]);
}

#[test]
fn an_opener_and_a_filler_go_where_a_pause_bears_them_out() {
    tagged(&[
        (
            "So, the ferry leaves at noon.",
            "o . . . . .",
            "The ferry leaves at noon.",
        ),
        (
            "The ferry is, you know, late.",
            ". . . f f .",
            "The ferry is, late.",
        ),
        // Asked, it is meant.
        (
            "Do you know the harbour?",
            ". f f . .",
            "Do you know the harbour?",
        ),
        // Nothing bears out an ordinary word.
        (
            "The ferry leaves at noon.",
            ". f . . .",
            "The ferry leaves at noon.",
        ),
    ]);
}

#[test]
fn a_false_start_goes_where_what_follows_bears_it_out() {
    tagged(&[
        (
            "We should we should leave early.",
            "r r . . . .",
            "We should leave early.",
        ),
        (
            "Pack the, pack the blue tent.",
            "r r . . . .",
            "Pack the blue tent.",
        ),
        (
            "The cam the camera is charged.",
            "r r . . . .",
            "The camera is charged.",
        ),
    ]);
}

#[test]
fn a_false_start_with_something_of_its_own_stays() {
    tagged(&[
        // A number, a negation, a second name and a word said twice on purpose.
        ("Bring 4 bring cups.", "r r . .", "Bring 4 bring cups."),
        ("Do not do it today.", "r r . . .", "Do not do it today."),
        (
            "Call Maria call Jonas.",
            "r r . .",
            "Call Maria call Jonas.",
        ),
        (
            "It was very very cold.",
            ". . r . .",
            "It was very very cold.",
        ),
    ]);
}

#[test]
fn like_and_a_doubled_pronoun_go_without_a_tagger() {
    becomes(&[
        ("Like we could walk there.", "We could walk there."),
        ("It was, like, really far.", "It was, really far."),
        (
            "Call and like ask for a table.",
            "Call and ask for a table.",
        ),
        ("I think it's, it's raining.", "I think it's raining."),
    ]);
    stays(&["Like I said, it is far.", "I like it a lot."]);
}

#[test]
fn a_question_gets_its_mark_and_a_text_its_end() {
    becomes(&[
        ("Where is the ladder.", "Where is the ladder?"),
        ("So can we leave now", "So can we leave now?"),
        ("The ladder is in the shed,", "The ladder is in the shed."),
        ("Do number one first.", "Do number one first."),
        ("Two words", "Two words"),
    ]);
}

#[test]
fn lines_stay_and_each_keeps_its_own_tags() {
    tagged(&[(
        "So, feed the cat.\n\nSo, lock the door.",
        "o . . . o . . .",
        "Feed the cat.\n\nLock the door.",
    )]);
}

#[test]
fn tags_that_are_not_one_for_each_word_are_not_listened_to() {
    let said = "So, the ferry leaves at noon.";
    assert_eq!(meant(said, Some(&tags("o"))), said);
    assert_eq!(meant("", None), "");
}

#[test]
fn the_dont_before_what_is_said_again_goes_with_it() {
    becomes(&[
        (
            "Don't water the fern, wait no, water the fern.",
            "Water the fern.",
        ),
        (
            "Please do not lock the gate, no wait, lock the gate.",
            "Please do lock the gate.",
        ),
    ]);
    // The "not" of another clause stays.
    becomes(&[(
        "If not, water the fern, no wait, water the moss.",
        "If not, water the moss.",
    )]);
}

#[test]
fn a_doubled_pronoun_leaves_the_sentence_its_capital() {
    becomes(&[
        ("It's, it's still raining.", "It's still raining."),
        (
            "We left. They, they came later.",
            "We left. They came later.",
        ),
        ("and it's, it's still raining", "and it's still raining."),
    ]);
}

#[test]
fn scratch_that_before_a_new_sentence_takes_the_whole_one_before() {
    becomes(&[
        (
            "Water the roses. Scratch that, call the plumber.",
            "Call the plumber.",
        ),
        (
            "Water the roses. Scratch that, the plumber is coming.",
            "The plumber is coming.",
        ),
        (
            "Water the roses. Scratch that, this is no day for it.",
            "This is no day for it.",
        ),
        // A thing for a thing.
        (
            "Water the roses. Scratch that, the lawn.",
            "Water the lawn.",
        ),
    ]);
}
