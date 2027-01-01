//! The sound: where a long one is cut, and how a piece of it is heard.

use super::ahead::is_lively;
use super::{Model, Stop};

/// Samples a second.
pub const RATE: usize = 16_000;

/// The most samples the model is given at once. It takes more memory for more,
/// and none over 32 s.
pub const MOST: usize = 30 * RATE;

/// The quiet put in front of a piece for a second try.
const LEAD: usize = RATE / 2;

/// The longest piece, which leaves room for that.
pub const PIECE: usize = MOST - LEAD;

/// A long sound is cut where it is quietest for this long.
const PAUSE: usize = RATE / 5;

/// A shorter sound may be a word and nothing else, which stands out from nothing.
const SHORT: usize = RATE;

/// A sound with nothing louder is faint, a hundredth of the loudest there can be.
const FAINT: u16 = 327;

/// Where to cut a sound longer than a [`PIECE`]: in the quietest place of the
/// piece's last third.
pub fn cut(sound: &[i16]) -> usize {
    let loud = |at: usize| u64::from(sound[at].unsigned_abs()).pow(2);
    let first = PIECE * 2 / 3;
    let mut energy: u64 = (first..first + PAUSE).map(loud).sum();
    let mut quietest = (energy, first);
    for start in first + 1..=PIECE - PAUSE {
        energy = energy + loud(start + PAUSE - 1) - loud(start - 1);
        quietest = quietest.min((energy, start));
    }
    quietest.1 + PAUSE / 2
}

/// What `model` hears in `sound`. It likes to make a word of a room in which
/// nobody talks, so that is not heard. But a sound is not silence for being
/// faint, as some microphones are, nor where `is_talk` says that there is more.
pub fn hear(model: &mut impl Model, sound: &[i16], is_talk: bool, stop: &Stop) -> Option<String> {
    let is_faint = sound.iter().all(|sample| sample.unsigned_abs() <= FAINT);
    if is_faint && !is_talk && !is_lively(sound) {
        return Some(String::new());
    }
    // The end may have come with a part of a frame, for which there is no room left.
    let lead = LEAD.min(MOST.saturating_sub(sound.len()));
    let mut samples = vec![0.0; lead];
    samples.extend(sound.iter().map(|&sample| f32::from(sample) / 32_768.0));
    let heard = model.hear(&samples[lead..], stop)?;
    // Now and then the model misses a short sound altogether, and hears it
    // with some quiet in front.
    let may_have_words = || is_talk || sound.len() < SHORT || is_lively(sound);
    if !heard.trim().is_empty() || !may_have_words() {
        return Some(heard);
    }
    model.hear(&samples, stop)
}

#[cfg(test)]
mod tests;
