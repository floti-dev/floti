use super::*;
use crate::prompts::CORRECTED;
use crate::tests::{Says, now};

fn chunks_of(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn settled(said: &str, answers: &[&str]) -> (String, Vec<String>) {
    let mut model = Says::these(answers);
    (now(settle(said, "", &mut model)), model.asked)
}

#[test]
fn cues_are_found_with_what_belongs_to_them() {
    for (said, cue) in [
        (
            "Take the red one, scratch that, the blue one.",
            "scratch that,",
        ),
        (
            "Come at 415. We'll scratch that 445 is fine.",
            "We'll scratch that",
        ),
        (
            "Look at the first and uh scratch that the second.",
            "and uh scratch that",
        ),
        (
            "Add it. Actually, strike that. Go on.",
            "Actually, strike that.",
        ),
        ("Make it ten, no, twelve.", "no,"),
        ("Make it ten, no wait, sorry, twelve.", "no wait, sorry,"),
        ("Make two of them, make that three.", "make that"),
        ("Make it ten, sorry, no, twelve.", "sorry, no,"),
        ("Make it ten, sorry, twelve.", ""),
        ("Make it ten, actually twelve.", ""),
        ("There is no other place for it.", ""),
        ("I actually like it, and that's what I mean, really.", ""),
        ("By that I mean the one with the hat.", ""),
        ("Sorry, I was late.", ""),
        ("I'm sorry about it.", ""),
        ("I would rather wait for it.", ""),
        ("Take the small one or rather all of them.", ""),
        ("Take the small one, or rather all of them.", "or rather"),
        ("Scratch that.", ""),
        ("", ""),
    ] {
        let chunks = chunks_of(said);
        let found = find_cue(&chunks, 0).map(|cue| chunks[cue.start..cue.end].join(" "));
        assert_eq!(found.unwrap_or_default(), cue, "{said}");
    }
}

#[test]
fn every_example_of_the_prompt_is_an_edit_the_check_allows() {
    for (said, settled) in CORRECTED {
        let (before, rest) = said.split_once('[').unwrap();
        let (inside, after) = rest.split_once(']').unwrap();
        let [before, inside, after] = [before, inside, after].map(chunks_of);
        let cue = Cue {
            start: before.len(),
            end: before.len() + inside.len(),
        };
        let chunks = [before, inside, after].concat();
        let made = meant(settled, &chunks, cue, (0, chunks.len()));
        let wanted = (*settled != NOTHING).then(|| chunks_of(settled));
        assert_eq!(made, wanted, "{said}");
    }
}

#[test]
fn only_the_sentences_round_the_cue_are_asked_about() {
    let said = "Open them all. Close the first one, no wait, the second one. Then tell me.";
    let (text, asked) = settled(said, &["Close the second one."]);
    assert_eq!(text, "Open them all. Close the second one. Then tell me.");
    assert_eq!(asked, ["Close the first one, [no wait,] the second one."]);
}

#[test]
fn an_edit_the_model_did_not_mean_is_not_made() {
    for (said, answer) in [
        // It dropped what was said after the cue.
        (
            "Give the wall a frame, actually no frame, just a hook.",
            "Give the wall a hook.",
        ),
        // The first sentence would be gone for a part of one.
        (
            "I think they close every day, or rather for every lunch, so go early.",
            "For every lunch, so go early.",
        ),
        (
            "Take the cups out of the box, scratch that, the first two cups, and wash them.",
            "The first two cups, and wash them.",
        ),
        ("Cut the board to 90, scratch that, 80.", "80."),
    ] {
        let (text, asked) = settled(said, &[answer]);
        assert_eq!(asked.len(), 1, "{said}");
        assert_eq!(text, said);
    }
    // It undid another correction too: this one is, and that one waits.
    let said = "Take the car, sorry, the bus, and get off at the bank, no, at the park.";
    let (text, _) = settled(said, &["Take the bus, and get off at the park."]);
    assert_eq!(
        text,
        "Take the car, sorry, the bus, and get off at the park."
    );
    let said = "On Monday, no, on Tuesday we meet.";
    let (text, _) = settled(said, &["On Tuesday we meet."]);
    assert_eq!(text, "On Tuesday we meet.");
}

#[test]
fn what_stands_before_a_cue_that_is_still_there_may_not_go() {
    let said = "They call me nearly each day, or rather each evening, so be quick.";
    assert!(lost_before_cue(said, "Each evening, so be quick."));
    assert!(!lost_before_cue(
        said,
        "They call me nearly each evening, so be quick."
    ));
    // A few words may be all that was taken back.
    assert!(!lost_before_cue("Come at ten, no, eleven.", "Eleven."));
}

#[test]
fn a_correction_is_corrected() {
    let said = "Come at four, no, five, no wait, six, please.";
    let (text, asked) = settled(said, &["Come at five,", "Come at six, please."]);
    assert_eq!(text, "Come at six, please.");
    assert_eq!(
        asked,
        [
            "Come at four, [no,] five,",
            "Come at five, [no wait,] six, please."
        ]
    );
}

#[test]
fn only_the_edit_counts_not_the_models_own_words() {
    let said = "Let's all go and eat at 615. We'll scratch that 645 and then we leave.";
    let (text, _) = settled(said, &["Let's eat at 645 and then we leave."]);
    assert_eq!(text, "Let's all go and eat at 645 and then we leave.");
}

#[test]
fn another_answer_changes_nothing() {
    let said = "Open the first page, I mean the second, and wait.";
    for answer in [
        "The capital is Rome.",
        "Yes, I will do that for you right away, of course.",
        "",
        // It takes back what nobody took back, in other words.
        "Do not open anything and tell me why.",
    ] {
        assert_eq!(settled(said, &[answer]).0, said, "{answer}");
    }
}

#[test]
fn without_a_correction_nothing_changes() {
    let said = "It is late, no, it's fine.";
    for answer in ["none", said, "It is late, it's fine."] {
        assert_eq!(settled(said, &[answer]).0, said);
    }
    assert_eq!(settled("Open the log.", &[]).1.len(), 0);
}

#[test]
fn a_replacement_goes_where_the_old_words_stood() {
    let chunks = chunks_of("Get two chairs for the hall, make that three, and a lamp.");
    let made = edit(&chunks, Cue { start: 6, end: 8 }, (1, 2), 9);
    assert_eq!(made.join(" "), "Get three chairs for the hall, and a lamp.");
}

#[test]
fn lines_stay_lines() {
    let said = "Open the log.\nCome at four, no, five.\n\nThen go.";
    let (text, asked) = settled(said, &["Come at five."]);
    assert_eq!(text, "Open the log.\nCome at five.\n\nThen go.");
    assert_eq!(asked, ["Come at four, [no,] five."]);
}

#[test]
fn words_that_were_taken_back_may_not_return() {
    let (said, settled) = ("at 415, scratch that, 445", "at 445");
    assert!(brought_back(said, settled, "at 4:15"));
    assert!(!brought_back(said, settled, "At 4:45."));
}

#[test]
fn an_edit_of_another_kind_is_not_made() {
    for (said, answer) in [
        (
            "Wake them in ten minutes, make that twenty.",
            "Wake them in twenty.",
        ),
        (
            "Set the first to 200, no, 300, and the other to 100, scratch that, 150.",
            "Set the first to 150.",
        ),
        (
            "Make them lighter in the garage, or rather in the yard, and wait.",
            "Make them in the yard, and wait.",
        ),
        (
            "Write the letter in German, actually no, English is fine.",
            "English is fine.",
        ),
    ] {
        let before = said.matches(", no,").count() * usize::from(answer.ends_with("150."));
        let answers: Vec<&str> = std::iter::repeat_n("none", before)
            .chain([answer])
            .collect();
        assert_eq!(settled(said, &answers).0, said, "{answer}");
    }
}

#[test]
fn an_edit_of_the_same_kind_is_made() {
    for (said, answer) in [
        (
            "Wake them in ten minutes, make that twenty minutes.",
            "Wake them in twenty minutes.",
        ),
        (
            "Wake them at ten, no, twelve, please.",
            "Wake them at twelve, please.",
        ),
        (
            "Get a chair for the hall, make that two chairs.",
            "Get two chairs for the hall.",
        ),
        (
            "Look in the yard, or rather behind the house.",
            "Look behind the house.",
        ),
        ("Anna, no, Marie has the key.", "Marie has the key."),
        (
            "Take my old bike, scratch that, the new one.",
            "Take the new one.",
        ),
        (
            "Close the door and go home, scratch that, call me instead.",
            "Call me instead.",
        ),
    ] {
        assert_eq!(settled(said, &[answer]).0, answer, "{said}");
    }
}

#[test]
fn a_no_that_answers_somebody_is_no_part_of_a_correction() {
    let said = "No, I mean the one we talked about last week.";
    let answer = "the one we talked about last week.";
    assert_eq!(settled(said, &[answer]).0, said);
}
