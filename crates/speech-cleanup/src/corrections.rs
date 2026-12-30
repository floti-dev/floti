//! Undoes what the speaker took back, before the text is written anew.
//!
//! It runs only where a phrase such as "scratch that" is heard, a cue, on the
//! sentence or two round it. The model writes how the sentence ends up. That is
//! only read for which edit it means: the edit itself is made here, on what was
//! said. So nothing can go but words before the cue and the cue, nothing can
//! come that was not said, and all the rest stays as it was.

use std::collections::HashMap;

use floti_speech_text::words::{ends_sentence, tail_of, word_of};

use crate::numbers::numbers_in;
use crate::prompts::{ENDS, NOTHING};
use crate::{Model, Prompt, most_tokens};

/// Phrases that take something back wherever they stand.
const PHRASES: &[&[&str]] = &[
    &["scratch", "that"],
    &["strike", "that"],
    &["forget", "that"],
    &["never", "mind"],
    &["nevermind"],
    &["no", "wait"],
    &["wait", "no"],
    &["oh", "wait"],
    &["actually", "no"],
    &["no", "actually"],
    &["no", "sorry"],
    &["i", "mean"],
    &["or", "rather"],
    &["make", "that"],
];
/// Words that do so only after a pause, and "no" only with one after it too.
const SINGLE: &[&str] = &["no", "wait", "correction"];
/// Words that belong to a cue beside them, and are none alone: writing the text
/// anew takes care of those.
const BESIDE: &[&str] = &["actually", "sorry"];
/// These may have more before them that is part of the cue.
const TAKES_LEADS: &[&str] = &["scratch", "strike", "forget"];
/// What that is. The recognizer hears "uh, scratch that" as "we'll scratch
/// that" or "on scratch that".
const LEADS: &[&str] = &[
    "uh", "um", "or", "oh", "well", "no", "wait", "actually", "sorry", "so", "but", "and", "on",
    "then", "we'll", "i'll", "we", "will", "i", "let's",
];
const MOST_LEADS: usize = 3;
/// As much as is said in one breath and then taken back.
const MOST_TAKEN_BACK: usize = 40;
/// "Two monitors for the office, make that three": the longest replacement
/// that goes further back, and how far.
const MOST_REPLACED: usize = 8;
const MOST_BETWEEN: usize = 12;
/// The model may write one word in so many in its own way. They are not used.
const REWORDED: (usize, usize) = (3, 10);
/// But of the words after the cue, which are what counts, only so many may be
/// missing from its sentence. More, and it means something else.
const DROPPED: (usize, usize) = (2, 10);
/// These take back all there was, also a whole sentence for another.
const TAKES_ALL: &[&str] = &["scratch", "strike", "forget", "never", "nevermind"];
/// What begins with one of these takes the place of what begins with one too.
const PREPOSITIONS: &[&str] = &[
    "about", "above", "after", "at", "before", "behind", "below", "beside", "between", "by", "for",
    "from", "in", "inside", "into", "near", "next", "of", "on", "onto", "over", "to", "under",
    "until", "with", "without",
];
/// And so does what begins with one of these.
const DETERMINERS: &[&str] = &[
    "a", "an", "the", "my", "your", "his", "her", "its", "our", "their", "this", "that", "these",
    "those", "some", "any", "all", "both", "every", "each", "no",
];
/// What begins otherwise takes the place of no more than so many words, for it
/// may be the start of a new clause.
const MOST_OF_A_CLAUSE: usize = 4;
/// So many words are taken for a part of a sentence even where one begins.
const MOST_OF_A_PART: usize = 2;

/// So many words at the least, of which less than one in so many is left, are
/// lost and not only said shorter.
const LOST: (usize, usize) = (5, 3);

/// The places of its words in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cue {
    start: usize,
    end: usize,
}

/// `said` with what was taken back undone, as far as the model says so in a way
/// that can be followed.
pub async fn settle(said: &str, begins: &str, model: &mut impl Model) -> String {
    let mut settled = String::with_capacity(said.len());
    for (at, line) in said.split('\n').enumerate() {
        if at > 0 {
            settled.push('\n');
        }
        settled += &settle_line(line, begins, model).await;
    }
    settled
}

/// One cue after the other, so that a correction can be corrected.
async fn settle_line(line: &str, begins: &str, model: &mut impl Model) -> String {
    let mut chunks: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    let mut at = 0;
    while let Some(cue) = find_cue(&chunks, at) {
        at = cue.end;
        if cue.end >= chunks.len() {
            break;
        }
        let span = window(&chunks, cue);
        let asked = marked(&chunks, cue, span);
        let prompt = Prompt {
            begins,
            text: &asked,
            ends: ENDS,
            most: most_tokens(&asked),
        };
        let answer = model.go_on(prompt).await.unwrap_or_default();
        let edited = meant(&answer, &chunks, cue, span);
        if let Some(edited) = edited.filter(|edited| !loses_first_no(&chunks, cue, edited)) {
            // On from where the edit was: what came after the cue is now
            // before it.
            at = (cue.start + edited.len()).saturating_sub(chunks.len());
            chunks = edited;
        }
    }
    chunks.join(" ")
}

/// Whether the "no" that the text begins with is gone: it answers what was said
/// before the text, and takes back nothing in it.
fn loses_first_no(chunks: &[String], cue: Cue, edited: &[String]) -> bool {
    let begins = |chunks: &[String]| chunks.first().is_some_and(|first| same(first) == "no");
    cue.start > 0 && begins(chunks) && !begins(edited)
}

/// Whether the written text has a word again that was taken back.
pub fn brought_back(said: &str, settled: &str, written: &str) -> bool {
    let words = |text: &str| text.split_whitespace().map(same).collect::<Vec<_>>();
    let (stays, now) = (words(settled), words(written));
    let mut there = words(said).into_iter();
    there.any(|word| !word.is_empty() && !stays.contains(&word) && now.contains(&word))
}

/// Whether the written text lacks what stands before a cue that is still
/// there: the step found that nothing was taken back, or could not tell what.
pub fn lost_before_cue(settled: &str, written: &str) -> bool {
    let now: Vec<String> = written.split_whitespace().map(same).collect();
    settled.split('\n').any(|line| {
        let chunks: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        let mut at = 0;
        while let Some(cue) = find_cue(&chunks, at) {
            let (first, _) = window(&chunks, cue);
            let before = same_words(chunks[first..cue.start].iter().map(String::as_str));
            let left = before.iter().filter(|word| now.contains(word)).count();
            if before.len() >= LOST.0 && left * LOST.1 < before.len() {
                return true;
            }
            at = cue.end + 1;
        }
        false
    })
}

fn has_pause(chunk: &str) -> bool {
    !tail_of(chunk).is_empty()
}

/// How many words from `at` on are a cue, 0 when none is.
fn cue_length(chunks: &[String], words: &[String], at: usize) -> usize {
    let is_here = |cue: &&&[&str]| {
        let here = words[at..].iter().take(cue.len());
        here.eq(cue.iter())
    };
    let longest = PHRASES.iter().filter(is_here).map(|cue| cue.len()).max();
    if let Some(longest) = longest {
        // "What I mean" and "by that I mean" take nothing back.
        let explains =
            words[at] == "i" && (words[at - 1] == "what" || at > 1 && words[at - 2] == "by");
        // "The left one or rather all of them" may be a choice.
        let chooses = words[at] == "or" && !has_pause(&chunks[at - 1]);
        return if explains || chooses { 0 } else { longest };
    }
    let word = words[at].as_str();
    let alone = SINGLE.contains(&word)
        && has_pause(&chunks[at - 1])
        && (word != "no" || has_pause(&chunks[at]));
    usize::from(alone)
}

/// The first cue from `start` on that has something before it.
fn find_cue(chunks: &[String], start: usize) -> Option<Cue> {
    let words: Vec<String> = chunks.iter().map(|chunk| word_of(chunk)).collect();
    let is = |list: &[&str], at: usize| list.contains(&words[at].as_str());
    let start = start.max(1);
    let mut at = (start..chunks.len()).find(|at| cue_length(chunks, &words, *at) > 0)?;
    let takes_leads = is(TAKES_LEADS, at);
    let mut end = at;
    while end < chunks.len() {
        match cue_length(chunks, &words, end) {
            0 if is(BESIDE, end) => end += 1,
            0 => break,
            length => end += length,
        }
    }
    while at > start && is(BESIDE, at - 1) && has_pause(&chunks[at - 2]) {
        at -= 1;
    }
    if takes_leads {
        let least = start.max(at.saturating_sub(MOST_LEADS));
        while at > least && is(LEADS, at - 1) {
            at -= 1;
        }
    }
    Some(Cue { start: at, end })
}

/// The sentence with the cue, the one before when the cue begins it, the one
/// after when it ends it, but no further than the next cue.
fn window(chunks: &[String], cue: Cue) -> (usize, usize) {
    let mut first = cue.start - 1;
    while first > 0 && !ends_sentence(&chunks[first - 1]) {
        first -= 1;
    }
    let ending = (cue.end..chunks.len()).find(|at| ends_sentence(&chunks[*at]));
    let last = ending.map_or(chunks.len(), |at| at + 1);
    let next = find_cue(chunks, cue.end + 1).map_or(last, |next| next.start);
    (
        first.max(cue.start.saturating_sub(MOST_TAKEN_BACK)),
        last.min(next),
    )
}

/// What the model is asked: the sentences with the cue in brackets.
fn marked(chunks: &[String], cue: Cue, (first, last): (usize, usize)) -> String {
    let before = chunks[first..cue.start].join(" ");
    let inside = chunks[cue.start..cue.end].join(" ");
    let after = chunks[cue.end..last].join(" ");
    format!("{before} [{inside}] {after}").trim_end().to_owned()
}

/// "In the header, scratch that, in the footer": how many words before `start`
/// are said again after the cue, and go once.
fn said_again(chunks: &[String], cue: Cue, start: usize) -> usize {
    let again = (1..=3).rev().find(|size| {
        let (before, after) = (start.checked_sub(*size), cue.end + size);
        before.is_some_and(|before| {
            let said = chunks[before..start].iter().map(|chunk| word_of(chunk));
            after <= chunks.len()
                && said.eq(chunks[cue.end..after].iter().map(|chunk| word_of(chunk)))
        })
    });
    again.unwrap_or(0)
}

/// The text without the `taken` words and the cue. The words from the cue to
/// `put` stand in their place, which matters when something stays between them
/// and the cue.
fn edit(chunks: &[String], cue: Cue, taken: (usize, usize), put: usize) -> Vec<String> {
    let (mut start, end) = taken;
    let mut settled: Vec<String>;
    if end == cue.start {
        start -= said_again(chunks, cue, start);
        settled = chunks[..start].to_vec();
        settled.extend_from_slice(&chunks[cue.end..]);
    } else {
        let mut instead = chunks[cue.end..put].to_vec();
        let mut between = chunks[end..cue.start].to_vec();
        let rest = &chunks[put..];
        if let (Some(last), Some(before)) = (instead.last_mut(), between.last_mut()) {
            let mark = tail_of(last).to_owned();
            last.truncate(last.len() - mark.len());
            if !mark.is_empty() {
                before.truncate(before.len() - tail_of(before).len());
                before.push_str(&mark);
            }
        }
        settled = chunks[..start].to_vec();
        settled.extend(instead);
        settled.extend(between);
        settled.extend_from_slice(rest);
    }
    let begins = start == 0 || ends_sentence(&chunks[start - 1]);
    if let (true, Some(first)) = (begins, settled.get_mut(start)) {
        let mut letters = first.chars();
        if let Some(letter) = letters.next() {
            *first = letter.to_uppercase().chain(letters).collect();
        }
    }
    settled
}

/// The word alone, and "3:30" as "330".
fn same(chunk: &str) -> String {
    let word = word_of(chunk);
    let mut parts = word.split(':');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let is_time = whole.ends_with(|c: char| c.is_ascii_digit())
            && part.starts_with(|c: char| c.is_ascii_digit());
        if !is_time {
            whole.push(':');
        }
        whole.push_str(part);
    }
    whole
}

fn same_words<'a>(chunks: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let words = chunks.into_iter().map(same);
    words.filter(|word| !word.is_empty()).collect()
}

/// How far an edit is from the model's sentence. A word the model left out
/// counts once, and one that it wrote and the edit lacks twice: that one it can
/// only have from the text.
fn away(wanted: &[String], made: &[String]) -> usize {
    // The longest run of words that both have in order.
    let mut row = vec![0; made.len() + 1];
    for left in wanted {
        let mut before = 0;
        for (at, right) in made.iter().enumerate() {
            let above = row[at + 1];
            row[at + 1] = if left == right {
                before + 1
            } else {
                above.max(row[at])
            };
            before = above;
        }
    }
    let both = row[made.len()];
    made.len() - both + 2 * (wanted.len() - both)
}

/// [`away`] at the least, without looking at the order of the words.
fn away_at_least(wanted: &[String], made: &[String]) -> usize {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for word in wanted {
        *left.entry(word).or_default() += 1;
    }
    let mut both = 0;
    for word in made {
        if let Some(count) = left.get_mut(word.as_str()).filter(|count| **count > 0) {
            *count -= 1;
            both += 1;
        }
    }
    made.len() - both + 2 * (wanted.len() - both)
}

/// What may be taken back, and where its replacement ends: all up to the cue,
/// or a few words further back that the replacement takes the place of.
fn edits(cue: Cue, length: usize) -> impl Iterator<Item = ((usize, usize), usize)> {
    let up_to_cue = (0..cue.start)
        .rev()
        .map(move |start| ((start, cue.start), cue.end));
    let further = (cue.start.saturating_sub(MOST_BETWEEN).max(1)..cue.start).rev();
    let further_back = further.flat_map(move |end| {
        let starts = (end.saturating_sub(MOST_REPLACED)..end).rev();
        starts.flat_map(move |start| {
            let puts = cue.end + 1..=length.min(cue.end + MOST_REPLACED);
            puts.map(move |put| ((start, end), put))
        })
    });
    up_to_cue.chain(further_back)
}

/// Whether what comes is of the kind of what goes: a time for a time, a place
/// for a place. Where that is in doubt the words stay as they were said, for
/// one taken back too much is worse than one correction left in.
fn is_like_for_like(part: &[String], cue: Cue, taken: (usize, usize), put: usize) -> bool {
    let words = |from: usize, to: usize| -> Vec<String> {
        let chunks = part[from..to.min(part.len())].iter();
        let words = chunks.map(|chunk| word_of(chunk));
        // "Just a hook" is of the kind of "a hook".
        words
            .skip_while(|word| matches!(word.as_str(), "just" | "only"))
            .collect()
    };
    let goes_further_back = taken.1 != cue.start;
    let start = if goes_further_back {
        taken.0
    } else {
        taken.0 - said_again(part, cue, taken.0)
    };
    let old = words(start, taken.1);
    let new = if goes_further_back {
        words(cue.end, put)
    } else {
        words(cue.end, cue.end + old.len() + MOST_OF_A_PART)
    };
    let (Some(gone), Some(come)) = (old.first(), new.first()) else {
        return false;
    };
    if gone == come {
        return true;
    }
    if !numbers_in(come).is_empty() {
        // "Ten minutes, make that twenty" would lose the minutes.
        let is_there = |word: &String| {
            let is_one = matches!(word.as_str(), "a" | "an");
            is_one || !numbers_in(word).is_empty() || new.iter().any(|new| is_form_of(word, new))
        };
        return old.iter().all(is_there);
    }
    let both_or_none = |list: &[&str]| {
        let is_in = |word: &String| list.contains(&word.as_str());
        is_in(come).then(|| is_in(gone))
    };
    let takes_all = words(cue.start, cue.end)
        .iter()
        .any(|word| TAKES_ALL.contains(&word.as_str()));
    let is_whole = start == 0 || ends_sentence(&part[start - 1]);
    if is_whole && old.len() > MOST_OF_A_PART {
        let is_part = PREPOSITIONS.contains(&come.as_str()) || DETERMINERS.contains(&come.as_str());
        return takes_all && !is_part;
    }
    if let Some(is_fine) = both_or_none(PREPOSITIONS) {
        return is_fine;
    }
    if let Some(is_fine) = both_or_none(DETERMINERS) {
        return is_fine || old.len() == 1;
    }
    takes_all || old.len() <= MOST_OF_A_CLAUSE
}

/// "Table" and "tables".
fn is_form_of(word: &str, other: &str) -> bool {
    let (short, long) = if word.len() < other.len() {
        (word, other)
    } else {
        (other, word)
    };
    long.strip_prefix(short)
        .is_some_and(|rest| matches!(rest, "" | "s" | "es"))
}

/// The text with the edit that comes closest to the model's sentence, or `None`
/// where nothing was taken back or no edit comes close.
fn meant(answer: &str, chunks: &[String], cue: Cue, span: (usize, usize)) -> Option<Vec<String>> {
    let words = |part: &[String]| same_words(part.iter().map(String::as_str));
    let wanted = same_words(answer.split_whitespace());
    if wanted.is_empty() || wanted == [NOTHING] {
        return None;
    }
    let (first, last) = span;
    let part = &chunks[first..last];
    let here = Cue {
        start: cue.start - first,
        end: cue.end - first,
    };
    // As it was, with the words of the cue or without them, is no edit.
    let without_cue = [&part[..here.start], &part[here.end..]].concat();
    let mut best = away(&wanted, &words(part)).min(away(&wanted, &words(&without_cue)));
    if best == 0 {
        return None;
    }
    let after = words(&part[here.end..]);
    let mut left = wanted.clone();
    let dropped = after.iter().filter(|word| {
        let place = left.iter().position(|wrote| wrote == *word);
        place.map(|place| left.swap_remove(place)).is_none()
    });
    if dropped.count() * DROPPED.1 > after.len() * DROPPED.0 {
        return None;
    }
    let mut chosen = None;
    for (taken, put) in edits(here, part.len()) {
        let goes_further_back = taken.1 != here.start;
        let made = words(&edit(part, here, taken, put));
        if away_at_least(&wanted, &made) >= best {
            continue;
        }
        let away = away(&wanted, &made);
        // One that moves words about is only made as the model wrote it.
        let most = if goes_further_back {
            0
        } else {
            made.len() * REWORDED.0
        };
        if away < best && away * REWORDED.1 <= most {
            best = away;
            // The next best after one that is not made means nothing.
            chosen = is_like_for_like(part, here, taken, put).then_some((taken, put));
        }
    }
    let ((start, end), put) = chosen?;
    Some(edit(chunks, cue, (start + first, end + first), put + first))
}

#[cfg(test)]
mod tests;
