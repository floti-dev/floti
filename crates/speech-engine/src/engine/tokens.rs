//! The model's list of tokens: a token and its number a line, from 0 on, and
//! last the blank one.

use std::collections::HashSet;

/// The words among the tokens, in lower case only: the common ones of the
/// model's languages, and hardly a name. `None` when `list` is not whole;
/// sherpa-onnx would end the program for that, without a word to the host.
pub fn words(list: &str) -> Option<HashSet<String>> {
    let mut words = HashSet::new();
    let mut last = "";
    for (number, line) in list.lines().enumerate() {
        let (token, given) = line.rsplit_once(' ')?;
        if given.parse() != Ok(number) {
            return None;
        }
        // It begins a word with "▁".
        if let Some(word) = token.strip_prefix('▁')
            && !word.is_empty()
            && word.chars().all(char::is_lowercase)
        {
            words.insert(word.to_owned());
        }
        last = token;
    }
    (last == "<blk>" && list.ends_with('\n')).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::words;

    const LIST: &str = "<unk> 0\n▁and 1\n▁Ber 2\nlin 3\n▁ 4\n▁été 5\n<blk> 6\n";

    #[test]
    fn the_words_are_the_tokens_that_begin_one_in_lower_case() {
        let words = words(LIST).unwrap();
        assert_eq!(words.len(), 2);
        assert!(words.contains("and") && words.contains("été"));
    }

    #[test]
    fn a_list_that_is_cut_off_anywhere_or_damaged_is_none() {
        for (end, _) in LIST.char_indices() {
            assert!(words(&LIST[..end]).is_none(), "cut at {end}");
        }
        assert!(words(&LIST.replace("lin 3", "lin 7")).is_none());
        assert!(words(&LIST.replace("lin 3\n", "")).is_none());
        assert!(words("x\n").is_none());
    }
}
