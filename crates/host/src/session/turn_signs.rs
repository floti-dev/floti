//! What the host has seen of a session's turns, from its agent's own signals
//! as the activity reader passes them: when a turn last showed, and when the
//! session last came to rest. Typing a parent's message reads it to know
//! whether the turn a submit key began has shown, and whether the turn a stop
//! key stopped has ended. Nothing here comes from the session's screen.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use floti_protocol::channels::sessions::SessionActivity;
use tokio::sync::watch;

/// A session's turns as the passes have seen them. Times are milliseconds
/// since the epoch, 0 for never.
#[derive(Debug)]
pub struct TurnSigns {
    /// When a turn last showed: the time of a pass that found the session at
    /// work or waiting on a person, or the moment an idle a pass found began.
    shown: AtomicU64,
    /// When the last idle a pass found began.
    rested: AtomicU64,
    /// Whether the last pass that could tell found the session at work:
    /// anything but idle.
    at_work: AtomicBool,
    /// Counts the passes that moved any of the above.
    changes: watch::Sender<u64>,
}

impl Default for TurnSigns {
    fn default() -> Self {
        Self {
            shown: AtomicU64::new(0),
            rested: AtomicU64::new(0),
            at_work: AtomicBool::new(false),
            changes: watch::Sender::new(0),
        }
    }
}

impl TurnSigns {
    /// A pass at `now_ms` found the session doing `activity`, idle since
    /// `since_ms` when it is idle and its signals say since when. A pass that
    /// could not tell (`None`) moves nothing.
    pub fn saw(&self, activity: Option<SessionActivity>, since_ms: Option<u64>, now_ms: u64) {
        let Some(activity) = activity else {
            return;
        };
        let mut moved = false;
        if activity == SessionActivity::Idle {
            moved |= self.at_work.swap(false, Ordering::SeqCst);
            if let Some(since) = since_ms {
                moved |= self.rested.fetch_max(since, Ordering::SeqCst) < since;
                moved |= self.shown.fetch_max(since, Ordering::SeqCst) < since;
            }
        } else {
            moved |= !self.at_work.swap(true, Ordering::SeqCst);
            moved |= self.shown.fetch_max(now_ms, Ordering::SeqCst) < now_ms;
        }
        if moved {
            self.changes.send_modify(|changes| *changes += 1);
        }
    }

    /// Whether a turn has shown since `at`: a pass after it found the session
    /// at work, or an idle began after it, which a turn too short for any pass
    /// to see at work leaves behind.
    pub fn shown_after(&self, at: u64) -> bool {
        self.shown.load(Ordering::SeqCst) > at
    }

    /// Whether the session has come to rest since `at`.
    pub fn rested_after(&self, at: u64) -> bool {
        self.rested.load(Ordering::SeqCst) > at
    }

    /// Whether the last pass that could tell found it at work.
    pub fn at_work(&self) -> bool {
        self.at_work.load(Ordering::SeqCst)
    }

    /// Changes from now on, for a wait on the next sign.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }
}

/// Now, in milliseconds since the epoch: the clock the signs are timed by.
pub fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_that_finds_it_at_work_shows_a_turn_at_the_pass_and_an_idle_at_its_beginning() {
        let signs = TurnSigns::default();
        assert!(!signs.shown_after(0));
        signs.saw(Some(SessionActivity::Busy), None, 100);
        assert!(signs.at_work());
        assert!(signs.shown_after(99));
        assert!(!signs.shown_after(100));
        assert!(!signs.rested_after(0));

        signs.saw(Some(SessionActivity::Idle), Some(150), 200);
        assert!(!signs.at_work());
        assert!(signs.rested_after(149));
        assert!(signs.shown_after(149));
        assert!(!signs.rested_after(150));
    }

    #[test]
    fn a_turn_too_short_for_any_pass_to_see_shows_by_the_idle_it_leaves() {
        let signs = TurnSigns::default();
        signs.saw(Some(SessionActivity::Idle), Some(10), 20);
        assert!(!signs.shown_after(10));
        // The next pass finds it idle again, since a later moment.
        signs.saw(Some(SessionActivity::Idle), Some(30), 40);
        assert!(signs.shown_after(10));
    }

    #[test]
    fn a_pass_that_cannot_tell_or_an_older_idle_moves_nothing() {
        let signs = TurnSigns::default();
        signs.saw(Some(SessionActivity::Idle), Some(50), 60);
        let changes = signs.changes();
        signs.saw(None, None, 70);
        signs.saw(Some(SessionActivity::Idle), Some(40), 80);
        signs.saw(Some(SessionActivity::Idle), None, 90);
        assert!(!changes.has_changed().unwrap());
        assert!(!signs.rested_after(50));
        signs.saw(Some(SessionActivity::Waiting), None, 100);
        assert!(changes.has_changed().unwrap());
        assert!(signs.shown_after(99));
    }
}
