//! Which words are ordinary English, and so never taken for a misspelled name.

/// One word on each line, in the order of their bytes. Made from SCOWL
/// 2020.12.07 (<http://wordlist.aspell.net/>): its lists `english-words`,
/// `american-words`, `british-words`, `british_z-words` and
/// `english-contractions` up to size 50 and `english-upper` up to size 35, in
/// lower case, without the forms in 's. Size 50 is the first that has
/// "tracker". Its names of people and products are left out, for they are what
/// a user's names look like. `third-party/scowl.txt` is its licence, which the
/// third-party notices carry.
const LIST: &str = include_str!("ordinary-words.txt");

/// Words that are missing in the list: of this work, newer than it, or rare.
const NEWER: &[&str] = &[
    "app", "async", "backend", "codebase", "codec", "codecs", "config", "configs", "dropdown",
    "floaty", "frontend", "repo", "repos", "todo", "todos", "wifi",
];

/// Whether every piece of the word is ordinary, or has no letter in it.
/// `word` is as [`word_of`](crate::chunk::word_of) gives it.
pub fn is_ordinary(word: &str) -> bool {
    let word = word.strip_suffix("'s").unwrap_or(word);
    word.split(['-', '/']).all(|piece| {
        !piece.contains(char::is_alphabetic) || is_listed(piece) || NEWER.contains(&piece)
    })
}

/// Looks the word up in the list as it is, which costs no memory and no start.
fn is_listed(word: &str) -> bool {
    let (list, word) = (LIST.as_bytes(), word.as_bytes());
    let (mut low, mut high) = (0, list.len());
    // Both are always the start of a line, or the list's end.
    while low < high {
        let middle = low + (high - low) / 2;
        let start = list[low..middle]
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(low, |at| low + at + 1);
        let end = list[middle..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(list.len(), |at| middle + at);
        match list[start..end].cmp(word) {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => low = (end + 1).min(list.len()),
            std::cmp::Ordering::Greater => high = start,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_list_is_found_and_nothing_else() {
        assert!(LIST.lines().is_sorted());
        assert!(LIST.lines().all(is_listed));
        for word in ["", "zzz", "aaaa", "trackr", "tracke", "tailscale", "\n"] {
            assert!(!is_listed(word), "{word:?}");
        }
    }

    #[test]
    fn a_word_is_ordinary_by_its_pieces() {
        for word in [
            "tracker",
            "it's",
            "don't",
            "john's",
            "well-known",
            "and/or",
            "3.6",
            "app",
        ] {
            assert!(is_ordinary(word), "{word}");
        }
        for word in ["trackr", "floti-app", "v2", "claude"] {
            assert!(!is_ordinary(word), "{word}");
        }
    }
}
