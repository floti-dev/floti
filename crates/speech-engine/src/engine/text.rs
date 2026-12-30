//! The text: how what was heard in two pieces of one sound is put together.
//!
//! The model takes every piece for a text of its own. Cut in the middle of a
//! sentence, it likes to end the first piece with a full stop, and starts the
//! second with a small letter or a capital.

/// Words that go on a sentence and are never a name, nor a German noun. Only
/// these lose the capital a cut gave them: a wrong capital is a smaller fault
/// than a name without one.
const GO_ON: &[&str] = &[
    "a", "about", "after", "also", "although", "an", "and", "are", "as", "at", "because", "been",
    "before", "but", "by", "could", "did", "do", "does", "during", "for", "from", "had", "has",
    "have", "he", "her", "his", "how", "if", "in", "into", "is", "it", "its", "of", "on", "or",
    "our", "she", "should", "since", "so", "than", "that", "the", "their", "them", "then", "there",
    "these", "they", "this", "those", "through", "to", "until", "was", "we", "were", "what",
    "when", "where", "whether", "which", "while", "who", "why", "with", "without", "would", "you",
    "your",
];

/// Adds what the next piece says.
pub fn join(text: &mut String, next: &str) {
    let next = next.trim();
    // A sign with no word is nothing anybody said.
    if !next.contains(char::is_alphanumeric) {
        return;
    }
    text.truncate(text.trim_end().len());
    if text.is_empty() {
        text.push_str(next);
        return;
    }
    let sign = next.starts_with([',', '.', ';', ':', '!', '?', '…']);
    if sign || next.starts_with(char::is_lowercase) {
        // The sentence goes on, so its full stop was none.
        if ends_in_full_stop(text) {
            text.pop();
        }
        if !sign {
            text.push(' ');
        }
        text.push_str(next);
        return;
    }
    text.push(' ');
    match small(next).filter(|(word, _)| !ends_sentence(text) && GO_ON.contains(&word.as_str())) {
        Some((word, rest)) => {
            text.push_str(&word);
            text.push_str(rest);
        }
        None => text.push_str(next),
    }
}

/// The first word of `next` in lower case, and what follows it, when only its
/// first letter is a capital.
fn small(next: &str) -> Option<(String, &str)> {
    let end = next
        .find(|letter: char| !letter.is_alphabetic())
        .unwrap_or(next.len());
    let (word, rest) = next.split_at(end);
    let mut letters = word.chars();
    let capital = letters.next().is_some_and(char::is_uppercase);
    (capital && letters.all(char::is_lowercase)).then(|| (word.to_lowercase(), rest))
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end()
        .trim_end_matches(['"', '\'', '”', '’', '»', ')'])
        .ends_with(['.', '!', '?', '…', ':'])
}

/// Whether it ends in a full stop that is no part of its last word, as in
/// "e.g.", or of three.
fn ends_in_full_stop(text: &str) -> bool {
    let last = text.split_whitespace().next_back().unwrap_or_default();
    last.strip_suffix('.')
        .is_some_and(|word| !word.contains('.'))
}

#[cfg(test)]
mod tests;
