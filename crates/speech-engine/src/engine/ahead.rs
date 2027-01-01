//! When a talk is heard, while it is still going on.
//!
//! Whenever the talk pauses, all that was said since the last piece is heard at
//! once. When the talk goes on, that is given up, or thrown away if it was done.
//! When it does not, the text is there, or nearly so, by the time the user says
//! that it was all.
//!
//! - A piece is closed in a longer pause once it is long enough. What was heard
//!   ahead is then its text, so closing costs nothing.
//! - With no such pause it is cut where it is quietest, before it is longer than
//!   the model takes ([`super::sound::cut`]).
//!
//! Nothing here looks at a clock or has a model: all follows from the sound.

use super::sound::{PIECE, RATE};

/// The samples that are looked at together, 20 ms.
pub const FRAME: usize = RATE / 50;

/// So many quiet frames are a pause, in which what was said is heard ahead: half a second.
const PAUSE: usize = 25;

/// So many close a piece, 0.8 s, once it has so many samples, 15 s.
const REST: usize = 40;
const CLOSES: usize = 15 * RATE;

/// So many loud frames in a pause are talk again, whether in a row or not. Fewer
/// are a click, such as that of the key that ends the dictation, and the pause
/// goes on over them.
const TALK: usize = 3;

/// So many since the last piece are worth hearing ahead.
const WORTH: usize = 5;

/// What is to be done after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Hear all there is of this piece.
    Hear,
    /// The talk goes on: what is heard ahead is not the whole piece.
    GoOn,
    /// What was heard ahead is a piece. The next begins so many samples into this one.
    Close(usize),
    /// The piece is as long as can be: cut it, and [`Watcher::begin`] the next.
    Cut,
}

/// Is given the sound of a talk frame by frame, and says what to do.
#[derive(Default)]
pub struct Watcher {
    ear: Ear,
    /// Samples of this piece.
    length: usize,
    /// Frames of the pause it is in.
    quiet: usize,
    /// Loud ones among them.
    clicks: usize,
    /// Loud frames of this piece.
    loud: usize,
    /// Up to where it was heard ahead, while no more was said since.
    ahead: Option<usize>,
}

impl Watcher {
    /// Takes the next [`FRAME`] of sound.
    pub fn hear(&mut self, frame: &[i16]) -> Option<Event> {
        self.length += frame.len();
        let mut event = None;
        let is_quiet = self.ear.is_quiet(frame);
        if !is_quiet {
            self.loud += 1;
            self.clicks += 1;
        }
        if is_quiet || self.quiet > 0 && self.clicks < TALK {
            self.quiet += 1;
        } else {
            self.quiet = 0;
            self.clicks = 0;
            event = self.ahead.take().map(|_| Event::GoOn);
        }
        if self.length > PIECE {
            return Some(Event::Cut);
        }
        match self.ahead {
            None if self.quiet >= PAUSE && self.loud >= WORTH => {
                self.ahead = Some(self.length);
                Some(Event::Hear)
            }
            Some(at) if self.quiet >= REST && self.length >= CLOSES => {
                self.begin(at);
                Some(Event::Close(at))
            }
            _ => event,
        }
    }

    /// The next piece begins, so many samples into this one.
    pub fn begin(&mut self, at: usize) {
        self.length -= at;
        self.ahead = None;
        // What is loud after a cut is counted from here on.
        self.loud = if self.quiet == 0 { WORTH } else { 0 };
    }

    /// Whether what was heard ahead is all that was said of this piece.
    pub fn is_ahead(&self) -> bool {
        self.ahead.is_some()
    }
}

/// Of the loudness in dB, from the quietest that is counted to 0.
const LOWEST: i32 = -75;
const LEVELS: usize = LOWEST.unsigned_abs() as usize + 1;

/// Tells for each frame whether it is quiet, beside the quietest and the
/// loudest there has been, as every microphone has its own.
struct Ear([u32; LEVELS]);

impl Default for Ear {
    fn default() -> Self {
        Self([0; LEVELS])
    }
}

impl Ear {
    /// The loudness that this share of the frames is no louder than.
    fn level(&self, share: f64) -> f64 {
        let wanted = share * f64::from(self.0.iter().sum::<u32>());
        let mut sofar = 0;
        let at = self.0.iter().position(|count| {
            sofar += count;
            f64::from(sofar) > wanted
        });
        at.map_or(0.0, |at| (at as i32 + LOWEST).into())
    }

    fn is_quiet(&mut self, frame: &[i16]) -> bool {
        let loudness = loudness(frame);
        if loudness < LOWEST.into() {
            return true;
        }
        // From 0 on, as it is no less than the lowest.
        let at = loudness.round_ties_even().min(0.0) as i32 - LOWEST;
        self.0[at as usize] += 1;
        let (floor, talk) = (self.level(0.1), self.level(0.9));
        // Well under the talk too: before the first pause the quietest there has been is talk.
        loudness < (floor + (0.3 * (talk - floor)).max(6.0)).min(talk - 10.0)
    }
}

/// How loud a sound is, in dB below the loudest there can be.
fn loudness(sound: &[i16]) -> f64 {
    let squares: f64 = sound
        .iter()
        .map(|&sample| (f64::from(sample) / 32_768.0).powi(2))
        .sum();
    10.0 * (squares / sound.len() as f64 + 1e-12).log10()
}

/// Whether anybody may have talked in `sound`: as many frames as are [`WORTH`]
/// hearing are well above its quietest. Even noise and a silence have none.
pub fn has_talk(sound: &[i16]) -> bool {
    const ABOVE: f64 = 10.0;
    let mut levels: Vec<f64> = sound
        .as_chunks::<FRAME>()
        .0
        .iter()
        .map(|frame| loudness(frame).max(LOWEST.into()))
        .collect();
    levels.sort_by(f64::total_cmp);
    let Some(floor) = levels.get(levels.len() / 10) else {
        return false;
    };
    levels
        .iter()
        .filter(|level| **level >= floor + ABOVE)
        .count()
        >= WORTH
}

#[cfg(test)]
mod tests;
