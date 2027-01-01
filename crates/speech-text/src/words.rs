//! How the words of a text are told apart, for whoever goes on with it
//! (`crates/speech-cleanup`): what stands between two spaces, and the word in it.

pub use crate::chunk::{lead_of, tail_of, word_of};
pub use crate::ordinary::is_ordinary;

/// A text of fewer words says little of its language.
pub const FEWEST_WORDS: usize = 4;

/// How many of `words` are ordinary English, and how many there are, of those
/// with a letter. Most words of a text in another language are in no list of
/// English ones.
pub fn english_of<'a>(words: impl Iterator<Item = &'a str>) -> (usize, usize) {
    words
        .filter(|word| word.contains(char::is_alphabetic))
        .fold((0, 0), |(english, all), word| {
            (english + usize::from(is_ordinary(word)), all + 1)
        })
}
