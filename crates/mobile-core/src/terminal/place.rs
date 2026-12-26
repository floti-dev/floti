//! Where a line went when the lines were wrapped anew, or the host sent them
//! again: a view that is scrolled up goes on showing the text it showed.
//!
//! The numbers of the lines say nothing across the two, and neither does the
//! distance from the end, as more may have come meanwhile. So the text is
//! looked for: the line and those after it, each as the program wrote it,
//! however many rows it takes.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;

use super::engine::Engine;
use super::frame::Hash;

/// How many lines are compared. Programs repeat single lines, such as blank
/// ones and rules, and seldom as many in a row.
const COMPARED: usize = 32;

/// What a line that says nothing hashes to.
const BLANK: u64 = 0;

/// A line's text and what follows it.
pub(super) struct Spot {
    /// Hashes of the lines from it on, as they were written.
    texts: Vec<u64>,
    /// How many lines are between it and the last one.
    before_end: usize,
    /// How far into its line it is, in cells.
    cells: usize,
}

/// A line as it was written: its first row, counted from the oldest, and what
/// it says.
struct Written {
    row: usize,
    text: u64,
}

impl Spot {
    /// The line numbered `line`, or `None` when there is none.
    pub fn of(engine: &Engine, line: i64) -> Option<Self> {
        let row = usize::try_from(line - oldest(engine)).ok()?;
        let all = written(engine);
        let at = all.partition_point(|each| each.row <= row).checked_sub(1)?;
        Some(Self {
            texts: all[at..]
                .iter()
                .take(COMPARED)
                .map(|each| each.text)
                .collect(),
            before_end: all.len() - 1 - at,
            cells: (row - all[at].row) * engine.term().columns(),
        })
    }

    /// The number the line has in `engine`: where most of what follows it is
    /// the same, and of several such places the nearest to where it would be if
    /// nothing had come.
    pub fn find(&self, engine: &Engine) -> i64 {
        let all = written(engine);
        let expected = (all.len() - 1).saturating_sub(self.before_end);
        let same = |at: usize| {
            let there = all[at..].iter().map(|each| each.text);
            self.texts
                .iter()
                .zip(there)
                .take_while(|(one, other)| **one == *other)
                .count()
        };
        let best = (0..all.len())
            .max_by_key(|&at| (same(at), std::cmp::Reverse(at.abs_diff(expected))))
            // Blank lines alone are found anywhere.
            .filter(|&at| self.texts[..same(at)].iter().any(|&text| text != BLANK))
            .unwrap_or(expected);
        let next = all.get(best + 1).map_or(usize::MAX, |next| next.row);
        let row = all[best].row + self.cells / engine.term().columns();
        oldest(engine) + i64::try_from(row.min(next - 1)).unwrap_or(0)
    }
}

/// The number of the oldest line there is.
fn oldest(engine: &Engine) -> i64 {
    engine.above() - i64::try_from(engine.term().grid().history_size()).unwrap_or(0)
}

/// Every line down to the cursor's, oldest first. There is always one.
fn written(engine: &Engine) -> Vec<Written> {
    let grid = engine.term().grid();
    let last = Column(grid.columns() - 1);
    let (top, bottom) = (grid.topmost_line(), grid.cursor.point.line);
    let mut all = Vec::new();
    let mut text = Hash::default();
    // Blanks count once something follows them: how many end a line depends on
    // its width.
    let mut blanks: u64 = 0;
    let mut first = 0;
    for (row, line) in (top.0..=bottom.0).enumerate() {
        let cells = &grid[Line(line)];
        for cell in &cells[..] {
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            if matches!(cell.c, ' ' | '\0' | '\t') {
                blanks += 1;
                continue;
            }
            text.add(blanks);
            blanks = 0;
            text.add(u64::from(cell.c));
        }
        if cells[last].flags.contains(Flags::WRAPLINE) && line < bottom.0 {
            continue;
        }
        all.push(Written {
            row: first,
            text: text.0,
        });
        text = Hash::default();
        blanks = 0;
        first = row + 1;
    }
    all
}

#[cfg(test)]
mod tests {
    use floti_screen_resize::Console;

    use super::super::engine::{STEP, Size};
    use super::*;

    fn fed(cols: u16, text: &str) -> Engine {
        let mut engine = Engine::new(Size::new(cols, 4));
        for step in text.as_bytes().chunks(STEP) {
            engine.feed(step);
        }
        engine
    }

    /// Lines of 26 cells, a blank one after each.
    fn lines(range: std::ops::Range<usize>) -> String {
        range
            .map(|n| format!("line {n:03} of a long history\r\n\r\n"))
            .collect()
    }

    fn row(engine: &Engine, number: i64) -> String {
        let line = Line(i32::try_from(number - engine.above()).unwrap());
        engine.term().grid()[line][..]
            .iter()
            .map(|cell| cell.c)
            .collect()
    }

    #[test]
    fn a_line_is_found_at_another_width_and_back() {
        let mut engine = fed(40, &lines(0..50));
        let spot = Spot::of(&engine, 20).unwrap();
        engine.resize(Size::new(10, 4), Console::Pty);
        let narrow = spot.find(&engine);
        assert_eq!(row(&engine, narrow), "line 010 o");
        // Its second row is where the line is once it has one.
        let spot = Spot::of(&engine, narrow + 1).unwrap();
        assert_eq!(spot.find(&engine), narrow + 1);
        engine.resize(Size::new(40, 4), Console::Pty);
        assert!(row(&engine, spot.find(&engine)).starts_with("line 010 of"));
    }

    #[test]
    fn a_line_is_found_in_a_screen_sent_again_with_more_in_it() {
        let engine = fed(40, &lines(0..50));
        // A blank one, as there are many of.
        let spot = Spot::of(&engine, 21).unwrap();
        let again = fed(26, &lines(5..90));
        let found = spot.find(&again);
        assert!(row(&again, found).trim().is_empty());
        assert_eq!(row(&again, found - 1), "line 010 of a long history");
    }

    #[test]
    fn one_whose_text_is_gone_is_as_far_from_the_end() {
        let engine = fed(40, &lines(0..50));
        let spot = Spot::of(&engine, engine.above() - 10).unwrap();
        let other = fed(40, &"other\r\n".repeat(60));
        assert_eq!(spot.find(&other), other.above() - 10);
        assert!(Spot::of(&engine, -1).is_none());
    }
}
