//! What the speaker took back with a cue such as "no wait": where a cue is, and
//! what goes with it.

use super::{AUXILIARIES, Chunk, PRONOUNS, is, is_negation, is_number, joined};
use crate::tags::Kind;

const PREPOSITIONS: &[&str] = &[
    "about", "above", "after", "at", "before", "behind", "below", "beside", "between", "by", "for",
    "from", "in", "inside", "into", "near", "next", "on", "onto", "over", "to", "under", "until",
    "with", "without",
];
const DETERMINERS: &[&str] = &[
    "a", "an", "the", "my", "your", "his", "her", "its", "our", "their", "this", "these", "those",
];
const CONJUNCTIONS: &[&str] = &[
    "and", "or", "but", "so", "because", "then", "if", "when", "while",
];
/// They take back all there was, also a whole sentence for another.
const TAKES_ALL: &[&[&str]] = &[
    &["scratch", "that"],
    &["strike", "that"],
    &["forget", "that"],
    &["never", "mind"],
    &["nevermind"],
];
/// They take something back wherever a pause comes before them.
const PHRASES: &[&[&str]] = &[
    &["no", "wait"],
    &["wait", "no"],
    &["oh", "wait"],
    &["actually", "no"],
    &["no", "actually"],
    &["no", "sorry"],
    &["sorry", "no"],
    &["i", "mean"],
    &["or", "rather"],
    &["or", "actually"],
    &["or", "no"],
    &["make", "that"],
];
/// They do so between two pauses.
const SINGLE: &[&str] = &["no", "wait", "correction"];
/// They mostly mean something else, so the tagger has to say so.
const WEAK: &[&str] = &["sorry", "actually", "rather"];
/// What may belong to a cue that takes all: "uh, scratch that".
const LEADS: &[&str] = &[
    "uh", "um", "or", "oh", "well", "no", "wait", "actually", "sorry", "so", "but", "and", "on",
    "then", "we'll", "i'll", "we", "will", "i", "let's",
];
const MOST_LEADS: usize = 3;
/// How far back the start of what is said again is looked for.
const FURTHEST: usize = 12;
/// How sure a tagger is of a word beside a cue to bear it out.
const SURE: f32 = 0.5;

/// A cue, in places of the words.
#[derive(Clone, Copy)]
struct Cue {
    /// At least 1, as a cue takes back what is before it.
    start: usize,
    end: usize,
    takes_all: bool,
    /// Its words alone are no proof.
    is_weak: bool,
}

/// The text with what its cues take back gone, one cue after the other, so that
/// a correction can be corrected.
pub(super) fn settle(mut chunks: Vec<Chunk>, has_tagger: bool) -> Vec<Chunk> {
    let mut at = 0;
    while let Some(cue) = find_cue(&chunks, at) {
        at = cue.end;
        let round_it = &chunks[cue.start.saturating_sub(3)..cue.end];
        let is_said_so = has_tagger
            && round_it
                .iter()
                .any(|chunk| chunk.tag.kind != Kind::Keep || chunk.tag.sure >= SURE);
        // A clear cue between pauses needs no tagger; any other needs its word.
        let needs_it =
            cue.is_weak || (has_tagger && !cue.takes_all && chunks[cue.start].word == "i");
        if needs_it && !is_said_so {
            continue;
        }
        if let Some(settled) = settle_cue(&chunks, cue) {
            let gone = chunks.len().saturating_sub(settled.len());
            at = cue.start.saturating_sub(gone).max(1);
            chunks = settled;
        }
    }
    chunks
}

/// How long the longest of the phrases is that starts at `at`.
fn phrase(chunks: &[Chunk], at: usize, phrases: &[&[&str]]) -> Option<usize> {
    let starts = |phrase: &&&[&str]| {
        chunks.get(at..at + phrase.len()).is_some_and(|said| {
            said.iter()
                .map(|chunk| chunk.word.as_str())
                .eq(phrase.iter().copied())
        })
    };
    phrases
        .iter()
        .filter(starts)
        .map(|phrase| phrase.len())
        .max()
}

fn find_cue(chunks: &[Chunk], start: usize) -> Option<Cue> {
    for at in start.max(1)..chunks.len() {
        let word = chunks[at].word.as_str();
        let is_paused = chunks[at - 1].pauses();
        if let Some(length) = phrase(chunks, at, TAKES_ALL) {
            let end = at + length;
            let mut begin = at;
            while begin > at.saturating_sub(MOST_LEADS).max(1)
                && is(LEADS, &chunks[begin - 1].word)
                && !chunks[begin - 1].ends()
            {
                begin -= 1;
            }
            // "Scratch that name from the list" takes nothing back, "scratch
            // that the sidebar" does.
            let follows = chunks.get(end).map_or("", |chunk| chunk.word.as_str());
            let is_new =
                is(PREPOSITIONS, follows) || is(DETERMINERS, follows) || is_number(follows);
            if is_new || (chunks[begin - 1].pauses() && chunks[end - 1].pauses()) {
                return Some(Cue {
                    start: begin,
                    end,
                    takes_all: true,
                    is_weak: false,
                });
            }
            continue;
        }
        let cue = |end, is_weak| {
            Some(Cue {
                start: at,
                end,
                takes_all: false,
                is_weak,
            })
        };
        if let Some(length) = phrase(chunks, at, PHRASES) {
            let mut end = at + length;
            while let Some(next) = chunks.get(end) {
                let more = phrase(chunks, end, PHRASES);
                if more.is_none() && !is(WEAK, &next.word) {
                    break;
                }
                end += more.unwrap_or(1);
            }
            // "By improvement I mean speed", "what I mean is".
            let sentence = &chunks[sentence_start(chunks, at)..at];
            let explains = word == "i"
                && (sentence.iter().any(|chunk| chunk.word == "by")
                    || sentence.iter().rev().take(2).any(|c| c.word == "what"));
            if !explains {
                return cue(end, !is_paused);
            }
        } else if is(SINGLE, word) && is_paused && chunks[at].pauses() {
            return cue(at + 1, false);
        } else if is(WEAK, word) && is_paused {
            return cue(at + 1, true);
        }
    }
    None
}

fn sentence_start(chunks: &[Chunk], mut at: usize) -> usize {
    while at > 0 && !chunks[at - 1].ends() {
        at -= 1;
    }
    at
}

/// The end of the words up to the next pause.
fn pause_from(chunks: &[Chunk], at: usize) -> usize {
    let pause = chunks[at..].iter().position(Chunk::pauses);
    pause.map_or(chunks.len(), |pause| at + pause + 1)
}

/// Where the number that begins here ends: "twenty five" is one.
fn number_at(chunks: &[Chunk], at: usize) -> usize {
    let mut end = at;
    while chunks.get(end).is_some_and(|chunk| is_number(&chunk.word)) {
        end += 1;
        if chunks[end - 1].pauses() {
            break;
        }
    }
    end
}

fn same_words(a: &[Chunk], b: &[Chunk]) -> bool {
    a.iter().map(|c| &c.word).eq(b.iter().map(|c| &c.word))
}

/// Puts what comes after the cue, from `come` up to `come_end`, in the place of
/// `gone`. Words that stood between it and the cue stay, and the marks stay where
/// the pauses were.
fn in_place(
    chunks: &[Chunk],
    cue: Cue,
    come: usize,
    gone: (usize, usize),
    come_end: usize,
) -> Vec<Chunk> {
    let (start, end) = gone;
    let mut moved = chunks.get(come..come_end).unwrap_or_default().to_vec();
    let mut between = chunks.get(end..cue.start).unwrap_or_default().to_vec();
    if let (Some(last), Some(stays)) = (moved.last_mut(), between.last_mut()) {
        stays.set_tail(last.tail());
        last.set_tail("");
    }
    moved.append(&mut between);
    moved.extend_from_slice(&chunks[come_end..]);
    joined(&chunks[..start], &moved)
}

/// The text with what the cue takes back gone, or `None` where nothing shows
/// what that is.
fn settle_cue(chunks: &[Chunk], cue: Cue) -> Option<Vec<Chunk>> {
    let word = |at: usize| chunks.get(at).map_or("", |chunk| chunk.word.as_str());
    let mut come = cue.end;
    if matches!(word(come), "just" | "only") && come + 1 < chunks.len() {
        come += 1;
    }
    if come >= chunks.len() {
        return None;
    }
    let first = sentence_start(chunks, cue.start - 1);
    let nearest = first.max(cue.start.saturating_sub(FURTHEST));
    if matches!(word(come), "or" | "and") && !cue.takes_all {
        return None;
    }
    let says_i_mean = cue.end >= 2 && word(cue.end - 2) == "i" && word(cue.end - 1) == "mean";
    if says_i_mean && is(PRONOUNS, word(come)) {
        // It explains.
        return None;
    }

    // "At 1 at night, I mean at 3", "the second file, I mean the third": the
    // number alone.
    let small = come + 1;
    if is_number(word(small))
        && !is_number(word(come))
        && (is(PREPOSITIONS, word(come)) || is(DETERMINERS, word(come)))
        && chunks[number_at(chunks, small) - 1].pauses()
        && (nearest..cue.start - 1).any(|at| word(at) == word(come) && is_number(word(at + 1)))
    {
        come = small;
    }

    if is_number(word(come)) {
        return number_for_number(chunks, cue, come, nearest);
    }

    let end = pause_from(chunks, come);
    let size = end - come;
    // The same end: "Thursday at 2, sorry, Friday at 2", "don't touch it, or
    // actually you can touch it".
    if let Some(mut left) = cue.start.checked_sub(size)
        && (2..=6).contains(&size)
        && left >= first
        && same_words(&chunks[left + 1..cue.start], &chunks[come + 1..end])
        && chunks[left].is_name() == chunks[come].is_name()
    {
        left = with_negations(chunks, left, come, first);
        return Some(joined(&chunks[..left], &chunks[come..]));
    }
    let clause = (first..cue.start - 1)
        .rev()
        .find(|&at| chunks[at].pauses())
        .map_or(first, |at| at + 1);
    if is(PRONOUNS, word(come))
        && cue.start - clause <= FURTHEST
        && size > 3
        && cue.start >= 3
        && same_words(&chunks[cue.start - 3..cue.start], &chunks[end - 3..end])
    {
        return Some(joined(&chunks[..clause], &chunks[come..]));
    }

    if let Some(settled) = said_again(chunks, cue, come, first, nearest) {
        return Some(settled);
    }

    // A name for a name, and one word for one before a pause.
    let mut left = cue.start - 1;
    if chunks[come].is_name() && chunks[left].is_name() && !chunks[left].ends() {
        while left > first
            && chunks[left - 1].is_name()
            && !chunks[left - 1].pauses()
            && chunks.get(come + 1).is_some_and(Chunk::is_name)
        {
            left -= 1;
        }
        return Some(joined(&chunks[..left], &chunks[cue.end..]));
    }
    let is_single = chunks[come].pauses()
        && !is(PRONOUNS, word(come))
        && !is(CONJUNCTIONS, word(come))
        && !is(PREPOSITIONS, word(come))
        && !is_negation(word(come));
    if is_single
        && !cue.takes_all
        && left > first
        && !is(PRONOUNS, word(left))
        && !is(CONJUNCTIONS, word(left))
        && !chunks[left].ends()
    {
        return Some(joined(&chunks[..left], &chunks[cue.end..]));
    }

    // "Scratch that" and a new sentence.
    (cue.takes_all && !is(PREPOSITIONS, word(come)) && chunks[cue.end - 1].pauses())
        .then(|| joined(&chunks[..first], &chunks[cue.end..]))
}

/// A number for a number. "In May, no, 2 weeks later" is of another kind.
fn number_for_number(
    chunks: &[Chunk],
    cue: Cue,
    come: usize,
    nearest: usize,
) -> Option<Vec<Chunk>> {
    let number = |at: usize| is_number(&chunks[at].word);
    let end = number_at(chunks, come);
    let mut at = (nearest..cue.start).rev().find(|&at| number(at))?;
    while at > nearest && number(at - 1) && !chunks[at - 1].pauses() {
        at -= 1;
    }
    let until = number_at(chunks, at);
    // The words of the thing counted, said again: "2 days, no, 3 days".
    let thing = |at: usize| chunks[at].word.trim_end_matches('s');
    let mut same = 0;
    while until + same < cue.start
        && end + same < chunks.len()
        && !(same == 0 && chunks[end - 1].pauses())
        && thing(until + same) == thing(end + same)
    {
        same += 1;
        if chunks[end + same - 1].pauses() {
            break;
        }
    }
    let is_clear =
        same > 0 || until == cue.start || chunks[end - 1].pauses() || end == chunks.len();
    is_clear.then(|| in_place(chunks, cue, come, (at, until + same), end + same))
}

/// Where what is taken back begins, with the negations right before `at`, which
/// go with it: "don't merge it, wait no, merge it". One that a pause follows
/// belongs to another clause, and one before "on Monday" says which day not.
fn with_negations(chunks: &[Chunk], mut at: usize, come: usize, first: usize) -> usize {
    let word = chunks[come].word.as_str();
    if is(PREPOSITIONS, word) || is(DETERMINERS, word) {
        return at;
    }
    while at > first && is_negation(&chunks[at - 1].word) && !chunks[at - 1].pauses() {
        at -= 1;
    }
    at
}

/// Whether a verb such as "is" follows so closely on the word at `at` that a
/// sentence of its own begins there: "the plumber is coming", "this is it".
fn is_clause(chunks: &[Chunk], at: usize) -> bool {
    let near = chunks[at..].windows(2).take(2);
    near.take_while(|pair| !pair[0].pauses())
        .any(|pair| is(AUXILIARIES, &pair[1].word))
}

/// The same word again: "on Tuesday, no, on Thursday".
fn said_again(
    chunks: &[Chunk],
    cue: Cue,
    come: usize,
    first: usize,
    nearest: usize,
) -> Option<Vec<Chunk>> {
    let word = |at: usize| chunks[at].word.as_str();
    let end = pause_from(chunks, come);
    for size in (1..=3).rev() {
        let Some(again) = chunks.get(come..come + size) else {
            continue;
        };
        if again[..size - 1].iter().any(Chunk::pauses) {
            continue;
        }
        let Some(latest) = cue.start.checked_sub(size) else {
            continue;
        };
        let places: Vec<usize> = (nearest..=latest)
            .rev()
            .filter(|&at| same_words(&chunks[at..at + size], again))
            .collect();
        let Some(&closest) = places.first() else {
            continue;
        };
        // A new sentence after "scratch that" that only begins as the one before
        // did is not a part of it.
        if size == 1
            && cue.takes_all
            && chunks[cue.end - 1].pauses()
            && is(DETERMINERS, word(come))
            && is_clause(chunks, come)
        {
            return None;
        }
        // Of several, the one with the same thing: "the old key for the server,
        // strike that, the new key".
        let thing = word(end - 1);
        let has_thing = |&at: &usize| {
            let after = chunks[at + size..].iter().take(3);
            after.into_iter().any(|chunk| chunk.word == thing)
        };
        let mut at = places.iter().copied().find(has_thing).unwrap_or(closest);
        let until = (at + size..cue.start)
            .find(|&to| is(PREPOSITIONS, word(to)))
            .unwrap_or(cue.start);
        if until < cue.start
            && !is(PREPOSITIONS, word(come))
            && at > first
            && end - come <= 5
            && end < chunks.len()
            // "A dropdown for the language, actually a list": the language stays.
            && !(come..end).any(|at| is(PREPOSITIONS, word(at)) || is(PRONOUNS, word(at)))
        {
            return Some(in_place(chunks, cue, come, (at, until), end));
        }
        at = with_negations(chunks, at, come, first);
        return Some(joined(&chunks[..at], &chunks[cue.end..]));
    }
    None
}
