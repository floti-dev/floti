//! What a tagger, a small model that marks words, says of each word of a text.

/// Whether a word goes, and as what.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Keep,
    /// "So", "okay" at a start.
    Opener,
    Filler,
    /// A false start.
    Restart,
    /// What the speaker took back.
    TakenBack,
    /// What takes it back: "no wait".
    Cue,
}

/// The capitals a word stays with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Case {
    #[default]
    AsIs,
    Capital,
    Lower,
    AllCapitals,
}

/// What a tagger would have after a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// None at all.
    Strip,
    Comma,
    Period,
    Question,
    Exclamation,
    Colon,
}

/// What a tagger says of one word of the text, split at white space.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tag {
    pub kind: Kind,
    /// How sure it is that the word goes, 0 to 1.
    pub sure: f32,
    pub case: Case,
    /// `None` leaves the mark there is.
    pub mark: Option<Mark>,
}
