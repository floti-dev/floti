//! The rules that clean a text: fillers, words said twice, spoken punctuation
//! and quotes.

use std::mem::take;

use crate::chunk::{
    Chunk, SENTENCE_END, is_dash, is_punctuation, is_quote, is_small, starts_sentence,
};
use crate::words::{FEWEST_WORDS, english_of};

#[cfg(test)]
mod tests;

/// "er" and "um" are words in German and others, so these go only from a text
/// that [`is_foreign`] does not say so of.
const FILLERS: &[&str] = &[
    "um", "umm", "ummm", "uh", "uhh", "uhm", "erm", "er", "hmm", "hm",
];

/// Everyday words that the languages with an "er" or "um" of their own lack.
const ONLY_ENGLISH: &[&str] = &[
    "the", "and", "it", "you", "this", "that", "with", "to", "my",
];

/// Words that are often meant when they are said twice.
const MEANT_TWICE: &[&str] = &[
    "had", "that", "very", "really", "no", "yes", "yeah", "so", "many", "much", "far", "long",
    "bye", "ha", "blah", "knock", "well", "now", "there", "never", "again", "way", "plus",
];

const NUMBER_WORDS: &[&str] = &[
    "zero", "oh", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty",
    "ninety", "hundred", "thousand",
];

/// After one of these, "comma" or "new line" is the thing itself: "remove the
/// comma".
const BEFORE_A_THING: &[&str] = &[
    "a", "an", "the", "this", "that", "these", "each", "every", "any", "another", "no", "one",
    "first", "second", "last", "next", "extra", "missing", "trailing", "leading", "single",
    "double", "word", "of", "per", "with", "without", "add", "insert", "remove", "by", "or", "my",
    "your", "our", "its", "same", "whole",
];

/// Those of them that also end a sentence: "What was that question mark?"
const ENDS_A_SENTENCE: &[&str] = &[
    "that", "this", "these", "one", "same", "next", "last", "first", "second", "by", "with",
];

const ARTICLES: &[&str] = &[
    "a", "an", "the", "my", "your", "our", "its", "each", "every",
];

/// With one of these just before it, a mark is what the sentence is about:
/// "delete that comma".
const TALKS_ABOUT_IT: &[&str] = &[
    "add", "insert", "remove", "delete", "drop", "erase", "put", "type", "write", "use", "need",
    "needs", "want", "change", "replace", "fix", "move", "keep", "skip", "miss", "missing", "see",
    "look", "find", "read", "like", "hate", "love", "remember", "have", "has", "mean", "means",
];

/// "during that period" is a time.
const BEFORE_A_TIME: &[&str] = &[
    "in", "during", "for", "over", "after", "before", "of", "within", "at", "since", "until",
    "from", "through",
];

const QUESTION_WORDS: &[&str] = &[
    "what", "who", "whose", "which", "where", "when", "why", "how", "is", "are", "was", "were",
    "do", "does", "did", "can", "could", "will", "would", "should", "have", "has",
];

/// What goes on after a comma.
const GOES_ON: &[&str] = &["then", "and", "but", "so", "because"];

/// "a trial period", "the grace period": never the end of a sentence.
const BEFORE_PERIOD: &[&str] = &[
    "trial",
    "time",
    "grace",
    "notice",
    "billing",
    "test",
    "waiting",
    "longer",
    "long",
    "short",
    "shorter",
    "pay",
    "retention",
    "cooldown",
    "timeout",
    "lunch",
    "certain",
    "brief",
];

/// "comma separated", "period of time".
const AFTER_A_THING: &[&str] = &[
    "separated",
    "delimited",
    "of",
    "key",
    "character",
    "between",
    "after",
    "before",
];

/// "quote on quote" is how models write "quote unquote".
const QUOTE_UNQUOTE: &[&[&str]] = &[
    &["quote-unquote"],
    &["quote", "unquote"],
    &["quote", "on", "quote"],
];
const QUOTE_OPENS: &[&[&str]] = &[&["quote"], &["open", "quote"]];
const QUOTE_ENDS: &[&[&str]] = &[
    &["unquote"],
    &["endquote"],
    &["end-quote"],
    &["end", "quote"],
    &["close", "quote"],
];
/// How many words a quote may have before one that ends it.
const LONGEST_QUOTE: usize = 20;

/// "unquote the key" is something to do, not the end of a quote.
const AFTER_A_VERB: &[&str] = &[
    "a", "an", "the", "it", "this", "that", "these", "those", "them", "all", "each", "every", "my",
    "your", "our",
];

/// The text's chunks after all rules.
pub fn clean(text: &str) -> Vec<Chunk> {
    let chunks: Vec<Chunk> = text.split_whitespace().map(Chunk::new).collect();
    let chunks = if is_foreign(&chunks) {
        chunks
    } else {
        drop_fillers(chunks)
    };
    write_quotes(write_marks(drop_repeats(chunks)))
}

/// Whether a text is clearly in another language than English, fillers aside. The
/// words that are not English may be names, and some of another language look
/// English, so where it is close one of [`ONLY_ENGLISH`] tells. A short text
/// with as many of each is taken for English.
fn is_foreign(chunks: &[Chunk]) -> bool {
    let words = || {
        let words = chunks.iter().map(|chunk| chunk.word.as_str());
        words.filter(|word| !FILLERS.contains(word))
    };
    let (english, all) = english_of(words());
    if all < FEWEST_WORDS {
        english * 2 < all
    } else if words().any(|word| ONLY_ENGLISH.contains(&word)) {
        english * 2 <= all
    } else {
        english * 3 <= all * 2
    }
}

fn drop_fillers(chunks: Vec<Chunk>) -> Vec<Chunk> {
    let mut kept: Vec<Chunk> = Vec::with_capacity(chunks.len());
    let mut starts = true;
    // A dropped filler had the sentence's capital.
    let mut capital = false;
    for mut chunk in chunks {
        let starts_here = starts;
        starts = chunk.ends_sentence();
        let after_number = kept
            .last()
            .is_some_and(|last| last.word.ends_with(char::is_numeric));
        if !FILLERS.contains(&chunk.word.as_str()) || is_spelled_out(&chunk) || after_number {
            if take(&mut capital) {
                chunk.capitalize();
            }
            kept.push(chunk);
            continue;
        }
        capital |= starts_here && chunk.is_capital();
        // The sentence may end with the filler: "we should wait, uh."
        if let (Some(last), marks) = (kept.last_mut(), chunk.tail())
            && let (Some(first_mark), Some(last_mark)) =
                (marks.chars().next(), marks.chars().last())
        {
            if SENTENCE_END.contains(&last_mark) && !last.text.ends_with(SENTENCE_END) {
                end_with(&mut last.text, &[','], last_mark);
            } else if first_mark == ',' {
                last.text.truncate(last.text.trim_end_matches(',').len());
            }
        }
    }
    kept
}

/// "ER" and "UM" in capitals are names.
fn is_spelled_out(chunk: &Chunk) -> bool {
    chunk.text.contains(char::is_uppercase) && !chunk.text.contains(char::is_lowercase)
}

/// Puts a mark at the end, in place of the given ones there.
fn end_with(text: &mut String, instead_of: &[char], mark: char) {
    text.truncate(text.trim_end_matches(instead_of).len());
    text.push(mark);
}

fn drop_repeats(mut chunks: Vec<Chunk>) -> Vec<Chunk> {
    let mut at = 0;
    while at < chunks.len() {
        let Some(length) = (1..=3).rev().find(|&length| is_repeat(&chunks, at, length)) else {
            at += 1;
            continue;
        };
        if starts_sentence(&chunks, at) && chunks[at].is_capital() {
            chunks[at + length].capitalize();
        }
        chunks.drain(at..at + length);
    }
    chunks
}

/// Whether the `length` words from here are said again right after, by mistake.
fn is_repeat(chunks: &[Chunk], at: usize, length: usize) -> bool {
    let after = at + 2 * length;
    if after > chunks.len() {
        return false;
    }
    let (first, second) = chunks[at..after].split_at(length);
    let is_same = first.iter().zip(second).all(|(a, b)| a.word == b.word);
    if !is_same
        || first.iter().any(|chunk| {
            chunk.word.is_empty()
                || NUMBER_WORDS.contains(&chunk.word.as_str())
                || chunk.word.contains(char::is_numeric)
        })
        || first[..length - 1]
            .iter()
            .any(|chunk| !chunk.tail().is_empty())
    {
        return false;
    }
    let between = first[length - 1].tail();
    let pause = between.trim_matches(|c| c == ',' || c == '\u{2026}' || is_dash(c));
    if !matches!(pause, "" | "...") {
        return false;
    }
    let (first_word, last_word) = (&first[0].word, &first[length - 1].word);
    if length == 1 {
        return !MEANT_TWICE.contains(&first_word.as_str())
            && (between.is_empty() || is_small(first_word));
    }
    // "step by step by step" is not "step by" said twice.
    let goes_on = chunks
        .get(after)
        .is_some_and(|next| next.word == *first_word);
    let went_on = at > 0 && chunks[at - 1].word == *last_word;
    !(goes_on || went_on)
}

/// What is written for something said.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Sign(char),
    Break(&'static str),
}

impl Mark {
    /// The mark these words say.
    fn said_by(said: &[Chunk]) -> Option<Self> {
        let sign = match said {
            [one] => match one.word.as_str() {
                "comma" => ',',
                "period" => '.',
                "colon" => ':',
                "semicolon" => ';',
                "newline" => return Some(Self::Break("\n")),
                _ => return None,
            },
            [one, two] if one.tail().is_empty() => match (one.word.as_str(), two.word.as_str()) {
                ("full", "stop") => '.',
                ("question", "mark") => '?',
                ("exclamation", "mark" | "point") => '!',
                ("semi", "colon") => ';',
                ("new", "line") => return Some(Self::Break("\n")),
                ("new", "paragraph") => return Some(Self::Break("\n\n")),
                _ => return None,
            },
            _ => return None,
        };
        Some(Self::Sign(sign))
    }

    fn ends_sentence(self) -> bool {
        matches!(self, Self::Sign(sign) if SENTENCE_END.contains(&sign))
    }
}

fn write_marks(mut chunks: Vec<Chunk>) -> Vec<Chunk> {
    let mut written: Vec<Chunk> = Vec::with_capacity(chunks.len());
    let mut at = 0;
    // What the next word starts with, after a mark.
    let (mut capital, mut lower) = (false, false);
    while at < chunks.len() {
        if let Some((length, mark)) = spoken_mark(&chunks[at..], &written) {
            let model_ended = chunks[at + length - 1].tail().ends_with(SENTENCE_END);
            match mark {
                Mark::Break(text) => written.push(Chunk::line_break(text)),
                Mark::Sign(sign) => {
                    if let Some(last) = written.last_mut() {
                        end_with(&mut last.text, &['.', ',', '?', '!', ':', ';'], sign);
                    }
                }
            }
            capital = matches!(mark, Mark::Break(_)) || mark.ends_sentence();
            lower = mark == Mark::Sign(',') && model_ended;
            at += length;
            continue;
        }
        let mut chunk = take_chunk(&mut chunks[at]);
        if capital {
            chunk.capitalize();
        } else if lower && is_small(&chunk.word) && chunk.word != "i" {
            chunk.text = chunk.text.to_lowercase();
        }
        (capital, lower) = (false, false);
        written.push(chunk);
        at += 1;
    }
    written
}

fn take_chunk(chunk: &mut Chunk) -> Chunk {
    Chunk {
        text: take(&mut chunk.text),
        word: take(&mut chunk.word),
    }
}

/// How many of the coming chunks are a spoken mark, and the mark.
fn spoken_mark(coming: &[Chunk], written: &[Chunk]) -> Option<(usize, Mark)> {
    let before = written.last().filter(|last| !last.is_line_break())?;
    let (length, mark) = [2, 1]
        .into_iter()
        .find_map(|length| Some((length, Mark::said_by(coming.get(..length)?)?)))?;
    let (said, rest) = coming.split_at(length);
    let following = rest.first();
    let after = said[length - 1].tail();

    // Punctuation before it means that the model heard a pause: then it is a
    // mark, whatever the words before it.
    let is_paused = !before.tail().is_empty();
    if !is_paused {
        let is_a_time = said[0].word == "period" && BEFORE_PERIOD.contains(&before.word.as_str());
        if is_a_time || is_talked_about(written, said, mark, following) {
            return None;
        }
    }
    let is_a_thing = after.is_empty()
        && following.is_some_and(|next| AFTER_A_THING.contains(&next.word.as_str()));
    (!is_a_thing).then_some((length, mark))
}

/// Whether the sentence is about the mark, by the words before it.
fn is_talked_about(
    written: &[Chunk],
    said: &[Chunk],
    mark: Mark,
    following: Option<&Chunk>,
) -> bool {
    let at = written.len() - 1;
    let previous = written[at].word.as_str();
    if !BEFORE_A_THING.contains(&previous) {
        return false;
    }
    if !ENDS_A_SENTENCE.contains(&previous) {
        return true;
    }

    // "What was that question mark?" against "Why is that question mark
    // there?": it is a mark only where the sentence, or for a comma the
    // clause, ends with it.
    let after = said[said.len() - 1].tail();
    let ends = if mark == Mark::Sign(',') {
        !after.is_empty() || following.is_some_and(|next| GOES_ON.contains(&next.word.as_str()))
    } else {
        mark.ends_sentence() && (following.is_none() || after.ends_with(SENTENCE_END))
    };
    if !ends {
        return true;
    }

    let start = (0..=at)
        .rev()
        .find(|&start| starts_sentence(written, start))
        .unwrap_or(0);
    let earlier = &written[start..at];
    let just_before = earlier.last().map_or("", |chunk| chunk.word.as_str());
    let first = written[start].word.as_str();
    earlier
        .iter()
        .rev()
        .take(4)
        .any(|chunk| TALKS_ABOUT_IT.contains(&chunk.word.as_str()))
        || (ARTICLES.contains(&just_before) && previous != "same")
        || (said[0].word == "period" && BEFORE_A_TIME.contains(&just_before))
        || (mark == Mark::Sign('?') && !after.contains('?') && !QUESTION_WORDS.contains(&first))
}

/// How many of the coming chunks are one of the phrases, 0 when none is.
fn says(coming: &[Chunk], phrases: &[&[&str]]) -> usize {
    phrases
        .iter()
        .map(|phrase| phrase.len())
        .zip(phrases)
        .find(|&(length, phrase)| {
            coming.get(..length).is_some_and(|said| {
                said.iter().map(|chunk| chunk.word.as_str()).eq(phrase.iter().copied())
                    // A sentence that ends inside the phrase makes it two things.
                    && !said[..length - 1]
                        .iter()
                        .any(|chunk| chunk.tail().ends_with(SENTENCE_END))
            })
        })
        .map_or(0, |(length, _)| length)
}

/// Where a quote that starts here ends, and how many chunks say so.
fn quote_end(coming: &[Chunk]) -> Option<(usize, usize)> {
    for at in 0..coming.len().min(LONGEST_QUOTE + 1) {
        let length = says(&coming[at..], QUOTE_ENDS);
        if length > 0 {
            let is_verb = coming[at + length - 1].tail().is_empty()
                && coming
                    .get(at + length)
                    .is_some_and(|next| AFTER_A_VERB.contains(&next.word.as_str()));
            return (at > 0 && !is_verb).then_some((at, length));
        }
        if coming[at].is_line_break() || says(&coming[at..], QUOTE_OPENS) > 0 {
            return None;
        }
    }
    None
}

fn write_quotes(mut chunks: Vec<Chunk>) -> Vec<Chunk> {
    let mut written: Vec<Chunk> = Vec::with_capacity(chunks.len());
    let mut at = 0;
    while at < chunks.len() {
        let both = says(&chunks[at..], QUOTE_UNQUOTE);
        if both > 0 {
            let is_ended = chunks[at + both - 1].tail().ends_with(SENTENCE_END);
            if let Some(quoted) = chunks.get_mut(at + both)
                && !(is_ended || quoted.word.is_empty() || is_small(&quoted.word))
            {
                let mut quoted = take_chunk(quoted);
                quoted.text = in_quotes(&quoted.text);
                written.push(quoted);
                at += both + 1;
                continue;
            }
        }

        let opens = if both > 0 {
            0
        } else {
            says(&chunks[at..], QUOTE_OPENS)
        };
        let is_a_thing = written.last().is_some_and(|last| {
            last.tail().is_empty() && BEFORE_A_THING.contains(&last.word.as_str())
        });
        if opens > 0
            && !is_a_thing
            && let Some((length, ends)) = quote_end(&chunks[at + opens..])
        {
            let start = at + opens;
            let end = start + length;
            let after = chunks[end + ends - 1].tail().to_owned();
            let inner = &mut chunks[start..end];
            let opened = format!("\"{}", inner[0].text.trim_start_matches(is_quote));
            inner[0].text = opened;
            let last = &mut inner[length - 1].text;
            last.truncate(last.trim_end_matches(|c| c == ',' || is_quote(c)).len());
            // The model may have ended the sentence inside the quote already.
            let is_ended = last.ends_with(SENTENCE_END);
            last.push('"');
            if !is_ended {
                last.push_str(&after);
            }
            written.extend(inner.iter_mut().map(take_chunk));
            at = end + ends;
            continue;
        }

        written.push(take_chunk(&mut chunks[at]));
        at += 1;
    }
    written
}

/// The word in quotes, with its punctuation after them.
fn in_quotes(text: &str) -> String {
    let bare = text.trim_end_matches(is_punctuation);
    let marks = text[bare.len()..].trim_matches(is_quote);
    format!("\"{}\"{marks}", bare.trim_start_matches(is_quote))
}
