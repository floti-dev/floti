//! When a talk is heard, while it is still going on.
//!
//! Whenever the talk pauses, all that was said since the last piece is heard at
//! once. When the talk goes on, that is given up, or thrown away if it was done.
//! When it does not, the text is there, or nearly so, by the time the user says
//! that it was all.
//!
//! A piece goes on over every pause, as the model sets its marks by what comes
//! after. It is cut where it is quietest, before it is longer than the model
//! takes ([`super::sound::cut`]).
//!
//! Nothing here looks at a clock or has a model: all follows from the sound.

use super::sound::{PIECE, RATE};

/// The samples that are looked at together, 20 ms.
pub const FRAME: usize = RATE / 50;

/// So many quiet frames are a pause, in which what was said is heard ahead: half a second.
pub const PAUSE: usize = 25;

/// So many loud frames in a pause are talk again, whether in a row or not. Fewer
/// are a click, such as that of the key that ends the dictation, and the pause
/// goes on over them.
const TALK: usize = 3;

/// So much louder than the room, in dB, may a soft word be.
const STANDS_OUT: f64 = 10.0;

/// So many since the last piece are worth hearing ahead.
const WORTH: usize = 5;

/// What is to be done after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Hear all there is of this piece.
    Hear,
    /// The talk goes on: what is heard ahead is not the whole piece.
    GoOn,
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
    /// Which frames of this piece are loud.
    loud: Vec<bool>,
    /// Whether it was heard ahead, and no more was said since.
    ahead: bool,
}

impl Watcher {
    /// Takes the next [`FRAME`] of sound.
    pub fn hear(&mut self, frame: &[i16]) -> Option<Event> {
        self.length += frame.len();
        let mut event = None;
        let is_quiet = self.ear.is_quiet(frame);
        if !is_quiet {
            self.clicks += 1;
        }
        self.loud.push(!is_quiet);
        if is_quiet || self.quiet > 0 && self.clicks < TALK {
            self.quiet += 1;
        } else {
            self.quiet = 0;
            self.clicks = 0;
            event = std::mem::take(&mut self.ahead).then_some(Event::GoOn);
        }
        if self.length > PIECE {
            return Some(Event::Cut);
        }
        if !self.ahead && self.quiet >= PAUSE && self.is_worth_it() {
            self.ahead = true;
            return Some(Event::Hear);
        }
        event
    }

    /// The next piece begins, so many samples into this one.
    pub fn begin(&mut self, at: usize) {
        self.length -= at;
        self.ahead = false;
        self.loud.drain(..at / FRAME);
    }

    /// Whether what was heard ahead is all that was said of this piece.
    #[cfg(test)]
    fn is_ahead(&self) -> bool {
        self.ahead
    }

    fn is_worth_it(&self) -> bool {
        self.count() >= WORTH
    }

    fn count(&self) -> usize {
        self.loud.iter().filter(|loud| **loud).count()
    }

    /// Whether there may be a word in what follows a cut, `sound`, be it soft or
    /// short. The model likes to make one of a pause in which there is none.
    pub fn may_have_words(&self, sound: &[i16]) -> bool {
        // Talk that the end cut off may be shorter than anything else.
        self.quiet == 0 || self.count() >= TALK || self.stands_out(&[], sound)
    }

    /// Whether there may be a word in `since`, which followed the end of a `pause`:
    /// too soft to end that, or too short.
    pub fn stands_out(&self, pause: &[i16], since: &[i16]) -> bool {
        let of = |sound: &[i16]| -> Vec<f64> {
            let frames = sound.as_chunks::<FRAME>().0.iter();
            frames.map(|frame| loudness(frame)).collect()
        };
        let since = of(since);
        let mut levels = [of(pause), since.clone()].concat();
        levels.sort_by(f64::total_cmp);
        let Some(room) = levels.get(levels.len() / 10) else {
            return false;
        };
        // Of a microphone that gives nothing where it is quiet, anything would stand out.
        let room = room.min(self.ear.level(0.1)).max(LOWEST.into());
        let out = since.iter().filter(|level| **level >= room + STANDS_OUT);
        out.count() >= TALK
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

/// Whether a sound goes up and down as talk does, however soft it is: what is
/// loud in it, and what is quiet, are so many dB apart. Soft talk has 14 and
/// more, and a room in which nobody talks seldom over 12.
pub fn is_lively(sound: &[i16]) -> bool {
    const APART: f64 = 12.0;
    let frames = sound.as_chunks::<FRAME>().0.iter();
    let mut levels: Vec<f64> = frames.map(|frame| loudness(frame)).collect();
    levels.sort_by(f64::total_cmp);
    let Some(last) = levels.len().checked_sub(1) else {
        return false;
    };
    levels[last * 95 / 100] - levels[last / 10] >= APART
}

#[cfg(test)]
mod tests;
