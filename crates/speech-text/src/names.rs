//! Writes the user's names right in a finished text, and leaves ordinary words
//! alone.
//!
//! A name is found by its letters ("tail scale" is "Tailscale"), by what the
//! user says is heard for it, or by a spelling that is close and sounds the
//! same ("kodex" is "Codex"). The names Floti brings along ([`BROUGHT`]) are
//! met as the user's are, after them and only in a text that reads as English.
//! One of them is also not written for another's name: not two letters off
//! where the word has the capital of a name, and never for [`OTHER_WORDS`] or
//! [`OTHER_NAMES`].
//!
//! A name Floti only knows, from the host's projects and sessions, has to be met
//! more closely:
//!
//! - One made of ordinary words ("Release", "Voice trial") is never written:
//!   the words mean themselves far more often. Of a title, only the names in
//!   it are taken: "Trackr" of "Fix Trackr sync".
//! - A close spelling is one letter off, or two in a long word, of a single
//!   word of five letters or more that is not ordinary, capital or not.
//! - Ordinary words that make it up by accident stay ("over view"), unless the
//!   model wrote each with a capital inside a sentence ("Tail Scale").
//! - A folder's name in small letters with "-" or "_" is not made of words
//!   said apart.

use std::collections::HashMap;

use crate::Names;
use crate::brought::{BROUGHT, HEARD_WITH_A_CAPITAL, OTHER_NAMES, OTHER_WORDS};
use crate::chunk::{Chunk, is_punctuation, is_small, lead_of, starts_sentence, tail_of, word_of};
use crate::ordinary::is_ordinary;

#[cfg(test)]
mod tests;

/// How many words of a text a name may be heard as.
const LONGEST_PHRASE: usize = 4;
/// A shorter word is too easily close to another one.
const SHORTEST_GUESS: usize = 4;
const SHORTEST_KNOWN_GUESS: usize = 5;
/// A shorter text says too little of its language.
const FEWEST_TO_TELL: usize = 4;

/// The chunks as a text, with the names in it written right.
pub fn write(chunks: &[Chunk], names: &Names) -> String {
    let index = Index::new(names, reads_as_english(chunks));
    let mut text = String::new();
    let mut at = 0;
    while at < chunks.len() {
        if chunks[at].is_line_break() {
            text.push_str(&chunks[at].text);
            at += 1;
            continue;
        }
        if !(text.is_empty() || text.ends_with('\n')) {
            text.push(' ');
        }
        let starts = starts_sentence(chunks, at);
        let longest = index.longest.min(chunks.len() - at);
        let found = (1..=longest).rev().find_map(|length| {
            let said = &chunks[at..at + length];
            Some((said, index.find(said, starts)?))
        });
        if let Some((said, found)) = found {
            found.push_to(&mut text, said);
            at += said.len();
        } else {
            text.push_str(&chunks[at].text);
            at += 1;
        }
    }
    text.truncate(text.trim_end().len());
    text
}

/// Whether at least half of the words are ordinary English ones, or there are
/// too few to tell. Half, as names are no ordinary words.
fn reads_as_english(chunks: &[Chunk]) -> bool {
    let (mut all, mut english) = (0, 0);
    for chunk in chunks {
        if chunk.word.contains(char::is_alphabetic) {
            all += 1;
            english += usize::from(is_ordinary(&chunk.word));
        }
    }
    all < FEWEST_TO_TELL || english * 2 >= all
}

/// Where a name comes from, which says how closely it has to be met.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// A word the user listed.
    Own,
    /// One of [`BROUGHT`].
    Brought,
    /// A name on the host.
    Known,
}

struct Name<'a> {
    written: &'a str,
    letters: String,
    source: Source,
}

struct Index<'a> {
    names: Vec<Name<'a>>,
    /// Places in `names`, by the letters of the name.
    by_letters: HashMap<String, usize>,
    /// By the words the user says are heard, with one space between two.
    by_heard: HashMap<String, usize>,
    by_sound: HashMap<String, Vec<usize>>,
    /// The most words any of them can be found in.
    longest: usize,
}

/// A name found in a text.
struct Found<'a> {
    name: &'a str,
    /// Whether the chunks end in 's, which is not the name's.
    has_ending: bool,
}

impl<'a> Index<'a> {
    fn new(names: &Names<'a>, with_brought: bool) -> Self {
        let brought: &[&str] = if with_brought { BROUGHT } else { &[] };
        let mut index = Self {
            names: Vec::with_capacity(names.own.len() + brought.len() + names.known.len()),
            by_letters: HashMap::new(),
            by_heard: HashMap::new(),
            by_sound: HashMap::new(),
            longest: 0,
        };
        for own in names.own {
            let Some(place) = index.add(own.word.trim(), Source::Own) else {
                continue;
            };
            for heard in &own.heard {
                let words: Vec<String> = heard.split_whitespace().map(word_of).collect();
                if words.iter().any(|word| !word.is_empty()) {
                    index.longest = index.longest.max(words.len());
                    index.by_heard.entry(words.join(" ")).or_insert(place);
                }
            }
        }
        for &name in brought {
            index.add(name, Source::Brought);
        }
        for known in names.known {
            for name in names_in(known) {
                index.add(name, Source::Known);
            }
        }
        index
    }

    /// Adds a name, or answers the one with the same letters that came first.
    fn add(&mut self, written: &'a str, source: Source) -> Option<usize> {
        let letters = letters_of(written);
        if !letters.contains(char::is_alphanumeric) {
            return None;
        }
        if let Some(&place) = self.by_letters.get(&letters) {
            return Some(place);
        }
        let place = self.names.len();
        self.longest = self
            .longest
            .max(LONGEST_PHRASE)
            .max(written.split_whitespace().count());
        self.by_letters.insert(letters.clone(), place);
        self.by_sound
            .entry(sound_of(&letters))
            .or_default()
            .push(place);
        self.names.push(Name {
            written,
            letters,
            source,
        });
        Some(place)
    }

    /// The name these chunks are, all of them together.
    fn find(&self, said: &[Chunk], starts_sentence: bool) -> Option<Found<'a>> {
        let (first, last) = (said.first()?, said.last()?);
        // A name goes over no punctuation.
        let is_one_piece = said.iter().all(|chunk| !chunk.word.is_empty())
            && said[..said.len() - 1].iter().all(|c| c.tail().is_empty())
            && said[1..].iter().all(|c| lead_of(&c.text).is_empty());
        if !is_one_piece {
            return None;
        }
        let mut words: Vec<&str> = said.iter().map(|chunk| chunk.word.as_str()).collect();
        // "McDonald's" may be the name, and "Floti's" is one with an ending.
        if let Some(place) = self.spelled(said, &words, starts_sentence) {
            return Some(self.found(place, false));
        }
        let bare = last.word.strip_suffix("'s");
        let has_ending = bare.is_some();
        if let Some(bare) = bare {
            words[said.len() - 1] = bare;
        }
        let place = has_ending
            .then(|| self.spelled(said, &words, starts_sentence))
            .flatten()
            .or_else(|| self.by_heard.get(&words.join(" ")).copied())
            .or_else(|| {
                let is_name = said.len() == 1 && !starts_sentence && first.is_capital();
                self.closest(&words, &joined(&words), first.is_capital(), is_name)
            })?;
        Some(self.found(place, has_ending))
    }

    /// The name with exactly the letters of these words, where it is meant.
    fn spelled(&self, said: &[Chunk], words: &[&str], starts_sentence: bool) -> Option<usize> {
        let place = *self.by_letters.get(&joined(words))?;
        // What the user says is heard for one of theirs is not a brought name.
        let is_theirs = self.names[place].source == Source::Brought
            && self.by_heard.contains_key(&words.join(" "));
        (!is_theirs && self.is_met(place, said, words, starts_sentence)).then_some(place)
    }

    fn found(&self, place: usize, has_ending: bool) -> Found<'a> {
        Found {
            name: self.names[place].written,
            has_ending,
        }
    }

    /// Whether the name with exactly the letters said is meant.
    fn is_met(&self, place: usize, said: &[Chunk], words: &[&str], starts_sentence: bool) -> bool {
        let name = &self.names[place];
        if name.source != Source::Known {
            return true;
        }
        let written = || name.written.split_whitespace();
        if said.len() <= written().count() {
            // A name in small letters leaves a sentence its capital.
            return name.written.contains(char::is_uppercase)
                || !written().map(word_of).eq(words.iter().copied());
        }
        // Said in more pieces than it has.
        if name.written.contains(['-', '_']) && !name.written.contains(char::is_uppercase) {
            // The name of a folder. "The paint shop app" is what it is about.
            return false;
        }
        let all = |is: fn(&Chunk) -> bool| said.iter().all(is);
        all(|chunk| !is_small(&chunk.word))
            && (!all(|chunk| is_ordinary(&chunk.word))
                || (!starts_sentence && all(Chunk::is_capital)))
    }

    /// The name closest to what was said, among those that sound like it.
    /// `is_name` says that the model took the word for a name.
    fn closest(
        &self,
        words: &[&str],
        letters: &str,
        is_capital: bool,
        is_name: bool,
    ) -> Option<usize> {
        let length = letters.chars().count();
        if words.len() > LONGEST_PHRASE
            || length < SHORTEST_GUESS
            || !letters.chars().all(char::is_alphabetic)
        {
            return None;
        }
        let is_plain = words.iter().all(|word| is_ordinary(word));
        if is_plain && !is_name {
            return None;
        }
        let is_another = is_another(words, is_capital);
        let sounds_same = self
            .by_sound
            .get(&sound_of(letters))
            .into_iter()
            .flatten()
            .filter_map(|&place| {
                let name = &self.names[place];
                let is_brought = name.source == Source::Brought;
                let is_heard = is_name && HEARD_WITH_A_CAPITAL.contains(&(words[0], name.written));
                if is_brought && is_another && !is_heard {
                    return None;
                }
                let own_length = name.letters.chars().count();
                let allowed = if name.source != Source::Known {
                    match own_length {
                        ..SHORTEST_GUESS => return None,
                        // The "Open" of a button is not "OpenAI".
                        _ if is_plain => 1,
                        SHORTEST_GUESS..=8 => 2,
                        _ => 3,
                    }
                } else if is_plain
                    || words.len() > 1
                    || length.min(own_length) < SHORTEST_KNOWN_GUESS
                {
                    return None;
                } else if own_length <= 8 {
                    1
                } else {
                    2
                };
                // The lengths alone say so of most.
                if length.abs_diff(own_length) > allowed {
                    return None;
                }
                let off = distance(letters, &name.letters);
                // Further off, a word with the capital of a name is another's.
                if is_brought && is_name && off > 1 && !is_heard {
                    return None;
                }
                // A brought name comes after every other one.
                ((1..=allowed).contains(&off) && !is_closer_without_an_end(words, name, off))
                    .then_some((is_brought, off, place))
            })
            .min()
            .map(|(_, _, place)| place);
        sounds_same.or_else(|| self.one_letter_off(words, letters, is_plain, is_another))
    }

    /// The listed or brought word one letter off a single word that is no word
    /// at all, whatever it sounds like: "Tailscape" for "Tailscale".
    fn one_letter_off(
        &self,
        words: &[&str],
        letters: &str,
        is_plain: bool,
        is_another: bool,
    ) -> Option<usize> {
        let long_enough = |letters: &str| letters.chars().count() >= SHORTEST_KNOWN_GUESS;
        if is_plain || words.len() > 1 || !long_enough(letters) {
            return None;
        }
        [Source::Own, Source::Brought]
            .into_iter()
            .filter(|&source| !(source == Source::Brought && is_another))
            .find_map(|source| {
                let mut near = self.names.iter().enumerate().filter(|(_, name)| {
                    name.source == source
                        && long_enough(&name.letters)
                        && distance(letters, &name.letters) == 1
                });
                let (place, _) = near.next()?;
                // Two that are as near say nothing.
                Some(near.next().is_none().then_some(place))
            })
            .flatten()
    }
}

impl Found<'_> {
    /// Writes the name with the punctuation and the ending of what was said.
    fn push_to(&self, text: &mut String, said: &[Chunk]) {
        let (Some(first), Some(last)) = (said.first(), said.last()) else {
            return;
        };
        // Of ".env" the point is the name's.
        let lead = lead_of(&first.text);
        text.push_str(lead.strip_suffix(lead_of(self.name)).unwrap_or(lead));
        text.push_str(self.name);
        let tail = last.tail();
        if self.has_ending {
            let word = &last.text[..last.text.len() - tail.len()];
            let ending = word.char_indices().rev().nth(1).map_or(0, |(at, _)| at);
            text.push_str(&word[ending..]);
        }
        text.push_str(tail.strip_prefix(tail_of(self.name)).unwrap_or(tail));
    }
}

/// Whether the one word said is another than any brought name.
fn is_another(words: &[&str], is_capital: bool) -> bool {
    let [word] = words else {
        return false;
    };
    OTHER_WORDS.contains(word) || (is_capital && OTHER_NAMES.contains(word))
}

/// The names worth looking for in one that Floti knows.
fn names_in(known: &str) -> Vec<&str> {
    let known = known.trim();
    let words: Vec<&str> = known.split_whitespace().collect();
    let is_plain = |word: &str| is_ordinary(&word_of(word));
    if words.iter().all(|word| is_plain(word)) {
        return Vec::new();
    }
    let is_title = words.len() > LONGEST_PHRASE
        || words
            .iter()
            .skip(1)
            .any(|word| is_plain(word) && word.starts_with(char::is_lowercase));
    if !is_title {
        return if known.chars().nth(1).is_some() {
            vec![known]
        } else {
            Vec::new()
        };
    }
    words
        .into_iter()
        .map(|word| word.trim_matches(is_punctuation))
        .filter(|word| {
            word.chars().nth(1).is_some() && word.contains(char::is_uppercase) && !is_plain(word)
        })
        .collect()
}

/// Whether the same name is met as well without the first or the last word:
/// "codex a" is "codex" and an "a" that has to stay.
fn is_closer_without_an_end(words: &[&str], name: &Name, off: usize) -> bool {
    words.len() > 1
        && [&words[1..], &words[..words.len() - 1]]
            .into_iter()
            .any(|fewer| distance(&joined(fewer), &name.letters) <= off)
}

fn joined(words: &[&str]) -> String {
    words.iter().flat_map(|word| letters(word)).collect()
}

/// What a name is compared by, in lower case: "Tail-Scale" and "tailscale" are
/// the same, "she'll" and "shell" or "C++" and "C" are not.
fn letters_of(text: &str) -> String {
    letters(&word_of(text)).collect()
}

fn letters(word: &str) -> impl Iterator<Item = char> {
    word.chars()
        .filter(|&c| c.is_alphanumeric() || matches!(c, '\'' | '+' | '#'))
}

/// How many letters to add, drop, change or swap to get from one to the other.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut before_that = vec![0; b.len() + 1];
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut row = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        row[0] = i;
        for j in 1..=b.len() {
            let mut cost = (row[j - 1] + 1)
                .min(previous[j] + 1)
                .min(previous[j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cost = cost.min(before_that[j - 2] + 1);
            }
            row[j] = cost;
        }
        // The oldest row is written over next.
        std::mem::swap(&mut before_that, &mut previous);
        std::mem::swap(&mut previous, &mut row);
    }
    previous[b.len()]
}

/// The consonants as they sound, after an "a" for any vowel the word starts
/// with.
fn sound_of(letters: &str) -> String {
    const SOUNDS: [(&str, &str); 12] = [
        ("ph", "f"),
        ("ck", "k"),
        ("qu", "k"),
        ("x", "ks"),
        ("ce", "s"),
        ("ci", "s"),
        ("cy", "s"),
        ("c", "k"),
        ("q", "k"),
        ("z", "s"),
        ("dg", "j"),
        ("gh", "g"),
    ];
    let mut spelled = letters.replace('\'', "");
    for (from, to) in SOUNDS {
        if spelled.contains(from) {
            spelled = spelled.replace(from, to);
        }
    }
    let mut sound = String::with_capacity(spelled.len());
    if spelled.starts_with(['a', 'e', 'i', 'o', 'u', 'y']) {
        sound.push('a');
    }
    for char in spelled.chars() {
        if !matches!(char, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'h' | 'w') && !sound.ends_with(char)
        {
            sound.push(char);
        }
    }
    sound
}
