//! When a computer that is away is tried again, counted in ticks: a phone that
//! sleeps has no other time. Only a connection that was just lost is tried once
//! more before the next, as a host that is updated is back in moments.

/// How many ticks are waited for after each failure in a row, the last for
/// each after it. A tick is five minutes, so the longest wait is 15.
const WAITS: [u32; 4] = [1, 1, 2, 3];

#[derive(Debug, Default)]
pub(super) struct Pace {
    failures: usize,
    ticks: u32,
    /// A connection was made again at once since the last tick.
    again: bool,
    /// The attempt under way is the one made at once.
    at_once: bool,
}

impl Pace {
    /// Begins anew: the app went behind, or the phone has another network.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// An attempt failed. Whether to try once more soon, and not only at a
    /// tick.
    pub fn failed(&mut self) -> bool {
        self.ticks = WAITS[self.failures.min(WAITS.len() - 1)];
        self.failures += 1;
        std::mem::take(&mut self.at_once)
    }

    /// A connection ended. Whether to make another at once: one that ends
    /// again before the next tick waits for it.
    pub fn lost(&mut self) -> bool {
        self.failures = 0;
        let first = !std::mem::replace(&mut self.again, true);
        self.ticks = u32::from(!first);
        self.at_once = first;
        first
    }

    /// Time went by. Whether to try now, where there is no connection.
    pub fn tick(&mut self) -> bool {
        self.again = false;
        self.ticks = self.ticks.saturating_sub(1);
        self.ticks == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_that_stays_away_is_tried_less_until_every_third_tick() {
        let mut pace = Pace::default();
        for waits in [1, 1, 2, 3, 3, 3] {
            pace.failed();
            let ticks = (1..).find(|_| pace.tick());
            assert_eq!(ticks, Some(waits));
        }
        pace.reset();
        pace.failed();
        assert!(pace.tick());
    }

    #[test]
    fn a_connection_that_ends_is_made_again_at_once_and_then_once_a_tick() {
        let mut pace = Pace::default();
        assert!(pace.lost());
        assert!(!pace.lost() && !pace.lost());
        assert!(pace.tick());
        assert!(pace.lost());
    }

    #[test]
    fn a_host_that_was_just_lost_is_tried_once_more_soon() {
        let mut pace = Pace::default();
        assert!(!pace.failed());
        assert!(pace.lost());
        assert!(pace.failed());
        assert!(!pace.failed());
        assert!(!pace.lost());
        assert!(!pace.failed());
    }
}
