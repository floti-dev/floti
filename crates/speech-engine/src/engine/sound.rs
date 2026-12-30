//! The sound: where a long one is cut, and how a piece of it is heard.

use super::Model;

/// Samples a second.
const RATE: usize = 16_000;

/// The most samples the model is given at once. It takes 1.4 GB for these, and
/// more for more.
const MOST: usize = 30 * RATE;

/// The quiet put in front of a piece for a second try.
const LEAD: usize = RATE / 2;

/// The longest piece, which leaves room for that.
pub const PIECE: usize = MOST - LEAD;

/// A long sound is cut where it is quietest for this long.
const PAUSE: usize = RATE / 5;

/// Samples no louder than this, a hundredth of the loudest there can be, have
/// nobody talking in them.
const QUIET: u16 = 327;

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

/// What `model` hears in `sound`. A silent one is not given to it: it would
/// now and then make a word up.
pub fn hear(model: &mut impl Model, sound: &[i16]) -> Option<String> {
    if sound.iter().all(|sample| sample.unsigned_abs() <= QUIET) {
        return Some(String::new());
    }
    let mut samples = vec![0.0; LEAD];
    samples.extend(sound.iter().map(|&sample| f32::from(sample) / 32_768.0));
    let heard = model.hear(&samples[LEAD..])?;
    if !heard.trim().is_empty() {
        return Some(heard);
    }
    // Now and then the model misses a short sound altogether, and hears it
    // with some quiet in front.
    model.hear(&samples)
}

#[cfg(test)]
mod tests;
