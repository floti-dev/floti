//! Turns the text of a speech model into what the user would have typed.
//!
//! The model writes "um", words said twice and "question mark", and does not
//! know the names of the user's things. [`tidy`] first applies the [`rules`],
//! then writes the [`names`] right. It uses no model and reads nothing: the
//! names are given to it, and a few Floti brings along.

mod brought;
mod chunk;
mod names;
mod ordinary;
mod rules;
pub mod words;

/// A word the user wants written their way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnWord {
    pub word: String,
    /// What the model writes for it, always replaced, ordinary words or not.
    pub heard: Vec<String>,
    /// What it is. Of no use here; it is for a language model that cleans up.
    pub what: Option<String>,
}

/// The names a text may hold.
#[derive(Debug, Clone, Copy, Default)]
pub struct Names<'a> {
    /// The user's own list, which comes first.
    pub own: &'a [OwnWord],
    /// What Floti knows by itself, such as the names of sessions, projects
    /// and files. Many are ordinary words, so they have to be met more
    /// closely than an own word.
    pub known: &'a [String],
}

/// The text as the user would have typed it.
pub fn tidy(raw: &str, names: &Names) -> String {
    names::write(&rules::clean(raw), names)
}
