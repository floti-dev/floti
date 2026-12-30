//! The one-time keys of the early messages answered lately, so that a copy of
//! one is not answered too. That saves work: what a copy may do is little
//! without it, and the memory of them ends with the host.

use std::collections::VecDeque;
use std::time::Instant;

use floti_protocol::noise::KEY_LEN;

use crate::route::PROOF_WAIT;

/// The most that are remembered. Only a phone on the list adds one.
const MOST: usize = 256;

#[derive(Default)]
pub struct Seen(VecDeque<([u8; KEY_LEN], Instant)>);

impl Seen {
    /// Whether `one_time` comes for the first time within the time a phone has
    /// to prove itself, at `now`.
    pub fn first(&mut self, one_time: [u8; KEY_LEN], now: Instant) -> bool {
        while let Some((_, at)) = self.0.front()
            && now.saturating_duration_since(*at) > PROOF_WAIT
        {
            self.0.pop_front();
        }
        if self.0.iter().any(|(seen, _)| *seen == one_time) {
            return false;
        }
        if self.0.len() == MOST {
            self.0.pop_front();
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
    fn a_key_is_new_once_within_the_time_and_few_are_kept() {
        let (mut seen, start) = (Seen::default(), Instant::now());
        assert!(seen.first([1; KEY_LEN], start));
        assert!(!seen.first([1; KEY_LEN], start + PROOF_WAIT));
        assert!(seen.first([2; KEY_LEN], start + PROOF_WAIT));
        let later = start + PROOF_WAIT + Duration::from_millis(1);
        assert!(seen.first([1; KEY_LEN], later));
        assert!(!seen.first([2; KEY_LEN], later));

        for number in 0..=u16::try_from(MOST).unwrap() {
            let mut key = [9; KEY_LEN];
            key[..2].copy_from_slice(&number.to_be_bytes());
            assert!(seen.first(key, later));
        }
        assert_eq!(seen.0.len(), MOST);
    }
}
