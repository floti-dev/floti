use super::*;
use crate::{OwnWord, tidy};

fn own(word: &str, heard: &[&str]) -> OwnWord {
    OwnWord {
        word: word.to_owned(),
        heard: heard.iter().map(|&form| form.to_owned()).collect(),
        what: None,
    }
}

fn own_words() -> Vec<OwnWord> {
    let mut words = vec![own("Floti", &["Floaty", " flow  tea"])];
    words.extend(
        [
            "Trackr",
            "Almanac",
            "Tailscale",
            "Codex",
            "Antigravity",
            "Claude Code",
        ]
        .map(|word| own(word, &[])),
    );
    words
}

/// Texts and what they become with these names.
#[track_caller]
fn becomes(own: &[OwnWord], known: &[&str], texts: &[(&str, &str)]) {
    let known: Vec<String> = known.iter().map(|&name| name.to_owned()).collect();
    let names = Names { own, known: &known };
    for (text, expected) in texts {
        assert_eq!(tidy(text, &names), *expected, "from {text:?}");
    }
}

#[track_caller]
fn stays(own: &[OwnWord], known: &[&str], texts: &[&str]) {
    let texts: Vec<_> = texts.iter().map(|&text| (text, text)).collect();
    becomes(own, known, &texts);
}

#[test]
fn close_spellings_become_the_own_word() {
    becomes(
        &own_words(),
        &[],
        &[
            (
                "Reach it over tail scale, please",
                "Reach it over Tailscale, please",
            ),
            ("Reach it over Tail-Scale.", "Reach it over Tailscale."),
            (
                "agents with anti-gravity, now",
                "agents with Antigravity, now",
            ),
            ("Open floaty", "Open Floti"),
            ("Open Flotie", "Open Floti"),
            ("Open flow tea.", "Open Floti."),
            ("Open flotty's log", "Open Floti's log"),
            ("Open Flotty\u{2019}s log", "Open Floti\u{2019}s log"),
            ("Ask codex", "Ask Codex"),
            ("Ask kodex", "Ask Codex"),
            ("Read the almanack", "Read the Almanac"),
            ("A task in Tracker for it", "A task in Trackr for it"),
            ("ask claude code", "ask Claude Code"),
        ],
    );
}

#[test]
fn ordinary_words_stay() {
    stays(
        &own_words(),
        &[],
        &[
            "The issue tracker is open",
            "Tracker is a normal word here",
            "Track her on it",
            "Let it float",
            "The fleet is flat",
            "The tail, scale it",
            "The codes and decks",
            "An almond",
            "",
        ],
    );
}

#[test]
fn the_words_beside_a_name_stay() {
    becomes(
        &own_words(),
        &[],
        &[
            ("Ask codex a question", "Ask Codex a question"),
            ("I use trackr a lot", "I use Trackr a lot"),
            ("Hi floti", "Hi Floti"),
            ("Ask kodex a question", "Ask Codex a question"),
        ],
    );
}

#[test]
fn a_contraction_is_not_a_name_with_the_same_letters() {
    let own = [own("Shell", &[]), own("McDonald's", &[])];
    becomes(
        &own,
        &[],
        &[
            ("I hope she'll use the shell", "I hope she'll use the Shell"),
            ("Eat at mcdonald's", "Eat at McDonald's"),
            ("Eat at mcdonalds", "Eat at McDonald's"),
        ],
    );
}

#[test]
fn the_punctuation_of_a_name_is_written_once() {
    let own = [own(".env", &[]), own("C++", &["c plus plus"])];
    becomes(
        &own,
        &[],
        &[
            ("Read the .env.", "Read the .env."),
            ("Read (env)", "Read (.env)"),
            ("Learn C, then c plus plus", "Learn C, then C++"),
        ],
    );
}

#[test]
fn names_are_written_after_the_rules_and_over_no_line_break() {
    becomes(
        &own_words(),
        &[],
        &[
            (
                "Um open floaty new line ask quote unquote kodex question mark",
                "Open Floti\nAsk \"Codex\"?",
            ),
            ("it is a tail new line scale it", "it is a tail\nScale it"),
        ],
    );
}

#[test]
fn a_known_name_is_written_right() {
    let known = [
        "Trackr",
        "Tailscale",
        "Codexa",
        "Claude Code",
        "own_words.py",
        "Fix Lunaro sync",
    ];
    becomes(
        &[],
        &known,
        &[
            ("open trackr's page", "open Trackr's page"),
            ("Ask kodexa.", "Ask Codexa."),
            ("ask claude code", "ask Claude Code"),
            ("ask claudecode", "ask Claude Code"),
            ("reach it over Tail Scale", "reach it over Tailscale"),
            ("Own-words.py is open", "own_words.py is open"),
            ("please fix lunaro sync", "please fix Lunaro sync"),
        ],
    );
}

#[test]
fn ordinary_words_that_look_like_a_known_name_stay() {
    let known = [
        "Trackr",
        "Moonbase",
        "Release",
        "Voice Trial",
        "todo",
        "LogIn",
        "Overvu",
        "Lumori",
        "Fix the login page",
        "3.6",
        "lunaro",
        "I",
        "",
        "...",
    ];
    stays(
        &[],
        &known,
        &[
            // With a capital too, unlike for an own word.
            "The Tracker is open",
            "A moon base of it",
            "the release of the voice trial",
            "I have to do it, so log in",
            "Give me an over view",
            // Two letters off is close enough only for an own word.
            "Open Lumary",
            "please fix the login page in 3 6",
            // The capital is the sentence's.
            "Lunaro is open",
        ],
    );
}

#[test]
fn an_own_word_comes_before_a_known_one() {
    let own = [own("trackR", &["tracker"])];
    becomes(
        &own,
        &["Trackr", "Tracker"],
        &[("the trackr and the tracker", "the trackR and the trackR")],
    );
}

#[test]
fn distance_counts_a_swap_once() {
    assert_eq!(distance("codex", "codxe"), 1);
    assert_eq!(distance("trackr", "tracker"), 1);
    assert_eq!(distance("", "abc"), 3);
    assert_eq!(distance("abc", ""), 3);
    assert_eq!(distance("kitten", "sitting"), 3);
}

mod speed {
    use std::time::{Duration, Instant};

    use super::*;

    /// The words of a minute and a half of talking, among the names of a busy
    /// host. A few milliseconds in a release build; this one is not.
    #[test]
    #[ignore = "a speed budget: runs only on request, through `pnpm test:speed`"]
    fn a_long_text_among_many_names_is_tidied_at_once() {
        let known: Vec<String> = (0..500)
            .map(|at| format!("Lunaro{} sync{at}", ["ka", "bex", "dim", "tol"][at % 4]))
            .collect();
        let own = own_words();
        let names = Names {
            own: &own,
            known: &known,
        };
        let text = "um ask kodex about the tail scale of lunarobeks comma then go on ".repeat(16);
        let best = (0..8)
            .map(|_| {
                let start = Instant::now();
                assert!(tidy(&text, &names).contains("Codex"));
                start.elapsed()
            })
            .min()
            .unwrap_or_default();
        println!("{best:?}");
        assert!(best < Duration::from_millis(50), "{best:?}");
    }
}

#[test]
fn a_brought_name_is_written_right_without_being_listed() {
    becomes(
        &[],
        &[],
        &[
            ("Ask kodex about it", "Ask Codex about it"),
            ("Push it to git hub, then", "Push it to GitHub, then"),
            ("Open the vs code window", "Open the VS Code window"),
            ("It runs on llama cpp here", "It runs on llama.cpp here"),
            ("Ask claude code to fix it", "Ask Claude Code to fix it"),
            ("Reach it over tail scale", "Reach it over Tailscale"),
            // One letter off, whatever it sounds like.
            (
                "Reach it over Tailscape today",
                "Reach it over Tailscale today",
            ),
        ],
    );
}

#[test]
fn ordinary_words_stay_among_brought_names() {
    stays(
        &[],
        &[],
        &[
            "Open the door to the cloud",
            "The llama stood in the code of the house",
            "I will float the idea and flow with it",
        ],
    );
}

#[test]
fn the_users_own_word_wins_over_a_brought_one() {
    becomes(
        &[own("Kodix", &[])],
        &[],
        &[("ask kodex today", "ask Kodix today")],
    );
    becomes(
        &[own("GitHUB", &[])],
        &[],
        &[("push to github now", "push to GitHUB now")],
    );
    // What they say is heard for one of theirs is not the brought name.
    becomes(
        &[own("Pagemill", &["open code"])],
        &[],
        &[("start open code now", "start Pagemill now")],
    );
}

#[test]
fn a_text_in_another_language_gets_no_brought_name() {
    stays(
        &[],
        &[],
        &["Das ist heute flott und klappt sonnt wunderbar"],
    );
}

#[test]
fn a_folder_in_small_letters_is_not_made_of_words_said_apart() {
    stays(&[], &["lunaro-sync"], &["The lunaro sync is closed"]);
    becomes(
        &[],
        &["lunaro-sync"],
        &[("Look in lunarosync", "Look in lunaro-sync")],
    );
}

#[test]
fn a_button_word_is_not_a_longer_own_word() {
    stays(
        &[own("Opena", &[])],
        &[],
        &["Press the Oven button and wait"],
    );
    becomes(
        &[own("Tailscale", &[])],
        &[],
        &[("Use Tailscule for it", "Use Tailscale for it")],
    );
}

#[test]
fn a_brought_name_is_not_written_over_another_name() {
    stays(
        &[],
        &[],
        &[
            "We saw Claudia there",
            "We saw Claudio there",
            "Claudia was there too",
            "We saw Clyde there",
            "Ask Heiko about it",
            "Kwan was there too",
            // Two letters off with a capital, whoever it is.
            "We saw Floaty there",
        ],
    );
    becomes(
        &[],
        &[],
        &[
            // One letter off, or all in small letters, is the brought name.
            ("Ask Kodex about it", "Ask Codex about it"),
            ("Ask Cloude about it", "Ask Claude about it"),
            ("we saw floaty there", "we saw Floti there"),
        ],
    );
    // A word of the user's own is met as closely as before.
    becomes(
        &[own("Claude", &[])],
        &[],
        &[("We saw Claudia there", "We saw Claude there")],
    );
}

#[test]
fn a_real_word_is_not_taken_for_a_brought_name() {
    stays(
        &[],
        &[],
        &[
            "two codecs are enough",
            // The capital is the sentence's.
            "Codecs differ a lot",
            "It is an entropic mess",
            "Ask Gemma and Ollie and Sonny and Jiminy",
            "We asked Quin today",
        ],
    );
}

#[test]
fn what_the_model_writes_for_a_brought_name_is_that_name() {
    becomes(
        &[],
        &[],
        &[("We asked Codecs today", "We asked Codex today")],
    );
}
