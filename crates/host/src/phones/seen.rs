//! The one-time keys of the early messages answered lately, so that a copy of
//! one is not answered too. That saves work: what a copy may do is little
//! without it, and the memory of them ends with the host.

use std::collections::VecDeque;
use std::time::Instant;

use floti_protocol::noise::KEY_LEN;

use crate::route::PROOF_WAIT;

/// The most that are remembered. Only a phone on the list adds one, and when
/// there are this many no other is answered: letting one go would have its copy
/// answered again.
const MOST: usize = 256;

#[derive(Default)]
pub struct Seen(VecDeque<([u8; KEY_LEN], Instant)>);

impl Seen {
    /// Whether `one_time` comes for the first time within the time a phone has
    /// to prove itself, at `now`, and can be remembered as that.
    pub fn first(&mut self, one_time: [u8; KEY_LEN], now: Instant) -> bool {
        while let Some((_, at)) = self.0.front()
            && now.saturating_duration_since(*at) > PROOF_WAIT
        {
            self.0.pop_front();
        }
        if self.0.len() == MOST || self.0.iter().any(|(seen, _)| *seen == one_time) {
            return false;
        }
        self.0.push_back((one_time, now));
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_key_is_new_once_within_the_time_and_one_too_many_waits_for_others_to_expire() {
        let (mut seen, start) = (Seen::default(), Instant::now());
        assert!(seen.first([1; KEY_LEN], start));
        assert!(!seen.first([1; KEY_LEN], start + PROOF_WAIT));
        assert!(seen.first([2; KEY_LEN], start + PROOF_WAIT));
        let later = start + PROOF_WAIT + Duration::from_millis(1);
        assert!(seen.first([1; KEY_LEN], later));
        assert!(!seen.first([2; KEY_LEN], later));

        // Two are remembered.
        for number in 2..u16::try_from(MOST).unwrap() {
            let mut key = [9; KEY_LEN];
            key[..2].copy_from_slice(&number.to_be_bytes());
            assert!(seen.first(key, later));
        }
        let (last, expired) = (start + PROOF_WAIT * 2, later + PROOF_WAIT);
        assert!(!seen.first([3; KEY_LEN], last));
        assert!(!seen.first([2; KEY_LEN], last), "it still counts");
        // One has expired, and the others have not.
        assert!(seen.first([3; KEY_LEN], expired));
        assert!(!seen.first([4; KEY_LEN], expired));
    }
}
