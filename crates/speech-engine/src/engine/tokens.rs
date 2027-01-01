//! The model's list of tokens: a token and its number a line, from 0 on, and
//! last the blank one.

/// What stands for the space before a word.
const SPACE: char = '\u{2581}';

pub struct Tokens(Vec<String>);

/// Reads `list`, or gives `None` when it is not whole.
pub fn read(list: &str) -> Option<Tokens> {
    if !list.ends_with('\n') {
        return None;
    }
    let tokens = list.lines().enumerate().map(|(number, line)| {
        let (token, given) = line.rsplit_once(' ')?;
        (given.parse() == Ok(number)).then(|| token.replace(SPACE, " "))
    });
    let tokens: Vec<String> = tokens.collect::<Option<_>>()?;
    (tokens.last()? == "<blk>").then_some(Tokens(tokens))
}

impl Tokens {
    /// The number of the one for nothing.
    pub fn blank(&self) -> usize {
        self.0.len() - 1
    }

    /// The text that `found` are, with one space between two words.
    pub fn text(&self, found: &[usize]) -> String {
        let text: String = found.iter().map(|&token| self.0[token].as_str()).collect();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::read;

    const LIST: &str = "<unk> 0\n▁and 1\n▁Ber 2\nlin 3\n▁ 4\n▁été 5\n<blk> 6\n";

    #[test]
    fn a_list_that_is_cut_off_anywhere_or_damaged_is_not_whole() {
        assert!(read(LIST).is_some());
        for (end, _) in LIST.char_indices() {
            assert!(read(&LIST[..end]).is_none(), "cut at {end}");
        }
        assert!(read(&LIST.replace("lin 3", "lin 7")).is_none());
        assert!(read(&LIST.replace("lin 3\n", "")).is_none());
        assert!(read("x\n").is_none());
    }

    #[test]
    fn a_word_is_its_tokens_up_to_the_next_space() {
        let tokens = read(LIST).unwrap();
        assert_eq!(tokens.blank(), 6);
        assert_eq!(tokens.text(&[1, 2, 3, 4, 5]), "and Berlin été");
        assert_eq!(tokens.text(&[3, 4, 3]), "lin lin");
        assert_eq!(tokens.text(&[]), "");
    }
}
