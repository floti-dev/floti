//! One screen and what scrolled off it: the engine the host keeps its own
//! screens with, so a redraw the host sends comes out as it went in.
//!
//! The engine does not say how many lines have scrolled off, only how many it
//! holds, which stands still once its history is full. A view that is scrolled
//! up has to know, or the text would move under it, so they are counted here:
//! the history has room for more than is kept, and is cut back after each step,
//! so that it always grows by what scrolled off. Only a history that was cleared
//! tells nothing by its length. The engine puts a scrolled-up display back to
//! the end for that, and nothing here uses the display, so it is parked one line
//! up and looked at after each step, as Okena does (`third-party/okena.txt`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::Line;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use floti_screen_resize::{Console, resize};

use super::frame;

/// Lines of history a screen keeps: as many as the host sends.
const HISTORY: usize = 10_000;

/// The most bytes to feed at once. Each can scroll one line at most, but for a
/// few sequences no program writes in a row.
pub(super) const STEP: usize = 4 * 1024;

/// The room for what scrolls before it is counted: in two steps, as the main
/// screen may give way to the alternate one in the first and be back in the
/// second.
const ROOM: usize = 2 * STEP;

/// A size in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Size {
    cols: usize,
    rows: usize,
}

impl Size {
    /// One the engine can hold: a wide character takes two columns.
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols: usize::from(cols.max(2)),
            rows: usize::from(rows.max(1)),
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

/// What the program asked of its terminal, in order.
#[derive(Clone, Default)]
pub(super) struct Asked(Arc<Mutex<Vec<Event>>>);

impl EventListener for Asked {
    fn send_event(&self, event: Event) {
        // Its size in pixels and what was copied are no program's to know.
        if matches!(event, Event::PtyWrite(_) | Event::ColorRequest(..)) {
            self.all().push(event);
        }
    }
}

impl Asked {
    fn all(&self) -> std::sync::MutexGuard<'_, Vec<Event>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) struct Engine {
    term: Term<Asked>,
    asked: Asked,
    parser: Processor,
    size: Size,
    /// Lines that have scrolled off the screen since it was made.
    above: i64,
    epoch: u64,
    /// The history the main screen had when its display was parked, until what
    /// has scrolled since is counted. The alternate screen has none: what the
    /// main one scrolled before it gave way is counted when it is back.
    parked: Option<usize>,
}

impl Engine {
    pub fn new(size: Size) -> Self {
        let config = Config {
            scrolling_history: HISTORY + ROOM,
            ..Config::default()
        };
        let asked = Asked::default();
        Self {
            term: Term::new(config, &size, asked.clone()),
            asked,
            parser: Processor::new(),
            size,
            above: 0,
            epoch: next_epoch(),
            parked: None,
        }
    }

    pub fn term(&self) -> &Term<Asked> {
        &self.term
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// The number of the screen's top line. A line keeps its number while it
    /// scrolls, until [`epoch`](Self::epoch) changes.
    pub fn above(&self) -> i64 {
        self.above
    }

    /// The numbers of the oldest line and of the last one with something on it,
    /// and how many columns they have.
    pub fn written(&self) -> (i64, i64, usize) {
        let grid = self.term.grid();
        let history = i64::try_from(grid.history_size()).unwrap_or(0);
        let last = (0..=grid.bottommost_line().0)
            .rev()
            .find(|line| !grid[Line(*line)].is_clear())
            .unwrap_or(0);
        (
            self.above - history,
            self.above + i64::from(last),
            grid.columns(),
        )
    }

    /// Another for every numbering of lines there has been, in any screen: a
    /// new size wraps them anew.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Applies at most [`STEP`] bytes the program wrote.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.park();
        self.parser.advance(&mut self.term, bytes);
        self.count();
    }

    /// What answers all that the program asked since this was last called.
    pub fn answers(&mut self) -> Vec<u8> {
        let asked = std::mem::take(&mut *self.asked.all());
        let mut answers = Vec::new();
        for event in asked {
            match event {
                Event::PtyWrite(answer) => answers.extend(answer.into_bytes()),
                Event::ColorRequest(index, answer) => {
                    let colour = frame::colour(self.term.colors(), index);
                    answers.extend(answer(colour).into_bytes());
                }
                _ => {}
            }
        }
        answers
    }

    /// When an update the program began and has not ended is to be shown as it
    /// is, or `None` when it is in none.
    pub fn update_due(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Shows an unfinished update as it is.
    pub fn end_update(&mut self) {
        self.park();
        self.parser.stop_sync(&mut self.term);
        self.count();
    }

    /// Has another size, as `console`, which the program runs in, has it.
    pub fn resize(&mut self, size: Size, console: Console) {
        if size == self.size {
            return;
        }
        self.size = size;
        resize(&mut self.term, &size, console);
        self.parked = None;
        self.cut_back();
        self.epoch = next_epoch();
    }

    pub fn alternate(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    fn park(&mut self) {
        if self.parked.is_some() || self.alternate() {
            return;
        }
        let grid = self.term.grid_mut();
        grid.scroll_display(Scroll::Bottom);
        grid.scroll_display(Scroll::Delta(1));
        self.parked = Some(grid.history_size());
    }

    fn count(&mut self) {
        if self.alternate() {
            return;
        }
        let Some(before) = self.parked.take() else {
            return;
        };
        let grid = self.term.grid_mut();
        let now = grid.history_size();
        let scrolled = if before > 0 && grid.display_offset() == 0 {
            // The history was cleared, and these came after.
            now
        } else {
            now.saturating_sub(before)
        };
        grid.scroll_display(Scroll::Bottom);
        self.above += i64::try_from(scrolled).unwrap_or(0);
        self.cut_back();
    }

    /// Keeps [`HISTORY`] lines, and the room for more.
    fn cut_back(&mut self) {
        // The alternate screen has no history, and is to get none.
        if self.alternate() {
            return;
        }
        let grid = self.term.grid_mut();
        if grid.history_size() > HISTORY {
            grid.update_history(HISTORY);
            grid.update_history(HISTORY + ROOM);
        }
    }
}

fn next_epoch() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::index::Column;

    use super::*;

    fn fed(engine: &mut Engine, text: &str) {
        for step in text.as_bytes().chunks(STEP) {
            engine.feed(step);
        }
    }

    fn lines(range: std::ops::Range<usize>) -> String {
        range.map(|n| format!("line {n}\r\n")).collect()
    }

    /// What the line with this number says.
    fn said(engine: &Engine, number: i64) -> String {
        let row = &engine.term.grid()[Line(i32::try_from(number - engine.above).unwrap())];
        let text: String = row[..].iter().map(|cell| cell.c).collect();
        text.trim_end().to_owned()
    }

    #[test]
    fn a_line_keeps_its_number_while_it_scrolls_and_once_the_history_is_full() {
        let mut engine = Engine::new(Size::new(20, 4));
        fed(&mut engine, &lines(0..10));
        assert_eq!(engine.above(), 7);
        assert_eq!(said(&engine, 3), "line 3");
        fed(&mut engine, &lines(10..HISTORY + 5_000));
        let above = i64::try_from(HISTORY + 5_000 - 3).unwrap();
        assert_eq!(engine.above(), above);
        assert_eq!(engine.term.grid().history_size(), HISTORY);
        assert_eq!(said(&engine, 9_000), "line 9000");
    }

    #[test]
    fn a_line_keeps_its_number_over_a_full_screen_program() {
        let mut engine = Engine::new(Size::new(20, 4));
        fed(&mut engine, &lines(0..10));
        let program = format!("{}\x1b[?1049h{}", lines(10..12), lines(0..50));
        fed(&mut engine, &program);
        fed(&mut engine, "\x1b[?1049l");
        assert_eq!(engine.above(), 9);
        assert_eq!(said(&engine, 11), "line 11");
    }

    #[test]
    fn a_region_that_scrolls_by_itself_and_a_cleared_history_leave_the_rest_in_place() {
        let mut engine = Engine::new(Size::new(20, 4));
        fed(&mut engine, &lines(0..10));
        fed(&mut engine, "\x1b[2;4r\x1b[4;1H\n\n\n\x1b[r");
        assert_eq!(engine.above(), 7);
        fed(&mut engine, "\x1b[H\x1b[2J\x1b[3J");
        let cleared = engine.above();
        assert_eq!(engine.term.grid().history_size(), 0);
        fed(&mut engine, &lines(0..5));
        assert_eq!(engine.above(), cleared + 2);
        assert_eq!(said(&engine, cleared), "line 0");
    }

    #[test]
    fn a_region_that_scrolls_by_itself_counts_for_nothing_once_the_history_is_full() {
        let mut engine = Engine::new(Size::new(20, 4));
        fed(&mut engine, &lines(0..HISTORY + 100));
        let above = engine.above();
        fed(&mut engine, "\x1b[2;4r\x1b[4;1H\n\n\n\x1b[r");
        assert_eq!(engine.above(), above);
        assert_eq!(said(&engine, 9_000), "line 9000");
        // One from the top on scrolls its lines off, whatever stays under it.
        fed(&mut engine, "\x1b[1;3r\x1b[3;1H\n\n\x1b[r");
        assert_eq!(engine.above(), above + 2);
        assert_eq!(said(&engine, 9_000), "line 9000");
    }

    #[test]
    fn another_size_numbers_the_lines_anew_and_the_same_one_does_not() {
        let mut engine = Engine::new(Size::new(20, 4));
        let epoch = engine.epoch();
        engine.resize(Size::new(20, 4), Console::Pty);
        assert_eq!(engine.epoch(), epoch);
        engine.resize(Size::new(10, 4), Console::Pty);
        assert_ne!(engine.epoch(), epoch);
        assert_eq!(engine.term.columns(), 10);
    }

    #[test]
    fn a_taller_screen_leaves_a_pseudoconsoles_history_alone_and_goes_on_counting() {
        for (console, held) in [(Console::Pty, 3), (Console::Pseudoconsole, 7)] {
            let mut engine = Engine::new(Size::new(20, 4));
            fed(&mut engine, &lines(0..10));
            engine.resize(Size::new(20, 8), console);
            assert_eq!(engine.term.grid().history_size(), held);
            // It draws its screen again, which the pty's program does not.
            if console == Console::Pseudoconsole {
                fed(&mut engine, "\x1b[H");
                fed(&mut engine, &lines(7..10));
            }
            let (oldest, _, _) = engine.written();
            let above = engine.above();
            fed(&mut engine, &lines(10..30));
            // 30 lines and the cursor's, 8 of them on the screen.
            assert_eq!(engine.above() - above, 23 - i64::try_from(held).unwrap());
            for (number, line) in (oldest..).zip(0..30) {
                assert_eq!(said(&engine, number), format!("line {line}"));
            }
        }
    }

    #[test]
    fn a_wider_pseudoconsole_keeps_each_line_once_and_goes_on_counting() {
        let long = |n: usize| format!("line {n:02} {}", "w".repeat(20));
        let text =
            |range: std::ops::Range<usize>| -> String { range.map(|n| long(n) + "\r\n").collect() };
        // 30 lines of two rows each, which need one once it is wider.
        for (rows, on_screen) in [(9, 5), (12, 5), (4, 4)] {
            let mut engine = Engine::new(Size::new(20, 9));
            fed(&mut engine, &text(0..30));
            engine.resize(Size::new(40, rows), Console::Pseudoconsole);
            let (oldest, last, _) = engine.written();
            assert_eq!(last - engine.above() + 2, on_screen, "{rows} rows");
            let above = engine.above();
            let every = |engine: &Engine, last: i64| -> Vec<String> {
                (oldest..=last).map(|line| said(engine, line)).collect()
            };
            let expected: Vec<_> = (0..30).map(long).collect();
            assert_eq!(every(&engine, last), expected, "{rows} rows");

            fed(&mut engine, &text(30..50));
            let room = i64::from(rows) - on_screen;
            assert_eq!(engine.above(), above + 20 - room, "{rows} rows");
            let expected: Vec<_> = (0..50).map(long).collect();
            assert_eq!(every(&engine, last + 20), expected, "{rows} rows");
        }
    }

    #[test]
    fn a_full_history_stays_full_when_the_screen_gets_taller() {
        let mut engine = Engine::new(Size::new(20, 4));
        fed(&mut engine, &lines(0..HISTORY + 100));
        engine.resize(Size::new(20, 8), Console::Pseudoconsole);
        assert_eq!(engine.term.grid().history_size(), HISTORY);
        let above = engine.above();
        assert_eq!(said(&engine, above), format!("line {}", HISTORY + 97));
        fed(&mut engine, &"\r\n".repeat(6));
        assert_eq!(engine.above(), above + 2);
        assert_eq!(engine.term.grid().history_size(), HISTORY);
    }

    #[test]
    fn an_update_shows_whole_or_once_it_is_late() {
        let mut engine = Engine::new(Size::new(20, 4));
        fed(&mut engine, "old\x1b[?2026h\rnew");
        assert_eq!(engine.term.grid()[Line(0)][Column(0)].c, 'o');
        assert!(engine.update_due().is_some());
        engine.end_update();
        assert_eq!(engine.term.grid()[Line(0)][Column(0)].c, 'n');
        assert!(engine.update_due().is_none());
    }
}
