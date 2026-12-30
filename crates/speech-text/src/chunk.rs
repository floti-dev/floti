//! The pieces of a text both steps work on: what stands between two spaces.

const QUOTES: [char; 3] = ['"', '\u{201c}', '\u{201d}'];
pub const SENTENCE_END: [char; 3] = ['.', '?', '!'];

/// Words too small to be a name or to be said twice on purpose.
const SMALL_WORDS: &[&str] = &[
    "a", "an", "the", "i", "we", "you", "he", "she", "it", "they", "to", "of", "in", "on", "at",
    "and", "or", "but", "if", "for", "with", "from", "is", "are", "was", "be", "can", "my", "your",
    "our", "this", "then", "when", "what", "as", "by", "do", "does",
];

pub fn is_small(word: &str) -> bool {
    SMALL_WORDS.contains(&word)
}

pub fn is_quote(char: char) -> bool {
    QUOTES.contains(&char)
}

pub fn is_dash(char: char) -> bool {
    matches!(char, '-' | '\u{2013}' | '\u{2014}')
}

pub fn is_punctuation(char: char) -> bool {
    is_quote(char)
        || is_dash(char)
        || SENTENCE_END.contains(&char)
        || matches!(
            char,
            ',' | ':' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '\'' | '\u{2026}'
        )
}

/// The text with every kind of apostrophe as the plain one.
pub fn plain_apostrophes(text: &str) -> String {
    text.replace(['\u{2019}', '\u{2018}', '`'], "'")
}

/// The word alone: lower case, plain apostrophes, no punctuation around it.
pub fn word_of(text: &str) -> String {
    plain_apostrophes(text)
        .trim_matches(is_punctuation)
        .to_lowercase()
}

/// The punctuation before the word.
pub fn lead_of(text: &str) -> &str {
    &text[..text.len() - text.trim_start_matches(is_punctuation).len()]
}

/// The punctuation after the word.
pub fn tail_of(text: &str) -> &str {
    &text[text.trim_end_matches(is_punctuation).len()..]
}

/// A word with the punctuation around it, or a line break.
#[derive(Debug, Clone)]
pub struct Chunk {
    pub text: String,
    /// [`word_of`] the text, empty for a line break. The steps change only
    /// capitals and punctuation, so it stays true.
    pub word: String,
}

impl Chunk {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            word: word_of(text),
        }
    }

    pub fn line_break(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            word: String::new(),
        }
    }

    pub fn is_line_break(&self) -> bool {
        self.text.starts_with('\n')
    }

    pub fn tail(&self) -> &str {
        tail_of(&self.text)
    }

    /// Whether the word starts with a capital.
    pub fn is_capital(&self) -> bool {
        self.text
            .trim_start_matches(is_punctuation)
            .starts_with(char::is_uppercase)
    }

    pub fn capitalize(&mut self) {
        if let Some((at, first)) = self.text.char_indices().find(|(_, c)| c.is_alphabetic()) {
            let capital: String = first.to_uppercase().collect();
            self.text.replace_range(at..at + first.len_utf8(), &capital);
        }
    }

    /// Whether what follows this starts a sentence.
    pub fn ends_sentence(&self) -> bool {
        self.is_line_break() || ends_sentence(&self.text)
    }
}

/// Whether a sentence ends with this word.
pub fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(|c| is_quote(c) || c == ')')
        .ends_with(SENTENCE_END)
}

/// Whether the chunk at `at` starts a sentence.
pub fn starts_sentence(chunks: &[Chunk], at: usize) -> bool {
    at == 0 || chunks[at - 1].ends_sentence()
}
