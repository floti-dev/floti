use super::*;

fn joined(pieces: &[&str]) -> String {
    let mut text = String::new();
    for piece in pieces {
        join(&mut text, piece);
    }
    text
}

#[test]
fn two_sentences_keep_their_stop_and_capital_and_one_space() {
    assert_eq!(joined(&["One. ", " And two."]), "One. And two.");
    assert_eq!(joined(&["Really?", "And you?"]), "Really? And you?");
    assert_eq!(
        joined(&["He said “no.”", "And left."]),
        "He said “no.” And left."
    );
}

#[test]
fn a_sentence_that_goes_on_loses_the_stop_the_cut_gave_it() {
    assert_eq!(
        joined(&["It should keep its width.", "when I close it."]),
        "It should keep its width when I close it."
    );
    assert_eq!(
        joined(&["The first.", ", then the next."]),
        "The first, then the next."
    );
    // Stops that are part of a word, or that somebody meant.
    assert_eq!(joined(&["Tools, e.g.", "a saw."]), "Tools, e.g. a saw.");
    assert_eq!(joined(&["Well...", "maybe."]), "Well... maybe.");
    assert_eq!(joined(&["Really?", "yes."]), "Really? yes.");
}

#[test]
fn a_word_that_goes_on_in_the_middle_of_a_sentence_loses_its_capital() {
    assert_eq!(
        joined(&["With an error,", "The page is empty."]),
        "With an error, the page is empty."
    );
    assert_eq!(joined(&["We stop", "It's late."]), "We stop it's late.");
}

#[test]
fn a_word_that_may_be_a_name_keeps_its_capital() {
    assert_eq!(joined(&["We went to", "Berlin."]), "We went to Berlin.");
    assert_eq!(joined(&["Das", "Kind spielt."]), "Das Kind spielt.");
    assert_eq!(joined(&["Aus der", "Not."]), "Aus der Not.");
    for name in ["Mark", "Will", "May", "Grace", "Rose", "Bill", "Art"] {
        assert_eq!(joined(&["Ask", name]), format!("Ask {name}"));
    }
    assert_eq!(joined(&["Then", "I went."]), "Then I went.");
    assert_eq!(joined(&["Ask", "IT about it."]), "Ask IT about it.");
    assert_eq!(joined(&["I have", "20,000 files."]), "I have 20,000 files.");
}

#[test]
fn a_piece_in_which_nothing_was_said_adds_nothing() {
    assert_eq!(joined(&["", "One.", " ", ".", "Two."]), "One. Two.");
    assert_eq!(joined(&["", "..."]), "");
}
