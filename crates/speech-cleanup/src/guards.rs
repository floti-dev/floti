//! Turns down a text the model wrote anew when it says something else than what
//! was said. Rewording is fine.

use std::collections::HashSet;

use floti_speech_text::words::{ends_sentence, letters_apart, plain_apostrophes, tail_of, word_of};

use crate::numbers::numbers_in;
use crate::prompts::LEAD;

/// What takes something back, for telling which words may be gone.
const TAKING_BACK: &[&[&str]] = &[
    &["scratch", "that"],
    &["strike", "that"],
    &["forget", "that"],
    &["never", "mind"],
    &["nevermind"],
    &["no", "wait"],
    &["wait", "no"],
    &["oh", "wait"],
    &["wait"],
    &["actually", "no"],
    &["no", "actually"],
    &["actually"],
    &["no", "sorry"],
    &["sorry"],
    &["no"],
    &["i", "mean"],
    &["or", "rather"],
    &["rather"],
    &["make", "that"],
    &["correction"],
    &["well", "not"],
];
/// So many words before one of those may belong to what is taken back.
const TAKEN_BACK: usize = 15;
const NEGATIONS: &[&str] = &[
    "not", "no", "never", "without", "cannot", "nothing", "nobody", "none", "neither", "nor",
];

/// What the model wrote, without the signs it likes and nobody dictates.
pub fn plain(written: &str) -> String {
    let written = written.trim();
    let mut rest = written
        .strip_prefix(LEAD.trim_end())
        .unwrap_or(written)
        .trim();
    let mut text = String::with_capacity(rest.len());
    // A dash between words is a comma, and one between numbers stays.
    while let Some(at) = rest.find(['\u{2013}', '\u{2014}']) {
        let dash = rest[at..].chars().next().map_or(0, char::len_utf8);
        let after = rest[at + dash..].trim_start_matches([' ', '\t']);
        if after.starts_with(|c: char| !c.is_numeric()) {
            text.push_str(rest[..at].trim_end_matches([' ', '\t']));
            text.push_str(", ");
            rest = after;
        } else {
            text.push_str(&rest[..at + dash]);
            rest = &rest[at + dash..];
        }
    }
    text.push_str(rest);
    text.replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"")
        .replace('\u{2026}', "...")
}

/// A line of a list without its "1." or "-".
fn without_marker(line: &str) -> &str {
    let line = line.trim_start();
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = if digits.len() < line.len() {
        digits.strip_prefix(['.', ')'])
    } else {
        line.strip_prefix(['-', '*'])
    };
    rest.filter(|rest| rest.starts_with(char::is_whitespace))
        .unwrap_or(line)
}

/// What makes the written text something else than what was said, if anything.
/// A word that was `heard` may have become the own word beside it.
pub fn fault(said: &str, written: &str, heard: &[(String, String)]) -> Option<&'static str> {
    let written: Vec<&str> = written.lines().map(without_marker).collect();
    let written = written.join("\n");
    let before: Vec<String> = said.split_whitespace().map(word_of).collect();
    let mut after: Vec<String> = written.split_whitespace().map(word_of).collect();
    after.retain(|word| !word.is_empty());
    if after.is_empty() {
        return Some("nothing written");
    }
    let taken_back = taken_back(said, &before);
    if after.len() * 4 > before.len() * 5 + 20 {
        return Some("much longer");
    }
    let least = if taken_back.is_empty() { 4 } else { 1 };
    if before.len() > 3 && after.len() * 10 < before.len() * least {
        return Some("much shorter");
    }
    let heard: Vec<&(String, String)> = heard
        .iter()
        .filter(|(heard, _)| before.contains(heard))
        .collect();
    let is_own = |word: &str| heard.iter().any(|(_, own)| own == word);
    let count = |word: &str, list: &[String]| list.iter().filter(|each| *each == word).count();
    for (is_heard, own) in &heard {
        if count(own, &after) > count(own, &before) + count(is_heard, &before) {
            return Some("a name added");
        }
    }
    if after
        .iter()
        .filter(|word| is_own(word) || is_known(word, &before))
        .count()
        * 10
        < after.len() * 6
    {
        return Some("other words");
    }

    let (said_numbers, written_numbers) = (numbers_in(said), numbers_in(&written));
    let is_in = |digits: &str, list: &[crate::numbers::Number]| {
        list.iter().any(|number| number.digits == digits)
    };
    let mut new = written_numbers.iter().filter(|number| number.counts());
    if new.any(|number| !is_in(&number.digits, &said_numbers)) {
        return Some("a number added");
    }
    let mut old = said_numbers.iter().filter(|number| number.counts());
    if old.any(|number| {
        !is_in(&number.digits, &written_numbers) && !taken_back.contains(&number.place)
    }) {
        return Some("a number lost");
    }

    let there = negations(&before);
    let left = negations(&after).len();
    if left > there.len() {
        return Some("a negation added");
    }
    if left < there.iter().filter(|at| !taken_back.contains(at)).count() {
        return Some("a negation lost");
    }

    let is_new = |name: &str| {
        let word = word_of(name);
        !before.contains(&word) && !is_own(&word) && !is_like(name, &before)
    };
    if names(&written).iter().any(|(name, _)| is_new(name)) {
        return Some("a name added");
    }
    let became = |name: &str| {
        let word = word_of(name);
        let mut became = heard.iter().filter(|(heard, _)| *heard == word);
        became.any(|(_, own)| after.contains(own))
    };
    let is_gone =
        |name: &str, at| !taken_back.contains(&at) && !is_like(name, &after) && !became(name);
    if names(said).iter().any(|(name, at)| is_gone(name, *at)) {
        return Some("a name lost");
    }
    None
}

/// Whether the word was said, or another form of it: "tests" for "test".
fn is_known(word: &str, said: &[String]) -> bool {
    let stem = |word: &str| {
        word.char_indices()
            .nth(3)
            .map(|(at, c)| word[..at + c.len_utf8()].to_owned())
    };
    let stem_of_it = stem(word);
    said.iter()
        .any(|each| each == word || (stem_of_it.is_some() && stem(each) == stem_of_it))
}

/// The places of the words that take something back, and of those they may take
/// back. A "no" does so only with a pause after it: "50, no, 15", but not
/// "there is no other".
fn taken_back(said: &str, words: &[String]) -> HashSet<usize> {
    let chunks: Vec<&str> = said.split_whitespace().collect();
    let mut places = HashSet::new();
    for at in 1..words.len() {
        for cue in TAKING_BACK {
            let is_here = words[at..].iter().take(cue.len()).eq(cue.iter());
            if is_here && (*cue != ["no"] || !tail_of(chunks[at]).is_empty()) {
                places.extend(at.saturating_sub(TAKEN_BACK)..at + cue.len());
            }
        }
    }
    places
}

/// Their places. "I don't know" is as often a pause as a statement, so it does
/// not count, and neither does one that is said twice in a row.
fn negations(words: &[String]) -> Vec<usize> {
    let mut found: Vec<usize> = Vec::new();
    for (at, word) in words.iter().enumerate() {
        if !NEGATIONS.contains(&word.as_str()) && !word.ends_with("n't") {
            continue;
        }
        let round = &words[at.saturating_sub(1)..words.len().min(at + 2)];
        let twice = found
            .last()
            .is_some_and(|last| at - last <= 2 && words[*last] == *word);
        if round != ["i", "don't", "know"] && !twice {
            found.push(at);
        }
    }
    found
}

/// Whether the words hold something that sounds or looks like the name.
fn is_like(name: &str, words: &[String]) -> bool {
    let name: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    let most = (name.chars().count() * 2 / 5).max(1);
    (1..=3).any(|size| {
        let mut runs = words.windows(size);
        runs.any(|run| letters_apart(&name, &run.concat()) <= most)
    })
}

/// Words with a capital inside a sentence, with their places.
fn names(text: &str) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    let mut starts = true;
    for (at, chunk) in text.split_whitespace().enumerate() {
        let chunk = plain_apostrophes(chunk);
        let word = chunk.trim_matches(|c| ".,?!:;()[]\"'".contains(c));
        let word = word.strip_suffix("'s").unwrap_or(word);
        let mut letters = word.chars();
        let is_capital = letters.next().is_some_and(char::is_uppercase);
        let is_i = word == "I" || word.starts_with("I'");
        // A sentence starts with a capital, but not with several.
        let only_starts = starts && !letters.any(char::is_uppercase);
        if is_capital && !is_i && !only_starts {
            found.push((word.to_owned(), at));
        }
        starts = ends_sentence(&chunk) || chunk.ends_with(':') || matches!(&*chunk, "-" | "*");
    }
    found
}

#[cfg(test)]
mod tests;
