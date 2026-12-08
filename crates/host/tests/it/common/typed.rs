//! What the typing tests share about the lines a fake agent took.

/// Whether `line`, a line a fake agent logged as taken, is `text`. A child
/// that reads a paste and its submit key in one read takes the key as part of
/// the paste, a line break at its end, and the host's second press of the key
/// submits the text with that break: the turn is still `text`, whole.
pub fn is_line(line: &str, text: &str) -> bool {
    line.strip_suffix('\n').unwrap_or(line) == text
}
