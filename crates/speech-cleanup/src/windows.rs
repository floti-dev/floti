//! Cuts a text that is longer than a tagger takes at once.

/// A piece of a text, in places of its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// The first word the tagger is given.
    pub start: usize,
    /// Its answers count up to here: the next piece answers for the rest.
    pub until: usize,
    /// The first word it is not given.
    pub end: usize,
}

/// Cuts a long text where sentences end. `lengths` is what each word takes of
/// the `most` a tagger can be given, and `ends` whether a sentence ends with it.
///
/// Each piece begins up to `back` before the last one's end, so that a "scratch
/// that" at the seam still sees the sentence it takes back.
pub fn windows(lengths: &[usize], ends: &[bool], most: usize, back: usize) -> Vec<Window> {
    // Whether a sentence ends just before the word at `at`, which is not the first.
    let begins_one = |at: usize| ends.get(at - 1).copied().unwrap_or(false);
    let mut pieces: Vec<Window> = Vec::new();
    let mut start = 0;
    while start < lengths.len() {
        let (mut size, mut end) = (0, start);
        while end < lengths.len() && size + lengths[end] <= most {
            size += lengths[end];
            end += 1;
        }
        // One word longer than a whole piece.
        end = end.max(start + 1);
        if end < lengths.len() {
            let half = start + (end - start) / 2;
            let cut = (half + 1..=end).rev().find(|&at| begins_one(at));
            end = cut.unwrap_or(end);
        }
        if let Some(last) = pieces.last_mut() {
            last.until = start;
        }
        pieces.push(Window {
            start,
            until: end,
            end,
        });
        if end >= lengths.len() {
            break;
        }
        let (mut size, mut begin) = (0, end);
        while begin > start + 1 && size + lengths[begin - 1] <= back {
            begin -= 1;
            size += lengths[begin];
        }
        // From a sentence's start, where one is within reach.
        let begin = (begin..end).find(|&at| at > 0 && begins_one(at));
        start = begin.filter(|&begin| begin > start).unwrap_or(end);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(count: usize, ends: &[usize], most: usize, back: usize) -> Vec<(usize, usize, usize)> {
        let ends: Vec<bool> = (0..count).map(|at| ends.contains(&at)).collect();
        windows(&vec![1; count], &ends, most, back)
            .into_iter()
            .map(|window| (window.start, window.until, window.end))
            .collect()
    }

    #[test]
    fn a_text_that_fits_is_one_piece_and_no_text_is_none() {
        assert_eq!(cut(5, &[], 10, 3), [(0, 5, 5)]);
        assert_eq!(cut(0, &[], 10, 3), []);
    }

    #[test]
    fn a_piece_ends_with_a_sentence_and_the_next_begins_with_one_before_it() {
        // Sentences of the words 0-3, 4-6 and 7-11.
        assert_eq!(cut(12, &[3, 6, 11], 9, 4), [(0, 4, 7), (4, 12, 12)]);
    }

    #[test]
    fn without_a_sentence_end_the_pieces_follow_each_other() {
        assert_eq!(cut(10, &[], 4, 2), [(0, 4, 4), (4, 8, 8), (8, 10, 10)]);
    }

    #[test]
    fn a_word_longer_than_a_piece_is_one_alone() {
        let pieces = windows(&[9, 1], &[false, false], 4, 2);
        assert_eq!(pieces.len(), 2);
        assert_eq!((pieces[0].start, pieces[0].end), (0, 1));
    }
}
