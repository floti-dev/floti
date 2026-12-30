//! Parakeet through ONNX Runtime alone. What sherpa-onnx does around the model
//! is done here: the sound's features, and the decoding of the transducer.

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;

use ort::session::Session;
use ort::value::Tensor;
use realfft::{RealFftPlanner, RealToComplex};

use crate::{Error, Speech};

const RATE: u32 = 16_000;
/// Samples from one frame to the next, in a frame, and in its transform.
const SHIFT: usize = 160;
const FRAME: usize = 400;
const FFT: usize = 512;
const MELS: usize = 128;
const HIGHEST_HZ: f64 = 7600.0;
/// What the encoder gives for each frame, and the decoder's state.
const ENCODED: usize = 1024;
const LAYERS: usize = 2;
const HIDDEN: usize = 640;
/// So many tokens at one place, and it goes on.
const TOKENS_A_FRAME: usize = 5;

struct Features {
    window: Vec<f32>,
    /// For each mel band, the first bin of the transform it takes, and the weights from there.
    bands: Vec<(usize, Vec<f32>)>,
    fft: Arc<dyn RealToComplex<f32>>,
}

/// Slaney's mel scale: a line up to 1000 Hz, a logarithm above.
fn mel(hz: f64) -> f64 {
    if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() * 27.0 / 6.4_f64.ln() }
}

fn hz(mel: f64) -> f64 {
    if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * 6.4_f64.ln() / 27.0).exp() }
}

impl Features {
    fn new() -> Self {
        let turn = 2.0 * PI / (FRAME - 1) as f64;
        let window = (0..FRAME).map(|at| (0.5 - 0.5 * (turn * at as f64).cos()).powf(0.85) as f32).collect();
        let step = mel(HIGHEST_HZ) / (MELS + 1) as f64;
        let band = |band: usize| {
            let [left, centre, right] = [0, 1, 2].map(|more| hz((band + more) as f64 * step));
            let weights = (0..=FFT / 2).map(|bin| {
                let at = bin as f64 * f64::from(RATE) / FFT as f64;
                let weight = ((at - left) / (centre - left)).min((right - at) / (right - centre));
                (weight.max(0.0) * 2.0 / (right - left)) as f32
            });
            let weights: Vec<f32> = weights.collect();
            let first = weights.iter().position(|weight| *weight > 0.0).unwrap_or(0);
            let end = weights.iter().rposition(|weight| *weight > 0.0).map_or(0, |last| last + 1);
            (first, weights[first..end.max(first)].to_vec())
        };
        Self { window, bands: (0..MELS).map(band).collect(), fft: RealFftPlanner::new().plan_fft_forward(FFT) }
    }

    /// One row for each mel band, each brought to mean 0 and deviation 1; and how many frames.
    fn of(&self, samples: &[f32]) -> Result<(Vec<f32>, usize), Error> {
        let frames = (samples.len() + SHIFT / 2) / SHIFT;
        let mut rows = vec![0.0; MELS * frames];
        let mut frame = self.fft.make_input_vec();
        let mut spectrum = self.fft.make_output_vec();
        // Past either end the sound is mirrored.
        let mirrored = |at: isize| {
            let end = samples.len() as isize;
            let at = at.rem_euclid(2 * end);
            samples[at.min(2 * end - 1 - at) as usize]
        };
        for at in 0..frames {
            let start = (at * SHIFT + SHIFT / 2) as isize - (FRAME / 2) as isize;
            frame.fill(0.0);
            let mut before = mirrored(start);
            for (offset, (place, weight)) in frame.iter_mut().zip(&self.window).enumerate() {
                let sample = mirrored(start + offset as isize);
                *place = (sample - 0.97 * before) * weight;
                before = sample;
            }
            self.fft.process(&mut frame, &mut spectrum)?;
            for (band, (first, weights)) in self.bands.iter().enumerate() {
                let energy: f32 = spectrum[*first..].iter().zip(weights).map(|(bin, weight)| bin.norm_sqr() * weight).sum();
                rows[band * frames + at] = (energy + f32::EPSILON / 2.0).ln();
            }
        }
        for row in rows.chunks_exact_mut(frames.max(1)) {
            let mean = row.iter().sum::<f32>() / frames as f32;
            let deviation = (row.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / frames as f32).sqrt();
            row.iter_mut().for_each(|value| *value = (*value - mean) / (deviation + 1e-5));
        }
        Ok((rows, frames))
    }
}

pub struct Parakeet {
    features: Features,
    encoder: Session,
    decoder: Session,
    joiner: Session,
    tokens: Vec<String>,
}

/// What the decoder made of the last token, and its state.
struct Decoded {
    out: Vec<f32>,
    state: [Vec<f32>; 2],
}

fn largest(values: &[f32]) -> usize {
    (0..values.len()).fold(0, |best, at| if values[at] > values[best] { at } else { best })
}

impl Parakeet {
    pub fn load(runtime: &Path, model: &Path, threads: usize) -> Result<Self, Error> {
        let environment = ort::init_from(runtime)?.build()?;
        let session = |name: &str| -> Result<Session, Error> {
            Ok(Session::builder(&environment)?.with_intra_threads(threads)?.commit_from_file(model.join(name))?)
        };
        let tokens = std::fs::read_to_string(model.join("tokens.txt"))?;
        Ok(Self {
            features: Features::new(),
            encoder: session("encoder.int8.onnx")?,
            decoder: session("decoder.int8.onnx")?,
            joiner: session("joiner.int8.onnx")?,
            tokens: tokens.lines().filter_map(|line| Some(line.rsplit_once(' ')?.0.to_owned())).collect(),
        })
    }

    fn decode(&mut self, token: usize, [first, second]: [Vec<f32>; 2]) -> Result<Decoded, Error> {
        let shape = [LAYERS, 1, HIDDEN];
        let out = self.decoder.run(ort::inputs![
            Tensor::from_array(([1_usize, 1], vec![i32::try_from(token)?]))?,
            Tensor::from_array(([1_usize], vec![1_i32]))?,
            Tensor::from_array((shape, first))?,
            Tensor::from_array((shape, second))?,
        ])?;
        let floats = |at: usize| -> Result<Vec<f32>, Error> { Ok(out[at].try_extract_tensor::<f32>()?.1.to_vec()) };
        // The second output is the length.
        Ok(Decoded { out: floats(0)?, state: [floats(2)?, floats(3)?] })
    }
}

impl Speech for Parakeet {
    fn hear(&mut self, rate: u32, samples: &[f32]) -> Result<String, Error> {
        if rate != RATE {
            return Err("only 16 kHz here: sherpa-onnx has a resampler, ONNX Runtime has none".into());
        }
        let (features, frames) = self.features.of(samples)?;
        let (encoded, length) = {
            let out = self.encoder.run(ort::inputs![
                Tensor::from_array(([1, MELS, frames], features))?,
                Tensor::from_array(([1_usize], vec![i64::try_from(frames)?]))?,
            ])?;
            let (shape, rows) = out[0].try_extract_tensor::<f32>()?;
            let length = usize::try_from(shape[2])?;
            let turned = (0..length).flat_map(|at| (0..ENCODED).map(move |row| rows[row * length + at]));
            (turned.collect::<Vec<f32>>(), length)
        };

        let blank = self.tokens.len() - 1;
        let mut decoded = self.decode(blank, [vec![0.0; LAYERS * HIDDEN], vec![0.0; LAYERS * HIDDEN]])?;
        let mut text = String::new();
        let (mut at, mut here) = (0, 0);
        while at < length {
            let (token, mut skip) = {
                let out = self.joiner.run(ort::inputs![
                    Tensor::from_array(([1, ENCODED, 1], encoded[at * ENCODED..][..ENCODED].to_vec()))?,
                    Tensor::from_array(([1, HIDDEN, 1], decoded.out.clone()))?,
                ])?;
                let (tokens, skips) = out[0].try_extract_tensor::<f32>()?.1.split_at(blank + 1);
                (largest(tokens), largest(skips))
            };
            if token != blank {
                text.push_str(&self.tokens[token]);
                decoded = self.decode(token, decoded.state)?;
                here += 1;
            }
            if skip == 0 && (token == blank || here >= TOKENS_A_FRAME) {
                skip = 1;
            }
            if skip > 0 {
                here = 0;
            }
            at += skip;
        }
        Ok(text.replace('▁', " ").trim().to_owned())
    }
}
