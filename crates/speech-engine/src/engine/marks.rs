//! What the tagger's numbers mean: which words go, which mark stands between
//! two, and where a capital is.
//!
//! The words go by a chain of classes: how likely one class follows another is
//! part of it, so a cue follows what it takes back.

use floti_speech_cleanup::{Case, Kind, Mark, Tag};
use serde_json::Value;

use super::greedy::highest;

/// The place of the class for a word that stays.
const KEEP: usize = 0;

/// What the tagger's `runtime_config.json` says.
pub struct Rules {
    /// Before the words: a beginning, what wrote the text, its language, its style.
    pub before: [i64; 4],
    /// After them.
    pub end: i64,
    kinds: Vec<Kind>,
    cases: Vec<Case>,
    marks: Vec<Option<Mark>>,
    /// From each class to each, and from the beginning and to the end.
    follows: Vec<Vec<f64>>,
    starts: Vec<f64>,
    stops: Vec<f64>,
    /// Of each mark, a weight for each feature of a seam.
    weights: Vec<Vec<f64>>,
    bias: Vec<f64>,
}

/// The model's answer for some tokens, one row after the other.
pub struct Answer<'a> {
    pub action: &'a [f32],
    pub left: &'a [f32],
    pub right: &'a [f32],
    pub case: &'a [f32],
}

/// What was made of the words so far.
#[derive(Default)]
pub struct Seen {
    action: Vec<f32>,
    cases: Vec<Case>,
    marks: Vec<Option<Mark>>,
}

impl Rules {
    /// From the file's text, or `None` when it is damaged or for another model.
    pub fn read(config: &str) -> Option<Self> {
        let told: Value = serde_json::from_str(config).ok()?;
        let number = |path: &str| told.pointer(path)?.as_i64();
        let row = |row: &Value| {
            row.as_array()?
                .iter()
                .map(Value::as_f64)
                .collect::<Option<Vec<_>>>()
        };
        let table = |name: &str| {
            told.get(name)?
                .as_array()?
                .iter()
                .map(row)
                .collect::<Option<Vec<_>>>()
        };
        // What was never seen in training stands as 0, and may not be.
        let allowed = |mut row: Vec<f64>| {
            for each in row.iter_mut().filter(|each| **each == 0.0) {
                *each = f64::NEG_INFINITY;
            }
            row
        };
        let labels = |name: &str| {
            told.get(name)?
                .as_array()?
                .iter()
                .map(Value::as_str)
                .collect::<Option<Vec<_>>>()
        };
        let read = Self {
            before: [
                number("/bos_token_id")?,
                number("/asr_tokens/parakeet")?,
                number("/lang_tokens/en")?,
                number("/style_tokens/prose")?,
            ],
            end: number("/eos_token_id")?,
            kinds: labels("action_labels")?
                .into_iter()
                .map(kind)
                .collect::<Option<_>>()?,
            cases: labels("case_labels")?.into_iter().map(case).collect(),
            marks: labels("punct_labels")?.into_iter().map(mark).collect(),
            follows: table("crf_transitions")?.into_iter().map(allowed).collect(),
            starts: allowed(row(told.get("crf_start")?)?),
            stops: allowed(row(told.get("crf_end")?)?),
            weights: table("punct_pair_weight")?,
            bias: row(told.get("punct_pair_bias")?)?,
        };
        let (classes, marks) = (read.kinds.len(), read.marks.len());
        let whole = read.kinds.first() == Some(&Kind::Keep)
            && !read.cases.is_empty()
            && marks > 0
            && [read.follows.len(), read.starts.len(), read.stops.len()] == [classes; 3]
            && read.follows.iter().all(|row| row.len() == classes)
            && [read.weights.len(), read.bias.len()] == [marks; 2];
        whole.then_some(read)
    }

    /// Adds what `answer` says of the first `count` words of a piece. Its words
    /// have so many tokens each, after those of [`Self::before`]. `None` when
    /// the answer has another shape.
    pub fn see(
        &self,
        seen: &mut Seen,
        answer: &Answer,
        lengths: &[usize],
        count: usize,
    ) -> Option<()> {
        let rows = self.before.len() + lengths.iter().sum::<usize>() + 1;
        let row = |of: &[f32], at: usize| {
            let wide = of.len() / rows;
            of.get(at * wide..(at + 1) * wide).map(<[f32]>::to_vec)
        };
        let shaped = answer.action.len() == rows * self.kinds.len()
            && answer.case.len() == rows * self.cases.len()
            && answer.left.len() == answer.right.len()
            && answer.left.len().is_multiple_of(rows);
        if !shaped {
            return None;
        }
        let mut first = self.before.len();
        for length in &lengths[..count] {
            // The next word's first, or the end of the text.
            let next = first + length;
            seen.action.extend(row(answer.action, first)?);
            seen.cases
                .push(self.cases[highest(&row(answer.case, first)?)]);
            // A seam joins the end of a word with the start of the next.
            let (left, right) = (row(answer.left, next - 1)?, row(answer.right, next)?);
            let scores: Vec<f32> = self
                .weights
                .iter()
                .zip(&self.bias)
                // The features that are described nowhere have weights after these. They are
                // small beside the scores, so they are left at nothing.
                .map(|(weights, bias)| {
                    let features = left.iter().chain(&right).map(|&each| f64::from(each));
                    (features.zip(weights).map(|(a, b)| a * b).sum::<f64>() + bias) as f32
                })
                .collect();
            seen.marks.push(self.marks[highest(&scores)]);
            first = next;
        }
        Some(())
    }

    /// A tag for each word that was seen.
    pub fn tags(&self, seen: &Seen) -> Vec<Tag> {
        let action: Vec<&[f32]> = seen.action.chunks_exact(self.kinds.len()).collect();
        let classes = self.path(&action);
        let words = classes
            .into_iter()
            .zip(action)
            .zip(&seen.cases)
            .zip(&seen.marks);
        words
            .map(|(((class, scores), case), mark)| Tag {
                kind: self.kinds[class],
                sure: 1.0 - share(scores, KEEP),
                case: *case,
                mark: *mark,
            })
            .collect()
    }

    /// The likeliest chain of classes.
    fn path(&self, action: &[&[f32]]) -> Vec<usize> {
        let Some((first, rest)) = action.split_first() else {
            return Vec::new();
        };
        let add = |a: &[f64], b: &[f32]| {
            a.iter()
                .zip(b)
                .map(|(a, &b)| a + f64::from(b))
                .collect::<Vec<_>>()
        };
        let mut score = add(&self.starts, first);
        let mut came = Vec::with_capacity(rest.len());
        for scores in rest {
            let (from, best): (Vec<usize>, Vec<f64>) = (0..score.len())
                .map(|to| {
                    best(
                        score
                            .iter()
                            .zip(&self.follows)
                            .map(|(score, row)| score + row[to]),
                    )
                })
                .unzip();
            came.push(from);
            score = add(&best, scores);
        }
        let (mut at, _) = best(score.iter().zip(&self.stops).map(|(a, b)| a + b));
        let mut path = vec![at];
        for from in came.iter().rev() {
            at = from[at];
            path.push(at);
        }
        path.reverse();
        path
    }
}

/// The place of the highest and itself, the first of those alike.
fn best(scores: impl Iterator<Item = f64>) -> (usize, f64) {
    let first = (0, f64::NEG_INFINITY);
    scores.enumerate().fold(
        first,
        |best, each| if each.1 > best.1 { each } else { best },
    )
}

/// The share of the class at `at`, where all together are 1.
fn share(scores: &[f32], at: usize) -> f32 {
    let most = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let weight = |score: f32| f64::from(score - most).exp();
    (weight(scores[at]) / scores.iter().copied().map(weight).sum::<f64>()) as f32
}

/// A class is a place in a span and what the span is, as in `B_CUE`.
fn kind(label: &str) -> Option<Kind> {
    Some(match label.rsplit('_').next()? {
        "KEEP" => Kind::Keep,
        "OPENER" => Kind::Opener,
        "FILLER" => Kind::Filler,
        "RESTART" => Kind::Restart,
        "REPARANDUM" => Kind::TakenBack,
        "CUE" => Kind::Cue,
        _ => return None,
    })
}

fn case(label: &str) -> Case {
    match label {
        "CAP_FIRST" => Case::Capital,
        "LOWER_FIRST" => Case::Lower,
        "ALL_CAPS" => Case::AllCapitals,
        _ => Case::AsIs,
    }
}

/// A new line and a bullet leave the mark there is.
fn mark(label: &str) -> Option<Mark> {
    Some(match label {
        "STRIP_PUNCT" => Mark::Strip,
        "SET_COMMA" => Mark::Comma,
        "SET_PERIOD" => Mark::Period,
        "SET_QUESTION" => Mark::Question,
        "SET_EXCLAMATION" => Mark::Exclamation,
        "SET_COLON" => Mark::Colon,
        _ => return None,
    })
}

/// Whether a sentence ends with `word`, where a long text may be cut.
pub fn ends_sentence(word: &str) -> bool {
    word.trim_end_matches(['"', '\'', ')', '”'])
        .ends_with(['.', '?', '!'])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three classes, of which a cue never begins a text and only follows what it takes back.
    const CONFIG: &str = r#"{"bos_token_id": 2, "eos_token_id": 1, "asr_tokens": {"parakeet": 8},
        "lang_tokens": {"en": 11}, "style_tokens": {"prose": 19},
        "action_labels": ["KEEP", "B_REPARANDUM", "B_CUE"], "case_labels": ["KEEP_RAW", "CAP_FIRST"],
        "punct_labels": ["KEEP_RAW", "SET_COMMA", "SET_PERIOD"],
        "crf_transitions": [[0.1, 0.1, 0.0], [0.1, 0.1, 0.1], [0.1, 0.1, 0.0]],
        "crf_start": [0.1, 0.1, 0.0], "crf_end": [0.1, 0.0, 0.1],
        "punct_pair_weight": [[0, 0, 9], [1, 0, 9], [0, 1, 9]], "punct_pair_bias": [0.5, 0, 0]}"#;

    /// An answer whose rows are the four tokens before, the words' and the end.
    fn seen(
        rules: &Rules,
        rows: &[([f32; 3], f32, f32, [f32; 2])],
        lengths: &[usize],
        count: usize,
    ) -> Seen {
        let mut seen = Seen::default();
        let answer = Answer {
            action: &rows.iter().flat_map(|row| row.0).collect::<Vec<_>>(),
            left: &rows.iter().map(|row| row.1).collect::<Vec<_>>(),
            right: &rows.iter().map(|row| row.2).collect::<Vec<_>>(),
            case: &rows.iter().flat_map(|row| row.3).collect::<Vec<_>>(),
        };
        rules.see(&mut seen, &answer, lengths, count).unwrap();
        seen
    }

    const NONE: ([f32; 3], f32, f32, [f32; 2]) = ([0.0; 3], 0.0, 0.0, [0.0; 2]);

    #[test]
    fn a_word_is_read_at_its_first_token_and_a_seam_at_both_its_sides() {
        let rules = Rules::read(CONFIG).unwrap();
        assert_eq!((rules.before, rules.end), ([2, 8, 11, 19], 1));
        // A word of two tokens and one of one.
        let rows = [
            NONE,
            NONE,
            NONE,
            NONE,
            ([5.0, 0.0, 0.0], 9.0, 9.0, [0.0, 1.0]),
            ([0.0, 9.0, 0.0], 2.0, 0.0, [9.0, 0.0]),
            ([5.0, 0.0, 0.0], 0.0, 1.0, [1.0, 0.0]),
            ([0.0; 3], 0.0, 3.0, [0.0; 2]),
        ];
        let tags = rules.tags(&seen(&rules, &rows, &[2, 1], 2));
        assert_eq!(tags.len(), 2);
        assert_eq!(
            (tags[0].kind, tags[0].case, tags[0].mark),
            (Kind::Keep, Case::Capital, Some(Mark::Comma))
        );
        assert_eq!(
            (tags[1].kind, tags[1].case, tags[1].mark),
            (Kind::Keep, Case::AsIs, Some(Mark::Period))
        );
        // 2 of e^5 + 2.
        assert!((tags[0].sure - 0.0133).abs() < 1e-3, "{}", tags[0].sure);
        // Of a piece whose last words the next one answers for.
        assert_eq!(rules.tags(&seen(&rules, &rows, &[2, 1], 1)).len(), 1);
    }

    #[test]
    fn a_cue_comes_only_after_what_it_takes_back() {
        let rules = Rules::read(CONFIG).unwrap();
        let word = |keep, back, cue| ([keep, back, cue], 0.0, 0.0, [0.0; 2]);
        let mut rows = vec![NONE; 4];
        // Alone, the first would be kept and the second a cue.
        rows.extend([word(1.0, 0.9, 0.0), word(0.0, 0.0, 5.0), NONE]);
        let tags = rules.tags(&seen(&rules, &rows, &[1, 1], 2));
        assert_eq!(
            tags.iter().map(|tag| tag.kind).collect::<Vec<_>>(),
            [Kind::TakenBack, Kind::Cue]
        );
        // And never as the first word.
        let mut rows = vec![NONE; 4];
        rows.extend([word(0.0, 0.0, 5.0), NONE]);
        assert_eq!(
            rules.tags(&seen(&rules, &rows, &[1], 1))[0].kind,
            Kind::Keep
        );
        assert!(rules.tags(&Seen::default()).is_empty());
    }

    #[test]
    fn a_damaged_file_and_an_answer_of_another_shape_are_none() {
        assert!(Rules::read(&CONFIG[..CONFIG.len() - 1]).is_none());
        assert!(Rules::read(&CONFIG.replace("B_CUE", "B_OTHER")).is_none());
        assert!(Rules::read(&CONFIG.replace("[0.1, 0.1, 0.1], ", "")).is_none());
        let rules = Rules::read(CONFIG).unwrap();
        let answer = Answer {
            action: &[0.0; 17],
            left: &[0.0; 6],
            right: &[0.0; 6],
            case: &[0.0; 12],
        };
        assert!(rules.see(&mut Seen::default(), &answer, &[1], 1).is_none());
    }

    #[test]
    fn a_sentence_ends_with_its_mark_whatever_closes_after_it() {
        for word in ["end.", "what?\")", "no!”"] {
            assert!(ends_sentence(word), "{word}");
        }
        for word in ["end", "then,", ""] {
            assert!(!ends_sentence(word), "{word}");
        }
    }
}
