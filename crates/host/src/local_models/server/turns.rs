//! Whose turn it is on the one model that can be loaded.
//!
//! A session's turn is all it asks with no more than [`PAUSE`] between two
//! requests: an agent asks again as soon as a tool has answered, and a model
//! that went in between would have to be loaded twice for every tool. While a
//! turn runs nobody gets another model, and whoever wants one waits in the
//! order they asked. A session that wants the loaded model joins at once,
//! unless somebody waits for another: then it waits behind them, so they get
//! theirs.
//!
//! What is here only counts. The time is given to it, and what waits is woken
//! by [`super`].

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use tokio::time::Instant;

use crate::agent_tools::GrantId;

/// How long a session may ask nothing before its turn is over.
pub const PAUSE: Duration = Duration::from_secs(15);

/// One request's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place(u64);

#[derive(Debug)]
struct Waiting {
    place: Place,
    who: GrantId,
    model: String,
}

/// A session's turn on the loaded model.
#[derive(Debug)]
struct Turn {
    /// Its requests being answered now.
    running: usize,
    /// When the last of them ended.
    ended: Instant,
    /// Its session has ended, and it goes with its last request.
    left: bool,
}

#[derive(Debug)]
pub struct Turns {
    /// [`PAUSE`], but in a test.
    pause: Duration,
    /// The model that is loaded, or being loaded.
    model: Option<String>,
    turns: HashMap<GrantId, Turn>,
    waiting: VecDeque<Waiting>,
    next: u64,
}

/// Whether a request may go to the model now.
#[derive(Debug, PartialEq, Eq)]
pub enum May {
    /// It may, and counts as running from now on. `other` is whether another
    /// model, or none, was loaded.
    Go { other: bool },
    /// Not before `until`, unless something changes first.
    Wait { until: Option<Instant> },
}

impl Default for Turns {
    fn default() -> Self {
        Self::new(PAUSE)
    }
}

impl Turns {
    pub fn new(pause: Duration) -> Self {
        Self {
            pause,
            model: None,
            turns: HashMap::new(),
            waiting: VecDeque::new(),
            next: 0,
        }
    }

    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    /// Whether a request is being answered.
    pub fn is_running(&self) -> bool {
        self.running() > 0
    }

    /// How many requests are being answered.
    pub fn running(&self) -> usize {
        self.turns.values().map(|turn| turn.running).sum()
    }

    /// Whether a turn goes on at `now`, between two requests too.
    pub fn is_held(&self, now: Instant) -> bool {
        self.turns.values().any(|turn| self.goes_on(turn, now))
    }

    /// Whether a turn of another than `who` does.
    pub fn is_held_beside(&self, who: GrantId, now: Instant) -> bool {
        let mut turns = self.turns.iter();
        turns.any(|(of, turn)| *of != who && self.goes_on(turn, now))
    }

    /// When the last turn is over, if nothing more is asked.
    pub fn over(&self) -> Option<Instant> {
        self.turns
            .values()
            .map(|turn| turn.ended + self.pause)
            .max()
    }

    fn goes_on(&self, turn: &Turn, now: Instant) -> bool {
        turn.running > 0 || now < turn.ended + self.pause
    }

    /// `who` asks for `model`.
    pub fn ask(&mut self, who: GrantId, model: &str) -> Place {
        let place = Place(self.next);
        self.next += 1;
        self.waiting.push_back(Waiting {
            place,
            who,
            model: model.to_owned(),
        });
        place
    }

    /// Whether the request at `place` may go now.
    pub fn may(&mut self, place: Place, now: Instant) -> May {
        let Some(at) = self.waiting.iter().position(|one| one.place == place) else {
            return May::Wait { until: None };
        };
        let pause = self.pause;
        self.turns
            .retain(|_, turn| turn.running > 0 || now < turn.ended + pause);
        let one = &self.waiting[at];
        let loaded = self.model.as_deref() == Some(one.model.as_str());
        let before = self.waiting.iter().take(at);
        let goes = if loaded {
            let someone_wants_another = before.clone().any(|other| other.model != one.model);
            self.turns.contains_key(&one.who) || !someone_wants_another
        } else {
            // A session that wants another model itself is done with this one.
            let others = self.turns.iter();
            let mut others = others.filter(|(who, turn)| **who != one.who || turn.running > 0);
            others.next().is_none() && at == 0
        };
        if !goes {
            let until = (!self.is_running()).then(|| self.over()).flatten();
            return May::Wait { until };
        }
        let Some(one) = self.waiting.remove(at) else {
            return May::Wait { until: None };
        };
        if !loaded {
            self.turns.clear();
            self.model = Some(one.model);
        }
        let turn = self.turns.entry(one.who).or_insert(Turn {
            running: 0,
            ended: now,
            left: false,
        });
        turn.running += 1;
        May::Go { other: !loaded }
    }

    /// The request at `place` is given up before it went.
    pub fn give_up(&mut self, place: Place) {
        self.waiting.retain(|one| one.place != place);
    }

    /// A request of `who` that went has been answered, or cut off.
    pub fn done(&mut self, who: GrantId, now: Instant) {
        if let Some(turn) = self.turns.get_mut(&who) {
            turn.running = turn.running.saturating_sub(1);
            turn.ended = now;
        }
        self.drop_left();
    }

    /// Session `who` has ended, and its turn with it.
    pub fn left(&mut self, who: GrantId) {
        self.waiting.retain(|one| one.who != who);
        if let Some(turn) = self.turns.get_mut(&who) {
            turn.left = true;
        }
        self.drop_left();
    }

    fn drop_left(&mut self) {
        self.turns.retain(|_, turn| turn.running > 0 || !turn.left);
    }

    /// No model is loaded any more, which none was asked for.
    pub fn unloaded(&mut self) {
        self.model = None;
        self.turns.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GO: May = May::Go { other: false };
    const LOADS: May = May::Go { other: true };

    fn who(id: u64) -> GrantId {
        GrantId::for_tests(id)
    }

    /// Whether what `who` asks of `model` goes at once.
    fn asks(turns: &mut Turns, one: u64, model: &str, now: Instant) -> (Place, May) {
        let place = turns.ask(who(one), model);
        (place, turns.may(place, now))
    }

    #[test]
    fn sessions_with_one_model_share_it() {
        let (mut turns, now) = (Turns::default(), Instant::now());
        assert_eq!(asks(&mut turns, 1, "a", now).1, LOADS);
        assert_eq!(asks(&mut turns, 2, "a", now).1, GO);
        assert_eq!(asks(&mut turns, 1, "a", now).1, GO);
        assert!(turns.is_running());
    }

    #[test]
    fn another_model_waits_until_the_turn_is_over_and_not_only_the_request() {
        let (mut turns, now) = (Turns::default(), Instant::now());
        asks(&mut turns, 1, "a", now);
        let (other, waits) = asks(&mut turns, 2, "b", now);
        assert_eq!(waits, May::Wait { until: None });

        // The turn goes on after a tool, ahead of whoever waits.
        turns.done(who(1), now);
        let over = now + PAUSE;
        assert_eq!(turns.may(other, now), May::Wait { until: Some(over) });
        assert_eq!(asks(&mut turns, 1, "a", now).1, GO);
        // A new session with the same model is behind it.
        let (behind, waits) = asks(&mut turns, 3, "a", now);
        assert_eq!(waits, May::Wait { until: None });

        turns.done(who(1), now);
        assert_eq!(turns.may(other, over), LOADS);
        assert_eq!(turns.model(), Some("b"));
        assert_eq!(turns.may(behind, over), May::Wait { until: None });
        turns.done(who(2), over);
        assert_eq!(turns.may(behind, over + PAUSE), LOADS);
    }

    #[test]
    fn a_turn_is_over_when_its_session_ends_or_takes_another_model() {
        let (mut turns, now) = (Turns::default(), Instant::now());
        asks(&mut turns, 1, "a", now);
        turns.done(who(1), now);
        assert_eq!(asks(&mut turns, 1, "b", now).1, LOADS);
        turns.done(who(1), now);
        let (other, _) = asks(&mut turns, 2, "a", now);
        turns.left(who(1));
        assert_eq!(turns.may(other, now), LOADS);
    }

    #[test]
    fn whoever_gives_up_holds_nobody_up() {
        let (mut turns, now) = (Turns::default(), Instant::now());
        asks(&mut turns, 1, "a", now);
        let (first, _) = asks(&mut turns, 2, "b", now);
        let (second, _) = asks(&mut turns, 3, "c", now);
        turns.give_up(first);
        turns.done(who(1), now);
        assert_eq!(turns.may(second, now + PAUSE), LOADS);
        assert_eq!(turns.model(), Some("c"));
    }

    #[test]
    fn a_turn_holds_the_model_between_two_requests_for_as_long_as_the_pause() {
        let (mut turns, now) = (Turns::default(), Instant::now());
        assert!(!turns.is_held(now));
        asks(&mut turns, 1, "a", now);
        assert!(turns.is_held(now + PAUSE));
        turns.done(who(1), now);
        assert!(turns.is_held(now) && !turns.is_held(now + PAUSE));
        assert!(!turns.is_held_beside(who(1), now));
        assert!(turns.is_held_beside(who(2), now));
        assert_eq!(turns.over(), Some(now + PAUSE));
        turns.left(who(1));
        assert!(!turns.is_held(now));
    }

    #[test]
    fn after_an_unload_the_next_request_loads_again() {
        let (mut turns, now) = (Turns::default(), Instant::now());
        asks(&mut turns, 1, "a", now);
        turns.done(who(1), now);
        turns.unloaded();
        assert_eq!(asks(&mut turns, 1, "a", now).1, LOADS);
    }
}
