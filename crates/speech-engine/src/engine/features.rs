//! What the speech model takes in place of the sound: how much there is of each
//! of 128 pitches, every 10 ms, as the feature extractor of NVIDIA's model card
//! works it out.

use std::f64::consts::PI;

use super::sound::RATE;

/// The pitches of a frame.
pub const BANDS: usize = 128;

/// Samples from one frame to the next.
const HOP: usize = 160;

/// Samples a frame looks at, in the middle of the [`SIZE`] that are transformed.
const WIDE: usize = 400;
const SIZE: usize = 512;
const HALF: usize = SIZE / 2;

/// How much of the sample before is taken off each, which makes high ones louder.
const EMPHASIS: f32 = 0.97;

pub struct Features {
    window: [f64; SIZE],
    /// Of each band, the first frequency it has a share of, and the shares.
    filters: Vec<(usize, Vec<f32>)>,
    fourier: Fourier,
}

/// The bands of a sound.
pub struct Bands {
    /// Band after band, each with all its frames.
    pub values: Vec<f32>,
    pub frames: usize,
    /// How many of them are sound. The last one is none.
    pub valid: usize,
}

impl Features {
    pub fn new() -> Self {
        let mut window = [0.0; SIZE];
        let left = (SIZE - WIDE) / 2;
        for (at, share) in window[left..left + WIDE].iter_mut().enumerate() {
            *share = 0.5 - 0.5 * (2.0 * PI * at as f64 / (WIDE - 1) as f64).cos();
        }
        Self {
            window,
            filters: filters(),
            fourier: Fourier::new(),
        }
    }

    pub fn of(&self, sound: &[f32]) -> Bands {
        let frames = sound.len() / HOP + 1;
        let valid = sound.len() / HOP;
        // With quiet before and after, so that each frame is in the middle of what it looks at.
        let mut sharp = vec![0.0_f32; HALF + sound.len() + HALF];
        let mut before = None;
        for (to, &sample) in sharp[HALF..].iter_mut().zip(sound) {
            *to = before.map_or(sample, |before| sample - EMPHASIS * before);
            before = Some(sample);
        }

        let mut values = vec![0.0; BANDS * frames];
        let mut add = |frame: usize, energy: &[f32]| {
            for (band, (first, shares)) in self.filters.iter().enumerate() {
                let sum: f32 = shares
                    .iter()
                    .zip(&energy[*first..])
                    .map(|(a, b)| a * b)
                    .sum();
                // A share of nothing has no logarithm.
                values[band * frames + frame] = (sum + 2.0_f32.powi(-24)).ln();
            }
        };
        let seen = |frame: usize| &sharp[frame * HOP..][..SIZE];
        for first in (0..frames).step_by(2) {
            // Two at once, as the transform takes numbers of two parts.
            let second = first + 1;
            let other = (second < frames).then(|| seen(second));
            let mut parts = [(0.0, 0.0); SIZE];
            for (at, part) in parts.iter_mut().enumerate() {
                let share = self.window[at];
                part.0 = f64::from(seen(first)[at]) * share;
                part.1 = other.map_or(0.0, |other| f64::from(other[at]) * share);
            }
            let (one, two) = self.fourier.energies(&mut parts);
            add(first, &one);
            if other.is_some() {
                add(second, &two);
            }
        }
        for band in values.chunks_exact_mut(frames) {
            even(band, valid);
        }
        Bands {
            values,
            frames,
            valid,
        }
    }
}

/// Makes a band's average 0 and its spread 1, over the frames that are sound,
/// and the others nothing.
fn even(band: &mut [f32], valid: usize) {
    let (sound, rest) = band.split_at_mut(valid);
    rest.fill(0.0);
    let count = sound.len() as f64;
    let mean = sound.iter().map(|&each| f64::from(each)).sum::<f64>() / count.max(1.0);
    let squares: f64 = sound
        .iter()
        .map(|&each| (f64::from(each) - mean).powi(2))
        .sum();
    let spread = (squares / (count - 1.0).max(1.0)).sqrt() + 1e-5;
    for each in sound {
        *each = ((f64::from(*each) - mean) / spread) as f32;
    }
}

/// Slaney's: even steps up to 1000 Hz and even ratios above, each band with the same area.
fn filters() -> Vec<(usize, Vec<f32>)> {
    const LINEAR: f64 = 200.0 / 3.0;
    let ratio = 6.4_f64.ln() / 27.0;
    let knee = 1000.0 / LINEAR;
    let top = knee + (RATE as f64 / 2.0 / 1000.0).ln() / ratio;
    let edge = |at: usize| {
        let step = top * at as f64 / (BANDS + 1) as f64;
        if step < knee {
            step * LINEAR
        } else {
            1000.0 * (ratio * (step - knee)).exp()
        }
    };
    let filter = |band: usize| {
        let (low, middle, high) = (edge(band), edge(band + 1), edge(band + 2));
        let share = |bin: usize| {
            let hertz = (bin * RATE) as f64 / SIZE as f64;
            let rising = (hertz - low) / (middle - low);
            let falling = (high - hertz) / (high - middle);
            (rising.min(falling).max(0.0) * 2.0 / (high - low)) as f32
        };
        let first = (0..=HALF).find(|&bin| share(bin) > 0.0).unwrap_or(0);
        let shares = (first..=HALF).map(share).take_while(|share| *share > 0.0);
        (first, shares.collect())
    };
    (0..BANDS).map(filter).collect()
}

/// A Fourier transform of [`SIZE`] numbers.
struct Fourier {
    /// Where each number goes before the first step.
    places: [usize; SIZE],
    turns: [(f64, f64); HALF],
}

type Parts = [(f64, f64); SIZE];

impl Fourier {
    fn new() -> Self {
        let bits = SIZE.trailing_zeros();
        Self {
            places: std::array::from_fn(|at| at.reverse_bits() >> (usize::BITS - bits)),
            turns: std::array::from_fn(|at| {
                let angle = -2.0 * PI * at as f64 / SIZE as f64;
                (angle.cos(), angle.sin())
            }),
        }
    }

    /// The energy of each frequency in the first parts of `parts` and in the second ones.
    fn energies(&self, parts: &mut Parts) -> ([f32; HALF + 1], [f32; HALF + 1]) {
        self.transform(parts);
        let (mut one, mut two) = ([0.0; HALF + 1], [0.0; HALF + 1]);
        for at in 0..=HALF {
            // The two come apart, as each alone would be its own mirror image.
            let ((a, b), (c, d)) = (parts[at], parts[(SIZE - at) % SIZE]);
            one[at] = (((a + c).powi(2) + (b - d).powi(2)) / 4.0) as f32;
            two[at] = (((b + d).powi(2) + (c - a).powi(2)) / 4.0) as f32;
        }
        (one, two)
    }

    fn transform(&self, parts: &mut Parts) {
        for (at, &to) in self.places.iter().enumerate() {
            if at < to {
                parts.swap(at, to);
            }
        }
        let mut half = 1;
        while half < SIZE {
            let step = HALF / half;
            for group in parts.chunks_exact_mut(2 * half) {
                let (low, high) = group.split_at_mut(half);
                for (at, (a, b)) in low.iter_mut().zip(high).enumerate() {
                    let turn = self.turns[at * step];
                    let turned = (b.0 * turn.0 - b.1 * turn.1, b.0 * turn.1 + b.1 * turn.0);
                    *b = (a.0 - turned.0, a.1 - turned.1);
                    *a = (a.0 + turned.0, a.1 + turned.1);
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests;
