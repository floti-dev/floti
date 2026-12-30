//! What the model is likely to write next, when it mostly writes the text of
//! the prompt again: the next piece of that text. Reading it along with the
//! last token costs little more than that token alone.

/// The fewest and the most tokens guessed at once.
const FEWEST: usize = 4;
pub const MOST: usize = 16;
/// How far ahead a single token is looked for.
const NEAR: usize = 8;

/// Where in the source the writing is.
pub struct Draft<'a, T> {
    source: &'a [T],
    last: Option<T>,
    ahead: usize,
    length: usize,
}

impl<'a, T: Copy + PartialEq> Draft<'a, T> {
    pub fn new(source: &'a [T]) -> Self {
        Self {
            source,
            last: None,
            ahead: 0,
            length: FEWEST,
        }
    }

    /// `token` was written. It goes on past the same two tokens nearest to
    /// where it was, else past the same one if that comes soon, else where it
    /// was.
    pub fn wrote(&mut self, token: T) {
        let pair = self.last.replace(token).and_then(|last| {
            let pairs = self.source.windows(2).enumerate();
            pairs
                .filter(|(_, pair)| *pair == [last, token])
                .map(|(at, _)| at + 2)
                .min_by_key(|place| place.abs_diff(self.ahead + 1))
        });
        let near = || {
            let near = self.source.iter().skip(self.ahead).take(NEAR);
            Some(self.ahead + near.take_while(|each| **each != token).count() + 1)
                .filter(|place| self.source.get(place - 1) == Some(&token))
        };
        if let Some(place) = pair.or_else(near) {
            self.ahead = place;
        }
    }

    /// The guess after that, longer once the whole of the last one was right.
    pub fn next(&mut self, all_right: bool) -> &'a [T] {
        self.length = if all_right {
            MOST.min(self.length * 2)
        } else {
            FEWEST
        };
        let rest = &self.source[self.ahead.min(self.source.len())..];
        &rest[..rest.len().min(self.length)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(source: &str, written: &str) -> String {
        let source: Vec<char> = source.chars().collect();
        let mut draft = Draft::new(&source);
        written.chars().for_each(|each| draft.wrote(each));
        draft.next(false).iter().collect()
    }

    #[test]
    fn it_goes_on_where_the_text_does() {
        assert_eq!(after("abcdefgh", ""), "abcd");
        assert_eq!(after("abcdefgh", "ab"), "cdef");
        // A token left out, and one put in.
        assert_eq!(after("abcdefgh", "abd"), "efgh");
        assert_eq!(after("abcdefgh", "abX"), "cdef");
        // The same two twice: the nearer.
        assert_eq!(after("ab12345ab678", "ab12345ab"), "678");
        assert_eq!(after("abcd", "abcd"), "");
        assert_eq!(after("", "ab"), "");
        // One far ahead is somebody else's.
        assert_eq!(after("abcdefghijklm", "am"), "bcde");
    }

    #[test]
    fn a_guess_grows_while_it_is_right() {
        let source: Vec<u32> = (0..100).collect();
        let mut draft = Draft::new(&source);
        let lengths = [true, true, true, false].map(|right| draft.next(right).len());
        assert_eq!(lengths, [8, 16, 16, 4]);
    }
}
