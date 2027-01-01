//! How the words of a text are told apart, for whoever goes on with it
//! (`crates/speech-cleanup`): what stands between two spaces, and the word in it.

pub use crate::chunk::{ends_sentence, lead_of, plain_apostrophes, tail_of, word_of};
pub use crate::names::distance as letters_apart;
pub use crate::ordinary::is_ordinary;
