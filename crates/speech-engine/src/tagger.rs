//! The model that marks the words: Dettivo's cleanup tagger.

use std::path::Path;

use floti_speech_cleanup::{Tag, windows};
use ort::session::Session;
use ort::value::TensorRef;

use crate::engine::bpe::Bpe;
use crate::engine::marks::{Answer, Rules, Seen, ends_sentence};
use crate::runtime::{For, Runtime};

pub const GRAPH: &str = "cleanup_tagger.int8_compact.onnx";
pub const RULES: &str = "runtime_config.json";
pub const TABLE: &str = "tokens.npz";

/// The most tokens of words it is given at once.
const MOST: usize = 505;

/// So many before a cut are given again with what follows.
const BACK: usize = MOST / 3;

/// Stands for a word of which there are no tokens.
const NONE: i64 = 100;

/// More make it no faster.
const THREADS: usize = 2;

pub struct Tagger {
    rules: Rules,
    tokens: Bpe,
    session: Session,
}

/// The two files beside the graph, or `None` when one is damaged.
pub fn read(folder: &Path) -> Option<(Rules, Bpe)> {
    let rules = Rules::read(&std::fs::read_to_string(folder.join(RULES)).ok()?)?;
    Some((rules, Bpe::read(&std::fs::read(folder.join(TABLE)).ok()?)?))
}

impl Tagger {
    pub fn load(
        runtime: &Runtime,
        graphs: &Path,
        (rules, tokens): (Rules, Bpe),
    ) -> ort::Result<Self> {
        Ok(Self {
            rules,
            tokens,
            session: runtime.load(&graphs.join(GRAPH), THREADS, For::Tagger)?,
        })
    }

    /// A tag for each word of `text`, or `None` when the model failed.
    pub fn mark(&mut self, text: &str) -> Option<Vec<Tag>> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let tokens: Vec<Vec<i64>> = words.iter().map(|word| self.tokens_of(word)).collect();
        let lengths: Vec<usize> = tokens.iter().map(Vec::len).collect();
        let ends: Vec<bool> = words.iter().map(|word| ends_sentence(word)).collect();
        let mut seen = Seen::default();
        for window in windows(&lengths, &ends, MOST, BACK) {
            let given = window.start..window.end;
            let flat = tokens[given.clone()].iter().flatten().copied();
            let ids: Vec<i64> = self
                .rules
                .before
                .into_iter()
                .chain(flat)
                .chain([self.rules.end])
                .collect();
            let all = vec![1_i64; ids.len()];
            let shape = [1, ids.len()];
            let told = self
                .session
                .run(ort::inputs![
                    "input_ids" => TensorRef::from_array_view((shape, &*ids)).ok()?,
                    "attention_mask" => TensorRef::from_array_view((shape, &*all)).ok()?,
                ])
                .ok()?;
            let numbers = |name| Some(told.get(name)?.try_extract_tensor::<f32>().ok()?.1);
            let answer = Answer {
                action: numbers("action_logits")?,
                left: numbers("left_punct_proj")?,
                right: numbers("right_punct_proj")?,
                case: numbers("case_logits")?,
            };
            self.rules.see(
                &mut seen,
                &answer,
                &lengths[given],
                window.until - window.start,
            )?;
        }
        Some(self.rules.tags(&seen))
    }

    fn tokens_of(&self, word: &str) -> Vec<i64> {
        let mut tokens: Vec<i64> = self
            .tokens
            .tokens(word)
            .into_iter()
            .map(i64::from)
            .collect();
        // It takes no more at once, and a longer word is none.
        tokens.truncate(MOST);
        if tokens.is_empty() {
            tokens.push(NONE);
        }
        tokens
    }
}
