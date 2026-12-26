//! What a full-screen program has shown of the text it scrolls, joined to one
//! strip. The program keeps that text to itself and says nothing of where it
//! is in it, so each screen it draws is laid on the strip where its rows are
//! found again, by their hashes.
//!
//! The rows a program does not scroll stand above and below the part it does,
//! which is learned from what stays while the rest moves. A program may also
//! lay something over the first and the last row of its text, as Claude Code
//! does with a header and a button. What those two say is not taken for the
//! text's until the row was seen further in.

use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::sync::Arc;

use super::frame::Row;

/// The most rows that are kept.
const MOST: usize = 3_000;

/// Fewer rows found elsewhere may be there by chance.
const LEAST: usize = 2;

/// The fewest where most of the screen is unknown, as after a jump. The end of
/// one function looks like that of another.
const LEAST_FAR: usize = 4;

/// What a program's screen says, row by row.
pub(super) type Screen = Vec<Arc<Row>>;

/// What a new screen was on the strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Joined {
    /// The program went on by so many rows, up when it is less than 0.
    By(i64),
    /// Part of it is of another place than the rest, as when only some of its
    /// rows were drawn by now.
    Torn,
    /// Nothing says where it belongs.
    Nowhere,
}

struct Slot {
    row: Arc<Row>,
    /// Whether it was seen away from the edges, where nothing lies over it.
    sure: bool,
}

pub(super) struct Strip {
    slots: VecDeque<Slot>,
    /// The number of the first slot.
    first: i64,
    /// The rows of the screen that scroll.
    region: Range<usize>,
    /// The number of the screen's top row, had it been one of the text's.
    at: i64,
    screen: Screen,
    /// How often in a row each row of the screen was seen to stay.
    stays: Vec<u8>,
}

/// What a row of a screen did as the rest moved.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Did {
    Move,
    /// It is the one that was there, and another was to come.
    Stay,
    /// It is the one that was there, and nobody knows what was to come.
    Same,
    Change,
}

impl Strip {
    /// Begins one with two screens, when the second is the first scrolled up
    /// (-1) or down (1).
    pub fn begin(before: &Screen, now: &Screen, heading: i64) -> Option<Self> {
        if before.len() != now.len() {
            return None;
        }
        let was = only_ones(before);
        let mut votes = HashMap::new();
        for (hash, row) in only_ones(now) {
            let by = was.get(&hash).map_or(0, |was| index(*was) - index(row));
            if by * heading > 0 {
                *votes.entry(by).or_insert(0_usize) += 1;
            }
        }
        let (by, found) = votes
            .into_iter()
            .max_by_key(|(by, found)| (*found, -by.abs()))?;
        if found < LEAST {
            return None;
        }
        let mut strip = Self::still(before);
        let region = strip.moved(now, by, true)?;
        strip.cut(index(region.start)..index(region.end));
        strip.region = region.clone();
        for edge in [region.start, region.end - 1] {
            if let Some(slot) = strip.slot_mut(index(edge)) {
                slot.sure = false;
            }
        }
        if strip.is_torn(now, by, &region) {
            return None;
        }
        strip.lay(now, by);
        Some(strip)
    }

    /// One of a single screen, of which nobody knows what scrolls.
    pub fn still(screen: &Screen) -> Self {
        Self {
            slots: screen
                .iter()
                .map(|row| Slot {
                    row: Arc::clone(row),
                    sure: true,
                })
                .collect(),
            first: 0,
            region: 0..screen.len(),
            at: 0,
            screen: screen.clone(),
            stays: vec![u8::MAX; screen.len()],
        }
    }

    /// The number of the screen's top row.
    pub fn at(&self) -> i64 {
        self.at
    }

    /// The rows of the screen that scroll.
    pub fn region(&self) -> Range<usize> {
        self.region.clone()
    }

    pub fn row(&self, number: i64) -> Option<&Arc<Row>> {
        self.slot(number).map(|slot| &slot.row)
    }

    /// The rows nothing lay over, by their numbers.
    pub fn sure_rows(&self) -> impl Iterator<Item = (i64, &Arc<Row>)> {
        (self.first..)
            .zip(&self.slots)
            .filter(|(_, slot)| slot.sure)
            .map(|(number, slot)| (number, &slot.row))
    }

    /// Where the screen's top row may stand with text in all of the region.
    pub fn reach(&self) -> (i64, i64) {
        let (from, to) = (
            self.at + index(self.region.start),
            self.at + index(self.region.end),
        );
        let is_sure = |number: &i64| self.slot(*number).is_some_and(|slot| slot.sure);
        let up = (0..).take_while(|by| is_sure(&(from - by))).count();
        let down = (0..).take_while(|by| is_sure(&(to - 1 + by))).count();
        (
            self.at - index(up.saturating_sub(1)),
            self.at + index(down.saturating_sub(1)),
        )
    }

    /// The program stands at the first (-1) or the last (1) of its text, and
    /// lays nothing over that.
    pub fn ends(&mut self, heading: i64) {
        let row = if heading < 0 {
            self.region.start
        } else {
            self.region.end - 1
        };
        if let Some(slot) = self.slot_mut(self.at + index(row)) {
            slot.sure = true;
        }
        self.forget(heading);
    }

    /// The text has none of the rows above (-1) or below (1) those the program
    /// shows any more. They stay to be seen until the text is back from there.
    pub fn forget(&mut self, heading: i64) {
        let from = self.at + index(self.region.start);
        let to = self.at + index(self.region.end);
        for (number, slot) in (self.first..).zip(&mut self.slots) {
            if (heading < 0 && number < from) || (heading > 0 && number >= to) {
                slot.sure = false;
            }
        }
    }

    /// The cells of the screen's `row` that lie over the text.
    pub fn over(&self, row: usize) -> Option<Range<usize>> {
        let slot = self.slot(self.at + index(row)).filter(|slot| slot.sure)?;
        let shown = &self.screen[row];
        if slot.row.hash == shown.hash {
            return None;
        }
        let differs = |col: &usize| !shown.has_cell_of(&slot.row, *col);
        let cols = 0..shown.cols();
        let first = cols.clone().find(differs)?;
        let last = cols.rev().find(differs)?;
        Some(first..last + 1)
    }

    /// Lays a new screen on the strip. `driven`: the program is being scrolled,
    /// so that it is most likely near the one before. `surely`: it is whole,
    /// whatever it looks like.
    pub fn join(&mut self, now: &Screen, driven: bool, surely: bool) -> Joined {
        if now.len() != self.screen.len() {
            return Joined::Nowhere;
        }
        let Some(by) = self.find(now, driven) else {
            return Joined::Nowhere;
        };
        if !surely && self.is_torn(now, by, &self.region) {
            return Joined::Torn;
        }
        if by != 0 {
            match self.moved(now, by, false) {
                Some(region) => {
                    // What was taken for text there never was.
                    for row in self.region.clone().filter(|row| !region.contains(row)) {
                        let hash = self.screen[row].hash;
                        if let Some(slot) = self.slot_mut(self.at + index(row))
                            && slot.row.hash == hash
                        {
                            slot.sure = false;
                        }
                    }
                    self.region = region;
                }
                None => return Joined::Nowhere,
            }
        }
        self.lay(now, by);
        Joined::By(by)
    }

    /// How far `now` is from the screen before.
    fn find(&self, now: &Screen, driven: bool) -> Option<i64> {
        let reach = index(self.region.len()) * 3;
        let mut places: HashMap<u64, Vec<i64>> = HashMap::new();
        for number in (self.at - reach).max(self.first)
            ..(self.at + reach + index(now.len())).min(self.first + index(self.slots.len()))
        {
            if let Some(slot) = self.slot(number).filter(|slot| !slot.row.blank) {
                places.entry(slot.row.hash).or_default().push(number);
            }
        }
        // A row that the strip has once tells more than one it has often.
        let mut votes: HashMap<i64, (usize, usize)> = HashMap::new();
        for (hash, row) in only_ones(now) {
            let numbers = places.get(&hash).map_or(&[][..], Vec::as_slice);
            for number in numbers {
                let vote = votes.entry(number - index(row) - self.at).or_default();
                vote.0 += usize::from(numbers.len() == 1);
                vote.1 += 1;
            }
        }
        let (by, (tells, _)) = votes
            .into_iter()
            .max_by_key(|(by, votes)| (*votes, -by.abs()))?;
        let by = if tells == 0 { 0 } else { by };
        let (mut known, mut found, mut other) = (0, 0, 0);
        for row in self.region.clone() {
            let Some(slot) = self.slot(self.at + by + index(row)) else {
                continue;
            };
            known += 1;
            if slot.row.hash == now[row].hash {
                found += usize::from(!slot.row.blank);
            } else if slot.sure && !self.is_edge(row) {
                other += 1;
            }
        }
        let is_it = if by == 0 {
            found >= LEAST && found * 2 >= other && (tells >= LEAST || other == 0)
        } else if driven && by.abs() < index(self.region.len()) {
            tells >= LEAST && found >= other * 2
        } else {
            let is_most = known * 2 >= self.region.len();
            tells >= if is_most { LEAST } else { LEAST_FAR } && found >= other * 3
        };
        is_it.then_some(by)
    }

    fn is_edge(&self, row: usize) -> bool {
        is_edge(&self.region, row)
    }

    /// Whether rows of `now` in `region` are not those the text has there.
    fn is_torn(&self, now: &Screen, by: i64, region: &Range<usize>) -> bool {
        let others = region
            .clone()
            .filter(|row| !is_edge(region, *row))
            .filter(|row| {
                self.slot(self.at + by + index(*row))
                    .is_some_and(|slot| slot.sure && slot.row.hash != now[*row].hash)
            })
            .count();
        others >= LEAST
    }

    fn did(&self, now: &Screen, by: i64, row: usize) -> Did {
        let (is, was) = (&now[row], &self.screen[row]);
        let due = self.slot(self.at + by + index(row));
        match due {
            Some(due) if due.row.hash == is.hash => Did::Move,
            Some(due) if is.hash == was.hash && due.sure => Did::Stay,
            _ if is.hash == was.hash && !is.blank => Did::Same,
            _ => Did::Change,
        }
    }

    /// The rows that scrolled as `now` was drawn: from the first to the last
    /// that went somewhere else, and what is new next to those. What stays
    /// stands at the top or at the foot, so a row between them that looks as it
    /// did is one of the text's that is there twice.
    fn moved(&mut self, now: &Screen, by: i64, begins: bool) -> Option<Range<usize>> {
        let mut stays = vec![false; now.len()];
        let mut went = Vec::new();
        for row in 0..now.len() {
            let did = self.did(now, by, row);
            let same = matches!(did, Did::Stay | Did::Same);
            self.stays[row] = if same {
                self.stays[row].saturating_add(1)
            } else {
                0
            };
            let known = self.region.contains(&row);
            stays[row] = match did {
                Did::Move => false,
                Did::Stay => true,
                // One of the text's may look like the one before it by chance.
                Did::Same => !known || self.stays[row] > 1,
                // What changes by itself outside of the text is none of it.
                Did::Change => !known,
            };
            if did == Did::Move && !now[row].blank && now[row].hash != self.screen[row].hash {
                went.push(row);
            }
        }
        if went.len() < LEAST {
            return None;
        }
        let (first, last) = (*went.first()?, *went.last()?);
        let start = (0..first).rev().find(|row| stays[*row]);
        let end = (last + 1..now.len()).find(|row| stays[*row]);
        // A blank row next to the text says nothing of whether it scrolls.
        let mut region = start.map_or(0, |row| row + 1)..end.unwrap_or(now.len());
        let tells = |row: usize| {
            let is_known = !begins && self.region.contains(&row);
            is_known || !now[row].blank || !self.screen[row].blank
        };
        while region.start < first && !tells(region.start) {
            region.start += 1;
        }
        while region.end > last + 1 && !tells(region.end - 1) {
            region.end -= 1;
        }
        Some(region)
    }

    /// Takes the rows of `now`, `by` further.
    fn lay(&mut self, now: &Screen, by: i64) {
        self.at += by;
        self.screen.clone_from(now);
        let (from, to) = (
            self.at + index(self.region.start),
            self.at + index(self.region.end),
        );
        let end = self.first + index(self.slots.len());
        if from > end || to < self.first {
            self.slots.clear();
            self.first = from;
        }
        let slot = |row: usize, sure| Slot {
            row: Arc::clone(&now[row]),
            sure,
        };
        let row_of = |number: i64, at: i64| usize::try_from(number - at).unwrap_or(0);
        for number in (from..self.first).rev() {
            let row = row_of(number, self.at);
            self.slots.push_front(slot(row, !self.is_edge(row)));
        }
        self.first = self.first.min(from);
        for number in from..to {
            let row = row_of(number, self.at);
            let is_edge = self.is_edge(row);
            if number >= self.first + index(self.slots.len()) {
                self.slots.push_back(slot(row, !is_edge));
                continue;
            }
            let Some(there) = self.slot_mut(number) else {
                continue;
            };
            if !is_edge {
                *there = slot(row, true);
            } else if !there.sure {
                *there = slot(row, false);
            }
        }
        while self.slots.len() > MOST {
            if self.at - self.first > self.first + index(self.slots.len()) - self.at {
                self.slots.pop_front();
                self.first += 1;
            } else {
                self.slots.pop_back();
            }
        }
    }

    /// Keeps the rows with these numbers.
    fn cut(&mut self, to: Range<i64>) {
        while self.first < to.start && self.slots.pop_front().is_some() {
            self.first += 1;
        }
        while self.first + index(self.slots.len()) > to.end && self.slots.pop_back().is_some() {}
    }

    fn slot(&self, number: i64) -> Option<&Slot> {
        self.slots.get(usize::try_from(number - self.first).ok()?)
    }

    fn slot_mut(&mut self, number: i64) -> Option<&mut Slot> {
        self.slots
            .get_mut(usize::try_from(number - self.first).ok()?)
    }
}

fn is_edge(region: &Range<usize>, row: usize) -> bool {
    row == region.start || row + 1 == region.end
}

/// The rows that look like no other, by their hashes. Blank ones and rules say
/// nothing of where they went.
fn only_ones(screen: &Screen) -> HashMap<u64, usize> {
    let mut rows = HashMap::new();
    let mut twice = Vec::new();
    for (row, is) in screen.iter().enumerate().filter(|(_, row)| !row.blank) {
        if rows.insert(is.hash, row).is_some() {
            twice.push(is.hash);
        }
    }
    for hash in twice {
        rows.remove(&hash);
    }
    rows
}

fn index(row: usize) -> i64 {
    i64::try_from(row).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::super::engine::{Engine, Size};
    use super::super::frame;
    use super::*;

    /// A screen of twenty rows: a title, eighteen of the text from line `at` on, and
    /// a foot. `laid`: something lies over the last of the text.
    fn screen(at: usize, laid: bool) -> Screen {
        let mut engine = Engine::new(Size::new(30, 20));
        let mut drawn = "\x1b[1;1Htitle".to_owned();
        for row in 0..18 {
            let line = if (at + row).is_multiple_of(4) {
                "}".to_owned()
            } else {
                format!("line {}", at + row)
            };
            drawn += &format!("\x1b[{};1H{line}", row + 2);
        }
        if laid {
            drawn += "\x1b[19;10H to the end ";
        }
        engine.feed((drawn + "\x1b[20;1Hfoot").as_bytes());
        frame::screen(&engine)
    }

    #[test]
    fn what_stays_does_not_scroll_and_what_moved_is_found() {
        let mut strip = Strip::begin(&screen(50, false), &screen(47, false), -1).unwrap();
        assert_eq!((strip.region(), strip.at()), (1..19, -3));
        assert_eq!(strip.join(&screen(43, false), true, false), Joined::By(-4));
        assert_eq!(strip.join(&screen(45, false), true, false), Joined::By(2));
        assert_eq!(strip.region(), 1..19);
        assert_eq!(
            strip.join(&screen(200, false), true, false),
            Joined::Nowhere
        );
        assert_eq!(strip.at(), -5);
    }

    #[test]
    fn one_that_is_partly_the_last_waits_for_the_rest() {
        let mut strip = Strip::begin(&screen(50, false), &screen(47, false), -1).unwrap();
        let mut torn = screen(45, false);
        torn[14..].clone_from_slice(&screen(47, false)[14..]);
        assert_eq!(strip.join(&torn, true, false), Joined::Torn);
        assert_eq!(strip.join(&screen(45, false), true, false), Joined::By(-2));
    }

    #[test]
    fn what_lies_over_the_text_is_told_from_it() {
        let mut strip = Strip::begin(&screen(50, false), &screen(47, false), -1).unwrap();
        strip.join(&screen(44, true), true, false);
        assert_eq!(strip.over(18), Some(10..20));
        assert_eq!(strip.over(3), None);
        // The text's own row is kept.
        let own = strip.row(strip.at() + 18).unwrap().hash;
        assert_eq!(own, screen(44, false)[18].hash);
    }

    #[test]
    fn a_jump_is_never_taken_for_a_shorter_one() {
        // The last two rows of each function look like those of the others.
        for (every, says) in [(37, 3), (37, 6), (45, 2)] {
            let line = |n: usize| match n % every {
                0 => "  return found".to_owned(),
                1 => "}".to_owned(),
                _ if n.is_multiple_of(says) => format!("  word {n} of it"),
                _ => String::new(),
            };
            let screens: Vec<Screen> = (0..300)
                .map(|at| {
                    let mut engine = Engine::new(Size::new(24, 36));
                    for row in 0..34 {
                        let drawn = format!("\x1b[{};1H{}", row + 1, line(at + row));
                        engine.feed(drawn.as_bytes());
                    }
                    engine.feed(b"\x1b[36;1Hfoot");
                    frame::screen(&engine)
                })
                .collect();
            for from in 150..150 + every {
                let Some(strip) = Strip::begin(&screens[from], &screens[from - 6], -1) else {
                    continue;
                };
                for by in (40..=100_i64).flat_map(|by| [-by, by]) {
                    let to = usize::try_from(index(from) - 6 + by).unwrap();
                    let found = strip.find(&screens[to], false);
                    assert!(found.is_none_or(|found| found == by), "{by}: {found:?}");
                }
            }
        }
    }
}
