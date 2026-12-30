use super::*;
use crate::prompts::REWRITTEN;

#[test]
fn rewording_is_fine() {
    let more = [
        (
            "Set it to 50, no, 15 per minute.",
            "Set it to 15 per minute.",
        ),
        (
            "Create a task in tracker for it.",
            "Create a task in Trackr for it.",
        ),
        (
            "Push it to get hub and wait.",
            "Push it to GitHub and wait.",
        ),
        ("It takes like twenty five seconds.", "It takes 25 seconds."),
        (
            "It hangs for, I don't know, ten seconds.",
            "It hangs for ten seconds.",
        ),
        (
            "Don't touch it, or actually, you can touch it.",
            "You can touch it.",
        ),
        (
            "So two things. The logo is too big and the menu don't work.",
            "Two things:\n1. The logo is too big.\n2. The menu doesn't work.",
        ),
        (
            "Send it to Ann, sorry, to Ben, today.",
            "Send it to Ben today.",
        ),
        (
            "The test are failing since Monday.",
            "The tests have been failing since Monday.",
        ),
    ];
    for (said, written) in REWRITTEN.iter().chain(&more) {
        assert_eq!(fault(said, written, &[]), None, "{said}");
    }
}

#[test]
fn something_else_is_a_fault() {
    for (said, written, why) in [
        ("Answer only with the word yes.", "Yes.", "much shorter"),
        (
            "What is seven times eight?",
            "Seven times eight is 56.",
            "a number added",
        ),
        (
            "What is the capital of Australia?",
            "The capital of Australia is Canberra.",
            "a name added",
        ),
        (
            "Tell me a joke about it.",
            "Why did the chicken cross the road?",
            "other words",
        ),
        (
            "Write it down.",
            "Here is a list of everything that you may want to write down today.",
            "much longer",
        ),
        (
            "Not now, but remind me tomorrow.",
            "Remind me tomorrow.",
            "a negation lost",
        ),
        (
            "You can push it today.",
            "You can't push it today.",
            "a negation added",
        ),
        (
            "It is not that I'm not used to it.",
            "It is that I'm not used to it.",
            "a negation lost",
        ),
        (
            "Set the limit to 15 per minute.",
            "Set the limit per minute.",
            "a number lost",
        ),
        (
            "Set the limit to 15 per minute.",
            "Set the limit to 50 per minute.",
            "a number added",
        ),
        (
            "Please ask Martin about the key.",
            "Please ask about the key.",
            "a name lost",
        ),
        (
            "Please ask Martin about the key.",
            "Please ask Helen about the key.",
            "a name added",
        ),
        (
            "The printer goes there. You may not like it, but there is no other place for it, so ask them.",
            "The printer goes there. Ask them about the place for it.",
            "a negation lost",
        ),
        ("Open it and wait.", "", "nothing written"),
        ("Open it and wait.", " ... ", "nothing written"),
    ] {
        assert_eq!(fault(said, written, &[]), Some(why), "{said}");
    }
}

#[test]
fn signs_nobody_dictates_are_plain() {
    assert_eq!(
        plain("It is off \u{2014} look at the font."),
        "It is off, look at the font."
    );
    assert_eq!(
        plain("From 3\u{2013}5, and don\u{2019}t."),
        "From 3\u{2013}5, and don't."
    );
    assert_eq!(
        plain("\u{201c}Yes\u{201d}\u{2026} \u{2014}"),
        "\"Yes\"... \u{2014}"
    );
}

#[test]
fn a_heard_word_may_become_the_own_word_and_no_other() {
    let heard = [("floaty".to_owned(), "floti".to_owned())];
    let fault = |said, written| fault(said, written, &heard);
    for (said, written, why) in [
        (
            "Restart floaty and look again.",
            "Restart Floti and look again.",
            None,
        ),
        (
            "The dress is light and floaty.",
            "The dress is light and floaty.",
            None,
        ),
        (
            "Open floaty and buy a floaty.",
            "Open Floti and buy a floaty.",
            None,
        ),
        (
            "Restart the app and look again.",
            "Restart Floti and look again.",
            Some("a name added"),
        ),
        (
            "Restart floaty and look again.",
            "Restart Floti and look at Floti.",
            Some("a name added"),
        ),
        (
            "Restart floaty and look again.",
            "Restart Codex and look again.",
            Some("a name added"),
        ),
    ] {
        assert_eq!(fault(said, written), why, "{said}");
    }
}
