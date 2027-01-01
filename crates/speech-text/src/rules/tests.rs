use crate::{Names, tidy};

fn clean(text: &str) -> String {
    tidy(text, &Names::default())
}

#[track_caller]
fn becomes(texts: &[(&str, &str)]) {
    for (text, expected) in texts {
        assert_eq!(clean(text), *expected, "from {text:?}");
    }
}

#[track_caller]
fn stays(texts: &[&str]) {
    for text in texts {
        assert_eq!(clean(text), *text);
    }
}

#[test]
fn fillers_and_repeats_are_dropped() {
    becomes(&[
        (
            "Um, can you, uh, open the settings?",
            "Can you open the settings?",
        ),
        ("So um we should wait, uh.", "So we should wait."),
        ("Open the the page", "Open the page"),
        ("The the page", "The page"),
        ("I I think it it works", "I think it works"),
        ("I think I think we should wait", "I think we should wait"),
        ("Go to the, the last page", "Go to the last page"),
        ("the the the page", "the page"),
        ("", ""),
        ("Um.", ""),
    ]);
}

#[test]
fn what_is_meant_stays() {
    stays(&[
        "I had had enough",
        "I know that that works",
        "No, no, keep it",
        "Read it step by step by step",
        "Dial five five five",
        "It is 10 10",
        "It is very very slow",
        "Wait. Wait for it",
        "Take them to the ER now",
        "Remove the comma after it",
        "Add a new line at the end",
        "Wait for a longer period before you stop",
        "Read the comma separated list",
        "It ends after the trial period",
        "Remove the question mark",
        "Add a question mark to the title",
        "Is there a question mark?",
        "Can you see that question mark?",
        "Why is that question mark there?",
        "I am not sure about that question mark.",
        "Delete that comma, then run it",
        "What does that comma do?",
        "What happened in that period?",
        "Where is the next question mark?",
        "Put an exclamation mark after it",
        "Add that full stop.",
        "It is written in C plus plus",
    ]);
}

#[test]
fn spoken_punctuation_is_written() {
    becomes(&[
        ("Add a test comma then run it", "Add a test, then run it"),
        ("Add a test, comma, then run it", "Add a test, then run it"),
        (
            "Add a test. Comma. Then run it.",
            "Add a test, then run it.",
        ),
        ("run it period", "run it."),
        (
            "run it period new line tell me when question mark",
            "run it.\nTell me when?",
        ),
        ("run it full stop then wait", "run it. Then wait"),
        (
            "two things colon tests and docs",
            "two things: tests and docs",
        ),
        ("done new paragraph next one", "done\n\nNext one"),
        ("What was that question mark?", "What was that?"),
        ("What was that? Question mark.", "What was that?"),
        (
            "What was that question mark? I missed it.",
            "What was that? I missed it.",
        ),
        ("What was that question mark", "What was that?"),
        ("What comes next question mark?", "What comes next?"),
        (
            "Should I take this one question mark?",
            "Should I take this one?",
        ),
        ("I know that full stop.", "I know that."),
        ("I know that period.", "I know that."),
        (
            "Do the same full stop. Then wait.",
            "Do the same. Then wait.",
        ),
        ("Stop that exclamation mark!", "Stop that!"),
        (
            "If you do that comma, then wait",
            "If you do that, then wait",
        ),
        (
            "If you do that comma then wait",
            "If you do that, then wait",
        ),
        ("Um, open the the page comma now", "Open the page, now"),
    ]);
}

#[test]
fn spoken_quotes_are_written() {
    becomes(&[
        ("Quote unquote art.", "\"art\"."),
        (
            "It is quote-unquote art, they say",
            "It is \"art\", they say",
        ),
        ("his quote, unquote, friend", "his \"friend\""),
        ("The quote on quote expert left", "The \"expert\" left"),
        (
            "He said quote we are done end quote and left",
            "He said \"we are done\" and left",
        ),
        (
            "He said, quote, we are done, unquote.",
            "He said, \"we are done\".",
        ),
        (
            "He said quote. We are done. End quote.",
            "He said \"We are done.\"",
        ),
        (
            "Call it quote is it done question mark end quote",
            "Call it \"is it done?\"",
        ),
        (
            "Name it open quote voice trial close quote comma then stop",
            "Name it \"voice trial\", then stop",
        ),
        ("say quote we wait end quote", "say \"we wait\""),
    ]);
}

#[test]
fn unclear_quotes_and_corrections_stay() {
    stays(&[
        "Quote the title",
        "Send them a quote for the work",
        "Quote the string and unquote the key",
        "Read the quote before the end quote",
        "It says quote unquote",
        "Quote unquote the best",
        "Unquote it",
        "to instill, or scratch that, that we can make sure",
    ]);
}

#[test]
fn a_line_break_is_never_what_is_quoted() {
    becomes(&[(
        "they say quote unquote new line best",
        "they say quote unquote\nBest",
    )]);
}

#[test]
fn er_and_um_stay_in_a_text_in_another_language() {
    for text in [
        "Er kommt um acht Uhr, und er bringt das Buch mit.",
        "Er will das Problem in der App finden.",
        "Er ist da.",
        "Um zehn.",
        "Er is een probleem met de server.",
        "Eu quero abrir um arquivo novo.",
    ] {
        assert_eq!(crate::tidy(text, &crate::Names::default()), text);
    }
    for (said, written) in [
        ("Um, restart pnpm.", "Restart pnpm."),
        ("um hello", "hello"),
        (
            "Um the xylophone in longship and runestone goes to tracker.",
            "The xylophone in longship and runestone goes to tracker.",
        ),
        ("Uh yes.", "Yes."),
    ] {
        assert_eq!(crate::tidy(said, &crate::Names::default()), written);
    }
}
