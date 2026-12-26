//! Scrolls a full-screen program that takes the wheel. The finger moves the
//! rows the program has shown, which are kept on a [`Strip`], and the program
//! is sent the steps of the wheel that have it show the next ones before the
//! text gets there. A row that is not here yet is never drawn: the text waits
//! at the last there is, and goes on from there.
//!
//! A program that takes arrow keys is sent one for each row the finger goes, and
//! nothing else is done for it: an editor moves its cursor by them, and its text
//! only once that is at an edge.
//!
//! At rest the program is brought to where the text stands, and its own screen
//! is the one that is seen.
//!
//! How far a step goes is said nowhere. Claude Code goes three rows for one and
//! `n + 2` for `n` that come at once, and further when they follow each other
//! within 100 ms. So steps go out in batches with time between them, how far
//! those went is measured, and never more is under way than leaves two screens
//! some rows to be joined by.

use std::collections::VecDeque;
use std::ops::Range;
use std::time::Duration;

use tokio::time::Instant;

use super::strip::{Joined, Screen, Strip};

/// The least time between two batches: those closer to each other go further.
const GAP: Duration = Duration::from_millis(95);

/// The rows two screens are to have in common.
const COMMON: f64 = 5.0;

/// The most steps in one batch. Claude Code takes that many whole.
const MOST_STEPS: i64 = 30;

/// How far the program is kept ahead of a finger, in rows, and how far ahead
/// of where that will be, beyond the time a batch takes.
const LEAD: f64 = 8.0;
const AHEAD: Duration = Duration::from_millis(150);

/// What a batch does comes in several screens. It has done it all after this
/// long without another.
const QUIET: Duration = Duration::from_millis(60);

/// The screens of two batches come further apart than this.
const APART: Duration = Duration::from_millis(45);

/// How long a screen that is partly the one before waits for the rest.
const TORN: Duration = Duration::from_millis(40);

/// How long the program may show what fits nowhere before the strip begins
/// anew.
const LOST: Duration = Duration::from_millis(400);

/// How long the text takes to catch up with the finger, in ms, once there is
/// some again.
const EASES: f64 = 55.0;

/// The most rows in a ms it goes for that.
const FASTEST: f64 = 0.25;

/// The first steps, by which it is learned how far they go: few enough for a
/// program that goes five rows for each.
const FIRST: i64 = 4;

/// How long a finger's pace is taken from, in ms.
const PACE: f64 = 60.0;

/// The times the program is sent after the text at rest, before the text goes
/// to the program.
const TRIES: u32 = 12;

const NOTHING: f64 = 0.02;

/// Where the text is drawn, while it is not the program's own screen.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shown {
    /// The number of the row at the screen's top, had it been one of the
    /// text's, and how much of it is out of view.
    pub top: i64,
    pub part: f64,
    /// The rows of the screen that scroll.
    pub region: Range<usize>,
}

impl Shown {
    /// The rows of `region` that are there, with the text at `text`.
    pub fn at(text: f64, region: Range<usize>, is_there: impl Fn(i64) -> bool) -> Self {
        let floor = text.floor();
        let top = to_i64(floor);
        let Range { mut start, mut end } = region;
        while start + 1 < end && !is_there(top + index(start)) {
            start += 1;
        }
        let more = usize::from(text > floor);
        while start + 1 < end && !is_there(top + index(end - 1 + more)) {
            end -= 1;
        }
        Self {
            top,
            part: text - floor,
            region: start..end,
        }
    }
}

struct Batch {
    /// Up when they are less than 0.
    steps: i64,
    due: i64,
    went: i64,
    sent: Instant,
    /// Nothing was under way when it was sent.
    first: bool,
    /// Nor was anything after, so that what the program did is its own.
    alone: bool,
}

/// What the program was seen to do with a batch.
#[derive(Default)]
struct Steps {
    /// The rows of one step, and whether one was seen by itself. Until then it
    /// is told from two batches.
    one: Option<(f64, bool)>,
    /// The last larger batch, and its rows.
    many: Option<(f64, f64)>,
}

impl Steps {
    /// No program goes further for a step than is thought here before one was
    /// seen.
    fn rows(&self, steps: i64) -> i64 {
        let count = to_f64(steps);
        let rows = match (self.one, self.many) {
            (Some((one, _)), Some((many, rows))) => {
                one + (count - 1.0) * ((rows - one) / (many - 1.0)).max(0.0)
            }
            (None, Some((many, rows))) => count * rows / many,
            (one, None) => count * one.map_or(3.0, |(one, _)| one),
        };
        to_i64(rows.round()).max(1)
    }

    /// The most steps that go no further than `rows`, or one.
    fn within(&self, rows: i64) -> i64 {
        (2..=MOST_STEPS)
            .take_while(|steps| self.rows(*steps) <= rows)
            .last()
            .unwrap_or(1)
    }

    fn learn(&mut self, steps: i64, rows: i64) {
        let thought = to_f64(self.rows(steps));
        let (steps, rows) = (to_f64(steps), to_f64(rows));
        // Some go further than others, as they came too close to each other.
        let near = if rows > thought {
            f64::midpoint(thought, rows)
        } else {
            rows
        };
        if steps < 2.0 {
            let was_seen = self.one.is_some_and(|(_, seen)| seen);
            self.one = Some((if was_seen { near } else { rows }, true));
            return;
        }
        if self.many.is_none() && to_i64(steps) == FIRST && to_i64(rows) == FIRST + 2 {
            // As Claude Code does, which needs no more to be learned.
            self.one = Some((3.0, false));
            self.many = Some((to_f64(MOST_STEPS), to_f64(MOST_STEPS + 2)));
            return;
        }
        let Some((many, before)) = self.many else {
            self.many = Some((steps, rows));
            return;
        };
        let was_seen = self.one.is_some_and(|(_, seen)| seen);
        // What goes further than was thought came too close, and tells nothing of one.
        let tells = self.one.is_none() || rows <= thought;
        if !was_seen && tells && (steps - many).abs() >= 3.0 {
            let one = rows - (rows - before) / (steps - many) * (steps - 1.0);
            if one >= 1.0 && (rows - before) * (steps - many) > 0.0 {
                self.one = Some((one, false));
                self.many = Some(if steps > many {
                    (steps, rows)
                } else {
                    (many, before)
                });
                return;
            }
        }
        // What a few do says little of how far many go.
        if steps * 2.0 >= many {
            self.many = Some((steps, near));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hand {
    /// A finger is on it, or the fling it left goes on.
    Moves,
    /// The text comes to rest, and the program with it.
    Rests,
    /// The program's own screen is seen.
    Off,
}

pub(super) struct Scroll {
    strip: Option<Strip>,
    /// The last screen before the steps under way, until there is a strip.
    screen: Screen,
    /// That screen, once a strip was begun with it: which way it went, and when.
    begun: Option<(Screen, i64, Instant)>,
    /// One that waits for the next: it is torn, or fits nowhere.
    odd: Option<(Screen, Instant, Joined)>,
    /// What is seen meanwhile where there is no strip yet: the screen before.
    held: Option<Strip>,
    hand: Hand,
    /// The number of the row at the screen's top, which the finger moves.
    text: f64,
    /// Rows the text is still to go, once they are here.
    owes: f64,
    /// Rows the fling has still to go after those.
    rest: f64,
    /// Rows the finger goes in a ms, and when it last did.
    pace: f64,
    moved: Instant,
    eased: Instant,
    steps: Steps,
    /// It is sent arrow keys, and how far the finger went that it was sent none
    /// for.
    by_arrows: bool,
    keys: f64,
    /// How long a batch takes until its first screen.
    trip: Option<Duration>,
    sent: VecDeque<Batch>,
    /// When one was last sent, and the program last seen to scroll.
    last_sent: Option<Instant>,
    last_went: Option<Instant>,
    /// Steps and rows of the last batch, whose last rows may still come, and
    /// whether it went less far than was thought: the program goes that far, or
    /// was at an end, which the next one tells.
    before: Option<(i64, i64, bool)>,
    /// Where the program's text begins, and where it ends.
    top: Option<i64>,
    bottom: Option<i64>,
    /// An end is tried once more by each touch.
    doubts: bool,
    tries: u32,
    /// Where the text stands that a selection holds, wherever the program goes.
    kept: Option<f64>,
}

impl Default for Scroll {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            strip: None,
            screen: Vec::new(),
            begun: None,
            odd: None,
            held: None,
            hand: Hand::Off,
            text: 0.0,
            owes: 0.0,
            rest: 0.0,
            pace: 0.0,
            moved: now,
            eased: now,
            steps: Steps::default(),
            by_arrows: false,
            keys: 0.0,
            trip: None,
            sent: VecDeque::new(),
            last_sent: None,
            last_went: None,
            before: None,
            top: None,
            bottom: None,
            doubts: false,
            tries: 0,
            kept: None,
        }
    }
}

impl Scroll {
    /// Another program, or another size of it: none of its rows are known.
    pub fn begin_anew(&mut self, by_arrows: bool, now: Instant) {
        let steps = std::mem::take(&mut self.steps);
        let steps = if self.by_arrows == by_arrows {
            steps
        } else {
            Steps::default()
        };
        *self = Self {
            steps,
            by_arrows,
            trip: self.trip,
            moved: now,
            eased: now,
            ..Self::default()
        };
    }

    pub fn is_by_arrows(&self) -> bool {
        self.by_arrows
    }

    // ---- the finger

    /// A finger is on it.
    pub fn hold(&mut self, now: Instant) {
        self.doubts = true;
        self.keys = 0.0;
        self.pace = 0.0;
        self.rest = 0.0;
        self.moved = now;
        if self.hand == Hand::Rests {
            self.hand = Hand::Moves;
        }
    }

    /// The finger, or the fling it left, moves the text by `by` rows, up when
    /// it is less than 0. A fling still has `rest` to go after that. Answers
    /// how much of it there is no text for.
    pub fn go(&mut self, by: f64, rest: f64, now: Instant) -> f64 {
        if by == 0.0 {
            return 0.0;
        }
        if self.by_arrows {
            self.keys += by;
            return 0.0;
        }
        if self.hand == Hand::Off {
            self.settle(now);
            self.text = self.kept.unwrap_or_else(|| self.at());
            self.owes = 0.0;
            self.eased = now;
            self.pace = 0.0;
            self.moved = now;
        }
        self.hand = Hand::Moves;
        self.tries = 0;
        let passed = millis(now.saturating_duration_since(self.moved)).max(1.0);
        let turns = 1.0 - (-passed / PACE).exp();
        if by * self.pace < 0.0 {
            self.pace = 0.0;
        }
        self.pace += (by / passed - self.pace) * turns;
        self.moved = now;
        self.rest = rest;
        if by * self.owes < 0.0 {
            self.owes = 0.0;
        }
        // What the text can do at once it does, and only what it owes comes after.
        let went = if self.owes == 0.0 {
            self.shift(by)
        } else {
            0.0
        };
        self.owes += by - went;
        // It does not run after a finger for long.
        let most = to_f64(index(self.rows())) * 3.0;
        self.owes = self.owes.clamp(-most, most);
        let over = self.over();
        self.owes -= over;
        over
    }

    /// Nothing moves the text any more.
    pub fn release(&mut self) {
        self.rest = 0.0;
        self.pace = 0.0;
        if self.hand == Hand::Moves {
            self.hand = Hand::Rests;
            self.tries = 0;
        }
    }

    /// The program's own screen is to be seen, wherever it stands.
    pub fn leave(&mut self) {
        self.rest_there();
        self.keys = 0.0;
        self.owes = 0.0;
        self.rest = 0.0;
        self.sent.clear();
        self.before = None;
        self.top = None;
        self.bottom = None;
    }

    /// The text is where the program is, or where it is kept.
    fn rest_there(&mut self) {
        if self.hand != Hand::Off && self.kept.is_some() {
            self.kept = Some(self.text.round());
        }
        self.hand = Hand::Off;
    }

    /// Has the text stand where it is seen now, whatever the program does, and
    /// a finger move it from there. Answers where that is, or `None` for a
    /// program whose text is not known.
    pub fn keep(&mut self, now: Instant) -> Option<f64> {
        if self.by_arrows {
            return None;
        }
        self.settle(now);
        self.kept = Some(if self.hand == Hand::Off {
            self.at()
        } else {
            self.text
        });
        self.kept
    }

    /// Where the text is kept, or `None` once nobody knows its rows any more.
    pub fn kept(&self) -> Option<f64> {
        self.kept.map(|kept| {
            if self.hand == Hand::Off {
                kept
            } else {
                self.text
            }
        })
    }

    /// The program's own screen is seen again once it rests.
    pub fn keep_no_more(&mut self) {
        self.kept = None;
    }

    /// Moves the text by what of `by` there is text for, and answers that.
    fn shift(&mut self, by: f64) -> f64 {
        let Some(strip) = &self.strip else {
            return 0.0;
        };
        let (up, down) = strip.reach();
        let (top, bottom) = self.ends();
        let (up, down) = (up.max(top.unwrap_or(up)), down.min(bottom.unwrap_or(down)));
        // Where the text is there are rows, whatever is known of those.
        let to = (self.text + by).clamp(to_f64(up).min(self.text), to_f64(down).max(self.text));
        let went = to - self.text;
        self.text = to;
        went
    }

    /// Where the text begins and ends, as far as that is known and not to be
    /// tried anew.
    fn ends(&self) -> (Option<i64>, Option<i64>) {
        if self.doubts && self.hand == Hand::Moves {
            return (None, None);
        }
        (self.top, self.bottom)
    }

    /// What is owed past an end of the text.
    fn over(&self) -> f64 {
        let to = self.text + self.owes;
        match (self.top, self.bottom) {
            (Some(top), _) if to < to_f64(top) && self.owes < 0.0 => {
                (to - to_f64(top)).max(self.owes)
            }
            (_, Some(bottom)) if to > to_f64(bottom) && self.owes > 0.0 => {
                (to - to_f64(bottom)).min(self.owes)
            }
            _ => 0.0,
        }
    }

    // ---- the program

    /// The program drew a screen.
    pub fn drew(&mut self, screen: Screen, now: Instant) {
        self.take(screen, false, now);
    }

    /// What the program last drew at rest is all it draws for now.
    fn settle(&mut self, now: Instant) {
        if let Some((screen, ..)) = self.odd.take() {
            self.take(screen, true, now);
        }
        if self.odd.is_some() {
            self.lose(now);
        }
    }

    fn take(&mut self, screen: Screen, surely: bool, now: Instant) {
        let heading = self.sent.front().map(|batch| batch.steps.signum());
        let Some(strip) = &mut self.strip else {
            let Some(heading) = heading else {
                self.odd = None;
                // Text that is kept is still known once more came under it.
                if self.kept.is_some() {
                    self.strip = Strip::begin(&self.screen, &screen, 1);
                }
                self.screen = screen;
                return;
            };
            if let Some(strip) = Strip::begin(&self.screen, &screen, heading) {
                let by = strip.at();
                self.strip = Some(strip);
                self.odd = None;
                self.begun = Some((std::mem::take(&mut self.screen), heading, now));
                self.went(by, now);
            } else {
                // It may have come in part. The rest is held against the same
                // screen, whose rows the strip is to have too.
                let since = self.odd.as_ref().map_or(now, |(_, since, _)| *since);
                if self.odd.is_none() {
                    self.held = Some(Strip::still(&self.screen));
                }
                self.odd = Some((screen, since, Joined::Nowhere));
            }
            return;
        };
        // The screen it was begun with may have been a part of one, and then
        // more of the next scrolled.
        if let Some((before, heading, since)) = &self.begun {
            if now.saturating_duration_since(*since) >= TORN {
                self.begun = None;
            } else if let Some(whole) = Strip::begin(before, &screen, *heading)
                && whole.region().len() > strip.region().len()
            {
                let by = whole.at() - strip.at();
                *strip = whole;
                self.odd = None;
                if by != 0 {
                    self.went(by, now);
                }
                return;
            }
        }
        let (at, is_last) = (strip.at(), strip.reach().1 <= strip.at());
        match strip.join(&screen, self.hand != Hand::Off, surely) {
            Joined::By(by) => {
                self.odd = None;
                if by != 0 {
                    if self.goes_by_itself(by, now) {
                        self.shortens(by, at, is_last);
                    }
                    self.went(by, now);
                }
            }
            odd => {
                let since = match &self.odd {
                    Some((_, since, before)) if *before == odd => *since,
                    _ => now,
                };
                self.odd = Some((screen, since, odd));
            }
        }
    }

    /// Whether no steps are what has the program go by `by` rows.
    fn goes_by_itself(&self, by: i64, now: Instant) -> bool {
        self.sent.front().map_or_else(
            || {
                let is_late = self.before.is_some_and(|(steps, ..)| steps * by > 0);
                !is_late || self.is_quiet(now)
            },
            |batch| batch.steps * by < 0,
        )
    }

    /// The program went `by` rows from `at` by itself. Where that was an end of
    /// its text (`is_last`: nothing is known below), the rows there are gone.
    fn shortens(&mut self, by: i64, at: i64, is_last: bool) {
        let Some(strip) = &mut self.strip else {
            return;
        };
        if by < 0 && (is_last || self.bottom == Some(at)) {
            strip.forget(1);
            if self.bottom.is_some() {
                self.bottom = Some(at + by);
                self.doubts = false;
            }
        } else if by > 0 && self.top == Some(at) {
            strip.forget(-1);
            self.top = Some(at + by);
            self.doubts = false;
        }
    }

    /// Nothing joins what the program shows to what it did.
    fn lose(&mut self, now: Instant) {
        let Some((screen, ..)) = self.odd.take() else {
            return;
        };
        let hand = self.hand;
        self.begin_anew(self.by_arrows, now);
        self.screen = screen;
        if hand == Hand::Moves {
            self.hand = hand;
            self.last_sent = Some(now);
        }
    }

    /// The program scrolled by `by` rows.
    fn went(&mut self, by: i64, now: Instant) {
        let before = self.last_went.replace(now);
        let at = to_i64(self.at());
        if self
            .top
            .is_some_and(|top| at < top || (by < 0 && at == top && self.sent.is_empty()))
        {
            self.top = None;
        }
        if self.bottom.is_some_and(|bottom| at > bottom) {
            self.bottom = None;
        }
        // What comes long after the last is of the next one.
        if let [batch, next, ..] = self.sent.make_contiguous()
            && batch.went > 0
            && before.is_some_and(|before| now.saturating_duration_since(before) > APART)
            && self
                .trip
                .is_some_and(|trip| now.saturating_duration_since(next.sent) * 3 > trip * 2)
        {
            batch.alone |= self.steps.one.is_none();
            self.done();
        }
        let Some(first) = self.sent.front() else {
            // More of the last ones, which went further than was thought, or
            // the program by itself.
            if let Some((steps, rows, _)) = &mut self.before
                && *steps * by > 0
            {
                *rows += by.abs();
            }
            return;
        };
        if first.steps * by < 0 {
            return;
        }
        if first.went == 0 {
            if let Some((steps, rows, _)) = self.before.take() {
                self.steps.learn(steps.abs(), rows);
            }
            let took = now.saturating_duration_since(first.sent);
            self.trip = Some(self.trip.map_or(took, |trip| (trip * 3 + took) / 4));
        }
        let mut left = by.abs();
        while let Some(batch) = self.sent.front_mut() {
            if self.steps.many.is_none() {
                // It is known how far they go once no more comes of them.
                batch.went += left;
                return;
            }
            let is_last = left <= batch.due - batch.went;
            let takes = left.min(batch.due - batch.went);
            batch.went += takes;
            left -= takes;
            if batch.went >= batch.due {
                self.done();
            }
            if is_last || left == 0 {
                break;
            }
        }
        if left > 0
            && let Some((_, rows, _)) = &mut self.before
        {
            *rows += left;
        }
    }

    /// The first batch has done what it does.
    fn done(&mut self) {
        let batch = self.sent.pop_front().filter(|batch| batch.alone);
        self.before = batch.map(|batch| {
            let fell_short = batch.went < batch.due && self.steps.many.is_some();
            (batch.steps, batch.went, fell_short)
        });
    }

    /// Sees what has been waited for long enough.
    fn wait(&mut self, now: Instant) {
        let since = |then: Instant| now.saturating_duration_since(then);
        if let Some((_, then, odd)) = &self.odd {
            match odd {
                Joined::Torn if since(*then) >= TORN => {
                    if let Some((screen, ..)) = self.odd.take() {
                        self.take(screen, true, now);
                    }
                }
                // It drew something else, as a program at work does, and what the
                // steps do comes after that.
                Joined::Nowhere if self.strip.is_none() && since(*then) >= TORN => {
                    if let Some((screen, ..)) = self.odd.take() {
                        self.screen = screen;
                    }
                }
                Joined::Nowhere if since(*then) >= LOST => self.lose(now),
                _ => {}
            }
        }
        if let Some((steps, rows, false)) = self.before
            && self.is_quiet(now)
        {
            self.steps.learn(steps.abs(), rows);
            self.before = None;
        }
        let Some(batch) = self.sent.front() else {
            return;
        };
        let heading = batch.steps.signum();
        if batch.went > 0 {
            let quiet = if self.steps.many.is_some() {
                QUIET
            } else {
                QUIET / 2
            };
            if self.last_went.is_none_or(|went| since(went) >= quiet)
                && (self.sent.len() == 1 || since(batch.sent) >= self.patience())
            {
                self.done();
            }
        } else if since(batch.sent) >= self.patience() && self.odd.is_none() {
            let tells = batch.first;
            self.sent.clear();
            self.before = None;
            if !tells {
                // It may have been taken for another's.
                return;
            }
            self.doubts = false;
            if let Some(strip) = &mut self.strip {
                strip.ends(heading);
            }
            let at = Some(to_i64(self.at()));
            if heading < 0 {
                self.top = at;
            } else {
                self.bottom = at;
            }
            self.owes -= self.over();
        }
    }

    fn patience(&self) -> Duration {
        self.trip.map_or(Duration::from_secs(1), |trip| {
            trip * 2 + Duration::from_millis(150)
        })
    }

    // ---- time

    /// Goes on with the time, before the text is drawn. Answers whether there
    /// is more to come of it.
    pub fn ease(&mut self, now: Instant) -> bool {
        self.wait(now);
        let passed = millis(now.saturating_duration_since(self.eased)).min(34.0);
        self.eased = now;
        if self.hand == Hand::Off {
            return false;
        }
        let part = 1.0 - (-passed / EASES).exp();
        if self.owes != 0.0 {
            let most = FASTEST * passed;
            let step = if self.owes.abs() < NOTHING {
                self.owes
            } else {
                (self.owes * part).clamp(-most, most)
            };
            let went = self.shift(step);
            self.owes -= went;
            if self.owes.abs() < NOTHING {
                self.owes = 0.0;
            }
        }
        if self.hand == Hand::Rests {
            self.come_to_rest(part, now);
        } else if self.owes == 0.0 {
            // It is past an end that was just found.
            let (top, bottom) = self.ends();
            let to = self.text.max(top.map_or(f64::MIN, to_f64));
            let left = to.min(bottom.map_or(f64::MAX, to_f64)) - self.text;
            self.shift(if left.abs() < NOTHING {
                left
            } else {
                left * part
            });
        }
        self.hand != Hand::Off
    }

    /// The text goes to a whole row, and the program to that.
    fn come_to_rest(&mut self, part: f64, now: Instant) {
        if self.strip.is_none() {
            if self.sent.is_empty() {
                self.leave();
            }
            return;
        }
        let to = self.goal();
        if self.owes.abs() < 0.5 {
            self.owes = 0.0;
            let left = to - self.text;
            self.shift(if left.abs() < NOTHING {
                left
            } else {
                left * part
            });
        }
        if self.is_quiet(now)
            && self.sent.is_empty()
            && self.odd.is_none()
            && self.owes == 0.0
            && (self.text - self.at()).abs() < NOTHING
        {
            self.rest_there();
        }
    }

    /// Whether the program has scrolled as far as it does for now.
    fn is_quiet(&self, now: Instant) -> bool {
        self.last_went
            .is_none_or(|went| now.saturating_duration_since(went) >= QUIET)
    }

    /// Where the program is to be.
    fn goal(&self) -> f64 {
        let to = self.text + self.owes;
        let goal = match self.hand {
            Hand::Off => return self.at(),
            Hand::Rests if self.tries >= TRIES => return self.at(),
            Hand::Rests => to.round(),
            Hand::Moves if self.rest != 0.0 => (to + self.rest).round(),
            Hand::Moves if self.pace == 0.0 => to.round(),
            Hand::Moves => {
                let ahead = self.trip.unwrap_or_default() + AHEAD;
                (to + self.pace * millis(ahead) + LEAD.copysign(self.pace)).round()
            }
        };
        let (top, bottom) = self.ends();
        goal.max(top.map_or(f64::MIN, to_f64))
            .min(bottom.map_or(f64::MAX, to_f64))
    }

    /// The steps to send the program now: up when they are less than 0.
    pub fn send(&mut self, now: Instant) -> Option<i64> {
        if self.by_arrows {
            let whole = self.keys.trunc();
            self.keys -= whole;
            return (whole != 0.0).then(|| to_i64(whole));
        }
        if self.hand == Hand::Off || self.odd.is_some() {
            return None;
        }
        if self
            .last_sent
            .is_some_and(|sent| now.saturating_duration_since(sent) < GAP)
        {
            return None;
        }
        let under_way: i64 = self
            .sent
            .iter()
            .map(|batch| (batch.due - batch.went) * batch.steps.signum())
            .sum();
        let need = to_i64(self.goal() - self.at()) - under_way;
        let heading = need.signum();
        let turns = self
            .sent
            .front()
            .is_some_and(|batch| batch.steps.signum() != heading);
        if need == 0 || turns {
            return None;
        }
        let steps = match self.hand {
            Hand::Rests => {
                if !self.sent.is_empty() || !self.is_quiet(now) {
                    return None;
                }
                let Some(steps) = self.steps_to(need.abs()) else {
                    // It is as near as it gets.
                    self.tries = TRIES;
                    return None;
                };
                steps
            }
            _ => self.steps_ahead(need)?,
        };
        let room = to_i64((to_f64(index(self.rows())) - COMMON).max(1.0)) - under_way.abs();
        let steps = steps.min(self.steps.within(room));
        let due = self.steps.rows(steps);
        if due > room && !self.sent.is_empty() {
            return None;
        }
        if self.hand == Hand::Rests {
            self.tries += 1;
        }
        // Nor is one alone that goes while the last still scrolls.
        let still = self
            .last_went
            .is_some_and(|went| now.saturating_duration_since(went) < QUIET / 2);
        let alone = self.sent.is_empty() && !still;
        for batch in &mut self.sent {
            batch.alone = false;
        }
        self.sent.push_back(Batch {
            first: alone,
            alone,
            steps: steps * heading,
            due,
            went: 0,
            sent: now,
        });
        self.last_sent = Some(now);
        Some(steps * heading)
    }

    /// Those that keep the program ahead of the text, which it is never turned
    /// back to while that moves.
    fn steps_ahead(&self, need: i64) -> Option<i64> {
        let heading = if self.owes == 0.0 {
            self.pace + self.rest
        } else {
            self.owes
        };
        if to_f64(need) * heading < 0.0 {
            return None;
        }
        let ends = match need.signum() {
            -1 => self.top,
            _ => self.bottom,
        };
        if self.strip.is_none() || (ends.is_some() && ends == Some(to_i64(self.at()))) {
            // They are seen to do something before others follow.
            return self.sent.is_empty().then_some(FIRST);
        }
        let one = self.steps.rows(1);
        let is_learned = matches!(self.before, None | Some((.., true)));
        if self.steps.one.is_none() && !(self.sent.is_empty() && is_learned) {
            return None;
        }
        if need.abs() < one && self.owes == 0.0 {
            return None;
        }
        Some(self.steps.within(need.abs()))
    }

    /// Those that bring the program to a row it stands `need` from, by way of
    /// another where none go just that far.
    fn steps_to(&self, need: i64) -> Option<i64> {
        let one = self.steps.rows(1);
        let within = self.steps.within(need);
        if self.steps.rows(within) == need || need > one * 4 {
            return Some(within);
        }
        // Past it, by what some steps bring it back.
        let past = (1..=MOST_STEPS).find(|steps| {
            let over = self.steps.rows(*steps) - need;
            over > 0 && self.steps.rows(self.steps.within(over)) == over
        });
        past.or_else(|| (need * 2 >= one).then_some(within))
    }

    // ---- what is seen

    /// Where the text is, or `None` for the program's own screen.
    pub fn shown(&self) -> Option<Shown> {
        let strip = self.strip().filter(|_| self.hand != Hand::Off)?;
        // The program may have come to scroll a row more than the strip has here.
        Some(Shown::at(self.text, strip.region(), |number| {
            strip.row(number).is_some()
        }))
    }

    /// Rows the text still owes the finger.
    #[cfg(test)]
    pub fn owes(&self) -> f64 {
        self.owes
    }

    /// What is shown of the program.
    pub fn strip(&self) -> Option<&Strip> {
        let held = self.held.as_ref().filter(|_| self.odd.is_some());
        self.strip.as_ref().or(held)
    }

    /// The rows that scroll, or may.
    fn rows(&self) -> usize {
        self.strip
            .as_ref()
            .map_or(self.screen.len().saturating_sub(6), |strip| {
                strip.region().len()
            })
    }

    /// The row the program stands at.
    pub fn at(&self) -> f64 {
        self.strip.as_ref().map_or(0.0, |strip| to_f64(strip.at()))
    }
}

fn millis(time: Duration) -> f64 {
    time.as_secs_f64() * 1_000.0
}

fn index(row: usize) -> i64 {
    i64::try_from(row).unwrap_or(i64::MAX)
}

#[expect(clippy::cast_precision_loss, reason = "no row is that far")]
fn to_f64(rows: i64) -> f64 {
    rows as f64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "it ends at the last there is"
)]
fn to_i64(rows: f64) -> i64 {
    rows as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_far_steps_go_is_told_from_what_they_did() {
        let mut steps = Steps::default();
        steps.learn(4, 6);
        assert_eq!(
            [1, 2, 10, 30].map(|count| steps.rows(count)),
            [3, 4, 12, 32]
        );
        // One that came too close to the last says nothing of the others.
        steps.learn(5, 12);
        assert_eq!([1, 2, 10].map(|count| steps.rows(count)), [3, 4, 12]);

        let mut steps = Steps::default();
        steps.learn(4, 20);
        assert_eq!([1, 3].map(|count| steps.rows(count)), [5, 15]);
        assert_eq!((steps.within(4), steps.within(17)), (1, 3));
    }
}
