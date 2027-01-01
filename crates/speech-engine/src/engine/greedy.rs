//! How words come out of what the encoder made of a sound: frame by frame, the
//! likeliest token each time, and how many frames it lasts.

use super::Stop;

/// The most tokens one frame may have. Without it a noise of which the model
/// makes one token after the other, none of which lasts, would hold it forever.
pub const MOST: usize = 10;

/// What decides on the next token.
pub trait Joint {
    /// Puts a token in, after those before it.
    fn put(&mut self, token: usize) -> Option<()>;

    /// The likeliest token at `frame`, and how many frames it likely lasts.
    fn likeliest(&mut self, frame: usize) -> Option<(usize, usize)>;
}

/// The tokens of `frames` frames, or `None` where the model failed or was told
/// to stop. `blank` is the token for nothing.
pub fn greedy(
    joint: &mut impl Joint,
    frames: usize,
    blank: usize,
    stop: &Stop,
) -> Option<Vec<usize>> {
    let (mut found, mut at, mut here) = (Vec::new(), 0, 0);
    joint.put(blank)?;
    while at < frames {
        if stop.is_asked() {
            return None;
        }
        let (token, mut lasts) = joint.likeliest(at)?;
        if token != blank {
            found.push(token);
            joint.put(token)?;
        }
        here += 1;
        if lasts == 0 && (token == blank || here >= MOST) {
            lasts = 1;
        }
        if lasts > 0 {
            at += lasts;
            here = 0;
        }
    }
    Some(found)
}

/// The place of the highest, the first of those alike.
pub fn highest(scores: &[f32]) -> usize {
    let mut best = 0;
    for (at, score) in scores.iter().enumerate() {
        if *score > scores[best] {
            best = at;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANK: usize = 9;

    /// Says the same of each frame, and counts what it is asked.
    struct Says {
        answers: Vec<(usize, usize)>,
        asked: Vec<usize>,
        put: Vec<usize>,
    }

    impl Says {
        fn new(answers: &[(usize, usize)]) -> Self {
            Self {
                answers: answers.to_vec(),
                asked: vec![],
                put: vec![],
            }
        }
    }

    impl Joint for Says {
        fn put(&mut self, token: usize) -> Option<()> {
            self.put.push(token);
            Some(())
        }

        fn likeliest(&mut self, frame: usize) -> Option<(usize, usize)> {
            self.asked.push(frame);
            let next = self.asked.len() - 1;
            Some(self.answers[next % self.answers.len()])
        }
    }

    #[test]
    fn a_token_is_put_in_and_the_frames_it_lasts_are_left_out() {
        let mut says = Says::new(&[(BLANK, 1), (3, 2), (4, 0), (BLANK, 1)]);
        let found = greedy(&mut says, 5, BLANK, &Stop::default());
        assert_eq!(found, Some(vec![3, 4]));
        assert_eq!(says.asked, [0, 1, 3, 3, 4]);
        assert_eq!(says.put, [BLANK, 3, 4]);
    }

    #[test]
    fn a_frame_has_ten_tokens_at_most_and_a_blank_always_goes_on() {
        let mut says = Says::new(&[(3, 0)]);
        let found = greedy(&mut says, 4, BLANK, &Stop::default()).unwrap();
        assert_eq!(found.len(), 4 * MOST);
        let mut says = Says::new(&[(BLANK, 0)]);
        assert_eq!(greedy(&mut says, 4, BLANK, &Stop::default()), Some(vec![]));
        assert_eq!(says.asked, [0, 1, 2, 3]);
    }

    #[test]
    fn it_ends_when_it_is_told_to_and_when_the_model_fails() {
        let stop = Stop::default();
        stop.ask();
        assert_eq!(greedy(&mut Says::new(&[(3, 1)]), 4, BLANK, &stop), None);
        struct Fails;
        impl Joint for Fails {
            fn put(&mut self, _: usize) -> Option<()> {
                Some(())
            }
            fn likeliest(&mut self, _: usize) -> Option<(usize, usize)> {
                None
            }
        }
        assert_eq!(greedy(&mut Fails, 4, BLANK, &Stop::default()), None);
    }

    #[test]
    fn the_first_of_two_alike_is_the_highest() {
        assert_eq!(highest(&[0.0, 2.0, 2.0, -1.0]), 1);
        assert_eq!(highest(&[f32::NAN, 1.0]), 0);
    }
}
