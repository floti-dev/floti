//! The model's list of tokens: a token and its number a line, from 0 on, and
//! last the blank one.

/// Whether `list` is whole. sherpa-onnx would end the program for one that is
/// not, without a word to the host.
pub fn whole(list: &str) -> bool {
    let mut last = "";
    for (number, line) in list.lines().enumerate() {
        match line.rsplit_once(' ') {
            Some((token, given)) if given.parse() == Ok(number) => last = token,
            _ => return false,
        }
    }
    last == "<blk>" && list.ends_with('\n')
}

#[cfg(test)]
mod tests {
    use super::whole;

    const LIST: &str = "<unk> 0\n▁and 1\n▁Ber 2\nlin 3\n▁ 4\n▁été 5\n<blk> 6\n";

    #[test]
    fn a_list_that_is_cut_off_anywhere_or_damaged_is_not_whole() {
        assert!(whole(LIST));
        for (end, _) in LIST.char_indices() {
            assert!(!whole(&LIST[..end]), "cut at {end}");
        }
        assert!(!whole(&LIST.replace("lin 3", "lin 7")));
        assert!(!whole(&LIST.replace("lin 3\n", "")));
        assert!(!whole("x\n"));
    }
}
