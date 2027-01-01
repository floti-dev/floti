//! The speech model, a Parakeet TDT: what makes frames of the sound's bands,
//! what makes sense of them, and the two that find the words in that.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ort::session::{RunOptions, Session, SessionInputValue};
use ort::value::{DynValue, Tensor, TensorRef};

use crate::engine::Stop;
use crate::engine::features::{BANDS, Bands, Features};
use crate::engine::greedy::{Joint, greedy, highest};
use crate::engine::parts::fit_together;
use crate::engine::sound::{MOST, RATE};
use crate::engine::tokens::{self, Tokens};
use crate::pages::{Pages, Seen};
use crate::runtime::{self, For, Runtime};

pub const FRONTEND: &str = "frontend.onnx";
pub const DECODER: &str = "decoder.int8.onnx";
pub const JOINER: &str = "joiner.int8.onnx";
pub const TOKENS: &str = "tokens.txt";

/// What the encoder's parts are given, and what comes out of them.
const HIDDEN: &str = "hidden";
const LENGTH: &str = "length";
const ENCODED: &str = "outputs";
const ENCODED_LENGTH: &str = "encoded_lengths";

/// The fewest samples it is given, a tenth of a second.
const FEWEST: usize = RATE / 10;

/// Numbers in a frame that the front end gives, and in one of the encoder.
const WIDE: usize = 1024;

/// Frames of the front end's answer that are worked out at once. More need more
/// memory and no less time.
const PART: usize = 16;

/// Frames of bands in one of the front end.
const STEP: usize = 8;

/// What the decoder keeps of the tokens before, twice: its layers and their width.
const STATE: [usize; 3] = [2, 1, 640];

pub struct Speech {
    features: Features,
    frontend: Session,
    /// Its parts, in their order, and where the weights of each are.
    encoder: Vec<(Session, Pages)>,
    decoder: Session,
    joiner: Session,
    /// Of all but the encoder.
    pages: Pages,
    tokens: Tokens,
}

impl Speech {
    /// Loads the graphs from `graphs`, and `encoder` are the names of its parts.
    pub fn load(
        runtime: &Runtime,
        graphs: &Path,
        encoder: &[String],
        tokens: Tokens,
        threads: usize,
        seen: &mut Seen,
    ) -> ort::Result<Self> {
        let load = |name: &str, threads| runtime.load(&graphs.join(name), threads, For::Speech);
        let part = |name: &String| Ok((load(name, threads)?, seen.new_ones()));
        let encoder = encoder
            .iter()
            .map(part)
            .collect::<ort::Result<Vec<(Session, Pages)>>>()?;
        let names = encoder.iter().map(|(part, _)| {
            let named = |name: &str| name.to_owned();
            (
                part.inputs().iter().map(|one| named(one.name())).collect(),
                part.outputs().iter().map(|one| named(one.name())).collect(),
            )
        });
        if !fit_together(&[HIDDEN, LENGTH], names, &[ENCODED, ENCODED_LENGTH]) {
            return Err(ort::Error::new("a part of the encoder is missing"));
        }
        Ok(Self {
            features: Features::new(),
            frontend: load(FRONTEND, threads)?,
            encoder,
            // So small that a second thread only costs.
            decoder: load(DECODER, 1)?,
            joiner: load(JOINER, 1)?,
            pages: seen.new_ones(),
            tokens,
        })
    }

    /// It has nothing to do for a while.
    pub fn rest(&self) {
        self.pages.let_go();
    }

    /// What is said in `sound`. `None` when the model failed or `stop` was asked.
    pub fn hear(&mut self, sound: &[f32], stop: &Stop) -> Option<String> {
        // The model knows no place after its 32nd second, and the runtime would
        // end the program over one.
        if sound.len() > MOST {
            return None;
        }
        let mut longer = Vec::new();
        let sound = if sound.len() < FEWEST {
            longer.extend_from_slice(sound);
            longer.resize(FEWEST, 0.0);
            &longer
        } else {
            sound
        };
        // The weights of the encoder's first two parts are asked for while the
        // front end runs.
        self.ask(0, stop);
        self.ask(1, stop);
        let bands = self.features.of(sound);
        let hidden = self.frames(&bands, stop)?;
        let (encoded, frames) = self.encode(hidden, halved(bands.valid), stop)?;
        let blank = self.tokens.blank();
        let mut words = Words {
            decoder: &mut self.decoder,
            joiner: &mut self.joiner,
            encoded: &encoded,
            wide: encoded.len() / WIDE,
            states: [
                vec![0.0; STATE.iter().product()],
                vec![0.0; STATE.iter().product()],
            ],
            decoded: Vec::new(),
            blank,
        };
        Some(self.tokens.text(&greedy(&mut words, frames, blank, stop)?))
    }

    /// Asks early for the weights of part `number` of the encoder, if there is
    /// one and the text is still wanted.
    fn ask(&self, number: usize, stop: &Stop) {
        if let Some((_, pages)) = self.encoder.get(number)
            && !stop.is_asked()
        {
            pages.ask();
        }
    }

    /// The front end's frames. It is given parts with a frame more on both
    /// sides, which gives the same as all at once.
    fn frames(&mut self, bands: &Bands, stop: &Stop) -> Option<Vec<f32>> {
        let total = halved(bands.frames);
        let mut frames = Vec::with_capacity(total * WIDE);
        let mut part = Vec::new();
        for at in (0..total).step_by(PART) {
            let end = (at + PART).min(total);
            let first = STEP * at.saturating_sub(1);
            let last = (STEP * (end + 1)).min(bands.frames);
            part.clear();
            for band in bands.values.chunks_exact(bands.frames) {
                part.extend_from_slice(&band[first..last]);
            }
            let wide = last - first;
            let valid = [bands.valid.saturating_sub(first).min(wide) as i64];
            let inputs = ort::inputs![
                "audio_signal" => TensorRef::from_array_view(([1, BANDS, wide], &*part)).ok()?,
                "length" => TensorRef::from_array_view(([1_usize], &valid[..])).ok()?,
            ];
            let options = Arc::new(runtime::run_and_give_back().ok()?);
            let hidden = ending(stop, &options, || {
                self.frontend.run_with_options(inputs, &*options).ok()
            })?;
            let (_, hidden) = hidden[0].try_extract_tensor::<f32>().ok()?;
            let before = usize::from(at > 0);
            frames.extend_from_slice(hidden.get(before * WIDE..(before + end - at) * WIDE)?);
        }
        Some(frames)
    }

    /// What the encoder makes of them, number by number, and how many frames of it are sound.
    fn encode(&mut self, hidden: Vec<f32>, valid: usize, stop: &Stop) -> Option<(Vec<f32>, usize)> {
        let hidden = Tensor::from_array(([1, hidden.len() / WIDE, WIDE], hidden)).ok()?;
        let valid = Tensor::from_array(([1_usize], vec![valid as i64])).ok()?;
        // By its name, as each part takes what it needs of all those before it.
        let mut made: HashMap<String, DynValue> = HashMap::from([
            (HIDDEN.to_owned(), hidden.into_dyn()),
            (LENGTH.to_owned(), valid.into_dyn()),
        ]);
        for at in 0..self.encoder.len() {
            let (part, pages) = &mut self.encoder[at];
            let inputs: Option<Vec<_>> = part
                .inputs()
                .iter()
                .map(|input| {
                    let name = input.name();
                    Some((name.to_owned(), SessionInputValue::from(made.get(name)?)))
                })
                .collect();
            let inputs = inputs?;
            let options = Arc::new(runtime::run_and_give_back().ok()?);
            let gives = ending(stop, &options, || {
                part.run_with_options(inputs, &*options).ok()
            });
            // So there is never more than one part of it in memory.
            pages.let_go();
            let gives = gives?.into_iter();
            made.extend(gives.map(|(name, value)| (name.to_owned(), value)));
            // The one after the next, whose own were asked for before it.
            self.ask(at + 2, stop);
        }
        let (_, numbers) = made.get(ENCODED)?.try_extract_tensor::<f32>().ok()?;
        let (_, length) = made.get(ENCODED_LENGTH)?.try_extract_tensor::<i64>().ok()?;
        let frames = usize::try_from(*length.first()?).ok()?;
        (frames <= numbers.len() / WIDE).then(|| (numbers.to_vec(), frames))
    }
}

/// Does `run`, whose options are given, and ends it when `stop` is asked.
fn ending<T>(stop: &Stop, options: &Arc<RunOptions>, run: impl FnOnce() -> Option<T>) -> Option<T> {
    let options = Arc::clone(options);
    // It ends between two steps of the graph.
    stop.while_at(move || drop(options.terminate()), run)
}

/// How many frames are left of so many: the front end halves them three times.
fn halved(frames: usize) -> usize {
    (0..3).fold(frames, |frames, _| frames.div_ceil(2))
}

/// The list of a model's tokens, or `None` when it is damaged.
pub fn tokens(folder: &Path) -> Option<Tokens> {
    tokens::read(&std::fs::read_to_string(folder.join(TOKENS)).ok()?)
}

struct Words<'a> {
    decoder: &'a mut Session,
    joiner: &'a mut Session,
    encoded: &'a [f32],
    /// Frames in `encoded`, which has one number of all of them after the other.
    wide: usize,
    states: [Vec<f32>; 2],
    /// What the decoder makes of the tokens so far.
    decoded: Vec<f32>,
    blank: usize,
}

impl Joint for Words<'_> {
    fn put(&mut self, token: usize) -> Option<()> {
        let token = [i32::try_from(token).ok()?];
        let after = self
            .decoder
            .run(ort::inputs![
                TensorRef::from_array_view(([1_usize, 1], &token[..])).ok()?,
                TensorRef::from_array_view(([1_usize], &[1_i32][..])).ok()?,
                TensorRef::from_array_view((STATE, &*self.states[0])).ok()?,
                TensorRef::from_array_view((STATE, &*self.states[1])).ok()?,
            ])
            .ok()?;
        // The second says only how many tokens there were.
        let [decoded, one, two] =
            [0, 2, 3].map(|at| Some(after[at].try_extract_tensor::<f32>().ok()?.1.to_vec()));
        (self.decoded, self.states) = (decoded?, [one?, two?]);
        Some(())
    }

    fn likeliest(&mut self, frame: usize) -> Option<(usize, usize)> {
        let numbers: Vec<f32> = self
            .encoded
            .iter()
            .skip(frame)
            .step_by(self.wide)
            .copied()
            .collect();
        let scores = self
            .joiner
            .run(ort::inputs![
                "encoder_outputs" => TensorRef::from_array_view(([1, WIDE, 1], &*numbers)).ok()?,
                "decoder_outputs" => TensorRef::from_array_view(([1, STATE[2], 1], &*self.decoded)).ok()?,
            ])
            .ok()?;
        let (_, scores) = scores[0].try_extract_tensor::<f32>().ok()?;
        let (tokens, lasts) = scores.split_at_checked(self.blank + 1)?;
        (!lasts.is_empty()).then(|| (highest(tokens), highest(lasts)))
    }
}
