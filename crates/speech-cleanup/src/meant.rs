//! Rules round a tagger. The tagger says that something goes; the rules say how
//! far, and turn down what nothing bears out. Without a tagger the rules do what
//! they can.
//!
//! They may leave words out, put a later number, name or phrase in the place of
//! an earlier one, move a mark or a capital, and end a sentence. They cannot
//! write a word that was not said.

mod cues;

use floti_speech_text::words::{lead_of, tail_of, word_of};

use crate::tags::{Kind, Tag};

#[cfg(test)]
mod tests;

const SENTENCE_ENDS: [char; 3] = ['.', '?', '!'];
const NUMBERS: &[&str] = &[
    "zero",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
    "million",
];
const ORDINALS: &[&str] = &[
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    "eleventh", "twelfth",
];
/// What may stand at a number's end: "3rd", "5pm", "10k".
const NUMBER_ENDINGS: &[&str] = &["st", "nd", "rd", "th", "%", "am", "pm", "x", "k"];
const NEGATIONS: &[&str] = &[
    "not", "no", "never", "without", "cannot", "nothing", "nobody", "none", "neither", "nor",
];
const PRONOUNS: &[&str] = &[
    "i", "we", "you", "he", "she", "it", "they", "this", "that", "there", "i'm", "i've", "i'll",
    "i'd", "it's", "we're", "we've", "you're", "they're", "that's", "there's", "he's", "she's",
];
const OPENERS: &[&str] = &[
    "so", "well", "okay", "ok", "yeah", "oh", "alright", "um", "uh",
];
const FILLERS: &[&[&str]] = &[
    &["you", "know"],
    &["i", "mean"],
    &["basically"],
    &["like"],
    &["i", "guess"],
    &["sort", "of"],
    &["kind", "of"],
];
/// "Do you know", "as you know".
const BEFORE_NO_FILLER: &[&str] = &[
    "do", "did", "does", "if", "as", "that", "what", "would", "how", "don't", "didn't", "because",
    "by", "should", "can", "let",
];
/// A sentence that begins with "like" and one of these begins with a filler, but
/// for "like I said".
const AFTER_A_LEADING_LIKE: &[&str] = &[
    "i", "we", "you", "they", "he", "she", "it", "just", "when", "if",
];
/// Said twice on purpose.
const MEANT_TWICE: &[&str] = &[
    "had", "very", "really", "no", "yes", "yeah", "so", "many", "much", "far", "long", "bye", "ha",
    "blah", "knock", "well", "now", "there", "never", "again", "way", "plus",
];
/// After "and", "but" and the like, "like" is a filler unless one of these
/// follows.
const AFTER_A_REAL_LIKE: &[&str] = &[
    "it", "this", "that", "these", "those", "the", "to", "them", "a", "an", "him", "her", "me",
    "my", "you", "your", "us", "i", "we", "they", "he", "she", "when", "what", "how",
];
const BEFORE_A_FILLER_LIKE: &[&str] = &["and", "but", "then", "or", "so", "because"];
/// The longest false start without a cue.
const LONGEST_RESTART: usize = 7;
const AUXILIARIES: &[&str] = &[
    "is",
    "are",
    "was",
    "were",
    "do",
    "does",
    "did",
    "can",
    "could",
    "will",
    "would",
    "should",
    "have",
    "has",
    "am",
    "isn't",
    "aren't",
    "wasn't",
    "don't",
    "doesn't",
    "didn't",
    "can't",
    "couldn't",
    "won't",
    "wouldn't",
    "shouldn't",
    "haven't",
    "hasn't",
];
const QUESTION_WORDS: &[&str] = &[
    "what", "who", "whose", "which", "where", "when", "why", "how",
];
const SUBJECTS: &[&str] = &[
    "i", "we", "you", "he", "she", "it", "they", "there", "this", "that", "these", "those", "the",
    "a", "an", "my", "your", "our", "his", "her", "its", "their", "any", "anyone", "anybody",
    "everyone", "all",
];
const LEADS_IN: &[&str] = &[
    "and", "but", "so", "also", "okay", "ok", "yeah", "well", "then", "or",
];

/// What was meant by what was said, which is a text after the rules and the own
/// words of `floti_speech_text`. Whether it is one to clean up is
/// [`is_for_cleanup`](crate::is_for_cleanup)'s to say.
///
/// `tags` has one for each word of `said`, split at white space. Without them,
/// or with another number of them, the rules work alone.
pub fn meant(said: &str, tags: Option<&[Tag]>) -> String {
    let tags = tags.filter(|tags| tags.len() == said.split_whitespace().count());
    let mut rest = tags.unwrap_or_default().iter().copied();
    let lines = said.split('\n').map(|line| {
        let chunks = line
            .split_whitespace()
            .map(|word| Chunk::new(word, rest.next().unwrap_or_default()))
            .collect();
        let chunks = cues::settle(chunks, tags.is_some());
        let chunks = set_marks(drop_small(drop_borne_out(chunks)));
        let words: Vec<&str> = chunks.iter().map(|chunk| chunk.text.as_str()).collect();
        words.join(" ")
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// What stands between two spaces, with what the tagger says of it.
#[derive(Clone)]
struct Chunk {
    text: String,
    /// The word alone. The rules change only capitals and marks, so it stays
    /// true.
    word: String,
    tag: Tag,
}

impl Chunk {
    fn new(text: &str, tag: Tag) -> Self {
        Self {
            text: text.to_owned(),
            word: word_of(text),
            tag,
        }
    }

    /// The marks after the word.
    fn tail(&self) -> &str {
        tail_of(&self.text)
    }

    /// Whether a pause or the end of a sentence comes after it.
    fn pauses(&self) -> bool {
        !self.tail().is_empty()
    }

    fn ends(&self) -> bool {
        self.text
            .trim_end_matches(['"', '\'', ')', '\u{201d}'])
            .ends_with(SENTENCE_ENDS)
    }

    /// Whether the word starts with a capital.
    fn is_capital(&self) -> bool {
        self.text[lead_of(&self.text).len()..].starts_with(char::is_uppercase)
    }

    /// Whether it has the capital of a name.
    fn is_name(&self) -> bool {
        let bare = &self.text[lead_of(&self.text).len()..];
        let bare = &bare[..bare.len() - tail_of(bare).len()];
        self.is_capital()
            && bare != "I"
            && !bare.starts_with("I'")
            && !bare.starts_with("I\u{2019}")
    }

    fn set_tail(&mut self, tail: &str) {
        self.text.truncate(self.text.len() - self.tail().len());
        self.text.push_str(tail);
    }

    fn capitalize(&mut self) {
        if let Some((at, first)) = self.text.char_indices().find(|(_, c)| c.is_alphabetic()) {
            let capital: String = first.to_uppercase().collect();
            self.text.replace_range(at..at + first.len_utf8(), &capital);
        }
    }
}

fn is(list: &[&str], word: &str) -> bool {
    list.contains(&word)
}

fn is_number(word: &str) -> bool {
    let digits = word.strip_prefix('$').unwrap_or(word);
    let ending = digits.trim_start_matches(|c: char| c.is_ascii_digit() || ".,:".contains(c));
    let is_written = digits.starts_with(|c: char| c.is_ascii_digit())
        && (ending.is_empty() || is(NUMBER_ENDINGS, ending));
    is_written || is(NUMBERS, word) || is(ORDINALS, word)
}

fn is_negation(word: &str) -> bool {
    is(NEGATIONS, word) || word.ends_with("n't")
}

/// Two parts with something gone between them: the capital follows the sentence.
fn joined(before: &[Chunk], after: &[Chunk]) -> Vec<Chunk> {
    let mut chunks = [before, after].concat();
    if before.last().is_none_or(Chunk::ends)
        && let Some(first) = chunks.get_mut(before.len())
    {
        first.capitalize();
    }
    chunks
}

/// Words in a row that go as the same kind, back to front.
fn runs(chunks: &[Chunk]) -> Vec<(usize, usize)> {
    let mut end = 0;
    let mut found: Vec<(usize, usize)> = chunks
        .chunk_by(|a, b| a.tag.kind == b.tag.kind)
        .filter_map(|run| {
            let start = end;
            end += run.len();
            (run[0].tag.kind != Kind::Keep).then_some((start, end))
        })
        .collect();
    found.reverse();
    found
}

/// Whether what the tagger would leave out is a lead-in, a filler or a false
/// start.
fn is_borne_out(chunks: &[Chunk], start: usize, end: usize) -> bool {
    let (gone, after) = (&chunks[start..end], &chunks[end..]);
    let (Some(first), Some(last), Some(next)) = (gone.first(), gone.last(), after.first()) else {
        return false;
    };
    if start > 0 && first.ends() {
        return false;
    }
    let words: Vec<&str> = gone.iter().map(|chunk| chunk.word.as_str()).collect();
    let before = start.checked_sub(1).map(|at| &chunks[at]);
    let starts = before.is_none_or(Chunk::ends);
    if words.iter().all(|word| is(OPENERS, word)) {
        return starts || (before.is_some_and(Chunk::pauses) && last.pauses());
    }
    if FILLERS.contains(&words.as_slice()) {
        let is_paused = starts || before.is_some_and(Chunk::pauses) || last.pauses();
        let is_asked = before.is_some_and(|b| !b.pauses() && is(BEFORE_NO_FILLER, &b.word));
        // "Errors, I mean warnings" is a correction that no rule could follow.
        return is_paused && !is_asked && (words != ["i", "mean"] || is(PRONOUNS, &next.word));
    }
    if gone.len() > LONGEST_RESTART || gone.iter().any(Chunk::ends) {
        return false;
    }
    let follows: Vec<&str> = after
        .iter()
        .take(gone.len() + 3)
        .map(|chunk| chunk.word.as_str())
        .collect();
    let lost: Vec<&str> = words
        .iter()
        .copied()
        .filter(|word| !follows.contains(word))
        .collect();
    // The first word of a sentence has its capital without being a name.
    let named = &gone[usize::from(starts)..];
    let is_missed = |word: &&str| {
        is_negation(word)
            || is_number(word)
            || named
                .iter()
                .any(|chunk| chunk.is_name() && chunk.word == *word)
    };
    if lost.iter().any(is_missed) {
        return false;
    }
    if let [word] = words[..] {
        // The same word, or the start of it. "Open, Open beside" names two things.
        return !is(MEANT_TWICE, word)
            && !next.is_name()
            && (word == next.word || (word.chars().count() > 2 && next.word.starts_with(word)));
    }
    words[0] == next.word
        || words
            .iter()
            .take(2)
            .any(|word| follows.iter().take(3).any(|f| f == word) && is(PRONOUNS, word))
        || lost.is_empty()
}

fn drop_borne_out(mut chunks: Vec<Chunk>) -> Vec<Chunk> {
    for (start, end) in runs(&chunks) {
        if is_borne_out(&chunks, start, end) {
            chunks = joined(&chunks[..start], &chunks[end..]);
        }
    }
    chunks
}

/// The "like" of "and like tell me" and ", like,", which no tagger finds, and
/// "it's, it's".
fn drop_small(mut chunks: Vec<Chunk>) -> Vec<Chunk> {
    let mut kept: Vec<Chunk> = Vec::with_capacity(chunks.len());
    for at in 0..chunks.len() {
        let word_at = |at: usize| chunks.get(at).map_or("", |chunk| chunk.word.as_str());
        let (word, after) = (word_at(at), word_at(at + 1));
        let before = kept.last();
        if word == "like"
            && is(AFTER_A_LEADING_LIKE, after)
            && word_at(at + 2) != "said"
            && before.is_none_or(Chunk::ends)
        {
            chunks[at + 1].capitalize();
            continue;
        }
        let chunk = &chunks[at];
        if word == "like"
            && !after.is_empty()
            && let Some(before) = before
        {
            let is_between = before.pauses() && chunk.pauses();
            let joins = !chunk.pauses()
                && !before.pauses()
                && is(BEFORE_A_FILLER_LIKE, &before.word)
                && !is(AFTER_A_REAL_LIKE, after);
            if is_between || joins {
                continue;
            }
        }
        // "It's, it's still slow".
        if word == after && chunk.tail() == "," && is(PRONOUNS, word) {
            if chunk.is_capital() && before.is_none_or(Chunk::ends) {
                chunks[at + 1].capitalize();
            }
            continue;
        }
        kept.push(chunk.clone());
    }
    kept
}

fn is_question(sentence: &[Chunk]) -> bool {
    let mut words = sentence
        .iter()
        .map(|chunk| chunk.word.as_str())
        .skip_while(|word| is(LEADS_IN, word));
    let (Some(first), Some(second), Some(third)) = (words.next(), words.next(), words.next())
    else {
        return false;
    };
    if is(QUESTION_WORDS, first) {
        return is(AUXILIARIES, second) && is(SUBJECTS, third);
    }
    // "Do number one" and "have a look" are none.
    is(AUXILIARIES, first)
        && is(SUBJECTS, second)
        && !(["have", "do", "don't"].contains(&first)
            && !["i", "we", "you", "they", "these", "those"].contains(&second))
}

/// A question mark for a question, and a mark at the end of the text.
fn set_marks(mut chunks: Vec<Chunk>) -> Vec<Chunk> {
    let mut start = 0;
    for at in 0..chunks.len() {
        let is_last = at + 1 == chunks.len();
        let ends = chunks[at].ends();
        if !(ends || is_last) {
            continue;
        }
        let sentence = &chunks[start..=at];
        let (asks, length) = (is_question(sentence), sentence.len());
        let tail = chunks[at].tail();
        if ends && tail == "." && asks {
            chunks[at].set_tail("?");
        } else if is_last && !ends && length > 2 && matches!(tail, "" | ",") {
            chunks[at].set_tail(if asks { "?" } else { "." });
        }
        start = at + 1;
    }
    chunks
}
