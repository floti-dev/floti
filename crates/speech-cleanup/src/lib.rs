//! Turns what was said into what was meant, as the speaker would have typed
//! it: without false starts and slips of the tongue, and with what they took
//! back undone.
//!
//! A small language model writes it, and is believed only as far as it can be
//! checked. First the [`corrections`]: where a phrase such as "scratch that" is
//! heard, the model says how the sentence ends up, and the edit that comes
//! closest to it is made on the words that were said. Then the model writes the
//! whole text anew, and the [`guards`] turn down one that says something else.
//! Whatever goes wrong, the words that were said stand.
//!
//! What runs the model is the caller's ([`Model`]). Nothing here is kept,
//! logged or read from the disk.
//!
//! [`meant`] does the same without a language model: rules round the [`Tag`]s of
//! a small model that marks words, for a text cut in [`windows`] where it is
//! long.

mod corrections;
mod guards;
mod meant;
mod numbers;
mod prompts;
mod tags;
mod windows;

use std::fmt;

use floti_speech_text::{OwnWord, words};

pub use meant::meant;
pub use tags::{Case, Kind, Mark, Tag};
pub use windows::{Window, windows};

/// What a model is to go on with.
#[derive(Clone, Copy)]
pub struct Prompt<'a> {
    /// How it begins, one of [`Cleanup::begins`], with the model's own marks.
    pub begins: &'a str,
    /// The words that were said, in which nothing is a mark.
    pub text: &'a str,
    /// How it ends, with the model's marks.
    pub ends: &'static str,
    /// More tokens than any good answer has.
    pub most: u32,
}

/// The words themselves are never printed.
impl fmt::Debug for Prompt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Prompt({} bytes)", self.text.len())
    }
}

/// Gemma 4 E2B, run by somebody, taking the most likely token each time.
pub trait Model {
    /// How the prompt goes on, or `None` where the model came to no end or
    /// could not be asked.
    fn go_on(&mut self, prompt: Prompt<'_>) -> impl Future<Output = Option<String>> + Send;
}

/// What came of a text.
#[derive(Clone, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    /// Why the text the model wrote anew was turned down, where it was. What
    /// the speaker took back is undone all the same.
    pub turned_down: Option<&'static str>,
}

/// The text itself is never printed.
impl fmt::Debug for Cleaned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let turned_down = self.turned_down.unwrap_or("nothing");
        write!(
            f,
            "Cleaned({} bytes, turned down: {turned_down})",
            self.text.len()
        )
    }
}

/// A shorter text is as good as it gets.
const FEWEST_WORDS: usize = 4;

/// Whether a text is one to clean up: long enough, and in English as far as
/// can be told, which is all the prompts were tried on. Most words of a text in
/// another language are in no list of English ones.
pub fn is_for_cleanup(text: &str) -> bool {
    let said = text.split_whitespace().map(words::word_of);
    let said: Vec<String> = said.filter(|word| !word.is_empty()).collect();
    let spelled = said
        .iter()
        .filter(|word| word.contains(char::is_alphabetic));
    let (mut all, mut english) = (0, 0);
    for word in spelled {
        all += 1;
        english += usize::from(words::is_ordinary(word));
    }
    said.len() >= FEWEST_WORDS && english * 3 > all * 2
}

/// Cleans up texts of a user with these own words.
pub struct Cleanup {
    rewriting: String,
    corrections: String,
}

impl Cleanup {
    pub fn new(own: &[OwnWord]) -> Self {
        Self {
            rewriting: prompts::rewriting(own),
            corrections: prompts::corrections(),
        }
    }

    /// How its prompts begin, for a model that can read them ahead.
    pub fn begins(&self) -> [&str; 2] {
        [&self.corrections, &self.rewriting]
    }

    /// `said` is a text after the rules and the own words. Whether it is one to
    /// clean up is [`is_for_cleanup`]'s to say.
    pub async fn clean(&self, said: &str, model: &mut impl Model) -> Cleaned {
        // This stands where the text written anew does not: what was taken back is
        // undone by an edit of the words that were said, checked by itself.
        let settled = corrections::settle(said, &self.corrections, model).await;
        let prompt = Prompt {
            begins: &self.rewriting,
            text: &settled,
            ends: prompts::ENDS,
            most: most_tokens(&settled),
        };
        let written = guards::plain(&model.go_on(prompt).await.unwrap_or_default());
        let fault = guards::fault(&settled, &written)
            .or_else(|| {
                corrections::brought_back(said, &settled, &written)
                    .then_some("brought back what was taken back")
            })
            .or_else(|| {
                corrections::lost_before_cue(&settled, &written)
                    .then_some("lost what was not taken back")
            });
        Cleaned {
            text: if fault.is_none() { written } else { settled },
            turned_down: fault,
        }
    }
}

/// Room for a text that grows a little. A token is three letters or more.
fn most_tokens(text: &str) -> u32 {
    u32::try_from(text.len() / 2 + 32).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
