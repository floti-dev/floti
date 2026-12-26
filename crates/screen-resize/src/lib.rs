//! Gives a screen another size, its lines where the terminal behind it has
//! them. The host's screens and the phone's are resized here, so that both
//! show the same.
//!
//! A Windows pseudoconsole knows the rows of its screen and nothing that
//! scrolled off it. At another size it wraps those rows anew by themselves and
//! draws them again from the top. It begins with the one it began with, further
//! down when what is written would not fit under that, and never under the
//! cursor. Rows it has over are blank, at its foot.
//!
//! `alacritty_terminal` fills such rows with the lines that scrolled off last,
//! and the pseudoconsole would draw over them. So there the screen begins where
//! the pseudoconsole's does ([`Console::Pseudoconsole`]).
//!
//! It draws the main screen again when a program leaves the alternate one, so
//! the same goes for the main screen while that shows. The alternate one has
//! nothing above it.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, TermMode};

/// What a program's terminal is on its computer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Console {
    /// A pty, which draws nothing by itself.
    #[default]
    Pty,
    /// A Windows pseudoconsole, which draws its screen again at a new size.
    Pseudoconsole,
}

impl Console {
    /// The one of a computer with this Windows build, or `None` for one on
    /// another OS.
    pub fn of(windows_build: Option<u32>) -> Self {
        match windows_build {
            Some(_) => Self::Pseudoconsole,
            None => Self::Pty,
        }
    }
}

/// Gives `term`, whose program runs in `console`, another size.
pub fn resize<T: EventListener>(term: &mut Term<T>, size: &impl Dimensions, console: Console) {
    let (cols, rows) = (size.columns(), size.screen_lines());
    if console == Console::Pseudoconsole {
        // As high as it was, so that no row is cut before it has its place.
        let high = rows.max(term.screen_lines());
        let written = on_main_screen(term, Written::take);
        term.resize(Size { cols, rows: high });
        on_main_screen(term, |grid| written.place(grid, rows));
    }
    term.resize(Size { cols, rows });
}

#[derive(Clone, Copy)]
struct Size {
    cols: usize,
    rows: usize,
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

/// What `act` makes of the main screen, whichever is showing.
fn on_main_screen<T: EventListener, R>(
    term: &mut Term<T>,
    act: impl FnOnce(&mut Grid<Cell>) -> R,
) -> R {
    if !term.mode().contains(TermMode::ALT_SCREEN) {
        return act(term.grid_mut());
    }
    // Going back to the alternate screen clears it.
    let alternate = term.grid().clone();
    term.swap_alt();
    let made = act(term.grid_mut());
    term.swap_alt();
    *term.grid_mut() = alternate;
    made
}

/// What is written on a screen, in a way that holds when it is wrapped anew: by
/// its lines, each of however many rows.
struct Written {
    columns: usize,
    /// Whether the first line began in the history.
    is_cut: bool,
    /// How many lines are above the last one.
    above: usize,
    /// How many are above the cursor's, and how far into that it is, in cells.
    cursor: (usize, usize),
}

impl Written {
    /// Parts the screen from the history, as the pseudoconsole wraps what it has
    /// of a line that goes on from there as one of its own, and keeps the cursor
    /// at the start of the last line, where wrapping moves nothing past it.
    fn take(grid: &mut Grid<Cell>) -> Self {
        let columns = grid.columns();
        let is_cut = grid.history_size() > 0 && goes_on(grid, Line(-1));
        if is_cut {
            grid[Line(-1)][Column(columns - 1)]
                .flags
                .remove(Flags::WRAPLINE);
        }
        let above = |row: Line| {
            let rows = (0..row.0).filter(|&row| !goes_on(grid, Line(row)));
            rows.count()
        };
        let cursor = &grid.cursor;
        let at = cursor.point;
        let first = first_row(grid, at.line);
        // One that waits to wrap is past its cell.
        let cells = to_rows(at.line.0 - first.0) * columns
            + at.column.0
            + usize::from(cursor.input_needs_wrap);
        let last = first_row(grid, last_row(grid, at.line));
        let written = Self {
            columns,
            is_cut,
            above: above(last),
            cursor: (above(at.line), cells),
        };
        grid.cursor.point = Point::new(last, Column(0));
        grid.cursor.input_needs_wrap = false;
        written
    }

    /// Has the first of `rows` rows be the one the pseudoconsole begins with,
    /// and the cursor where it was in the text.
    fn place(&self, grid: &mut Grid<Cell>, rows: usize) {
        let mut top = first_row(grid, grid.cursor.point.line);
        let mut cursors = top;
        for line in (0..self.above).rev() {
            if top == grid.topmost_line() {
                break;
            }
            top = first_row(grid, top - 1);
            if line == self.cursor.0 {
                cursors = top;
            }
        }
        if self.is_cut && self.columns == grid.columns() && top > grid.topmost_line() {
            // Nothing was wrapped anew.
            let last = grid.last_column();
            grid[Line(top.0 - 1)][last].flags.insert(Flags::WRAPLINE);
        }
        let (cursor, waits) = place_in(grid, cursors, self.cursor.1);

        let last = last_row(grid, cursor.line);
        let begins = (last - (rows - 1)).min(cursor.line).max(top);
        let lines = grid.screen_lines();
        if begins > Line(0) {
            leave_in_history(grid, to_rows(begins.0));
        } else if begins < Line(0) {
            grid.resize(true, lines + to_rows(-begins.0), grid.columns());
        }
        grid.cursor.point = Point::new(Line(cursor.line.0 - begins.0), cursor.column);
        grid.cursor.input_needs_wrap = waits;
        // The cursor is in the rows that stay, so those at the foot go.
        let columns = grid.columns();
        grid.resize(true, lines, columns);
    }
}

/// The place `cells` into the line whose first row is `first`, and whether the
/// cursor waits to wrap there.
fn place_in(grid: &Grid<Cell>, first: Line, cells: usize) -> (Point, bool) {
    let columns = grid.columns();
    let mut end = first;
    while end < grid.bottommost_line() && goes_on(grid, end) {
        end += 1;
    }
    let room = (to_rows(end.0 - first.0) + 1) * columns;
    if cells >= room {
        return (Point::new(end, grid.last_column()), cells == room);
    }
    (
        Point::new(first + cells / columns, Column(cells % columns)),
        false,
    )
}

/// The last row with something on it, or the cursor's when that is under it.
fn last_row(grid: &Grid<Cell>, cursor: Line) -> Line {
    (cursor.0..=grid.bottommost_line().0)
        .rev()
        .map(Line)
        .find(|&row| !grid[row].is_clear())
        .unwrap_or(cursor)
}

/// A count of rows, which is never less than 0.
fn to_rows(count: i32) -> usize {
    usize::try_from(count).unwrap_or(0)
}

/// Moves the screen's first `rows` rows into the history. Blank ones come at
/// its foot.
fn leave_in_history(grid: &mut Grid<Cell>, rows: usize) {
    // The new rows are blank whatever the program writes with.
    let pen = std::mem::take(&mut grid.cursor.template);
    let screen = Line(0)..grid.bottommost_line() + 1;
    grid.scroll_up(&screen, rows);
    grid.cursor.template = pen;
    grid.saved_cursor.point.line = (grid.saved_cursor.point.line - rows).max(Line(0));
}

/// The first row of the line that `row` is of.
fn first_row(grid: &Grid<Cell>, mut row: Line) -> Line {
    while row > grid.topmost_line() && goes_on(grid, row - 1) {
        row -= 1;
    }
    row
}

/// Whether the line in this row goes on in the next one.
fn goes_on(grid: &Grid<Cell>, row: Line) -> bool {
    let last: Column = grid.last_column();
    grid[row][last].flags.contains(Flags::WRAPLINE)
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor};

    use super::*;

    type Screen = Term<VoidListener>;

    fn feed(term: &mut Screen, text: &str) {
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new()
            .advance(term, text.as_bytes());
    }

    fn drawn(cols: usize, rows: usize, text: &str) -> Screen {
        let mut term = Term::new(Config::default(), &Size { cols, rows }, VoidListener);
        feed(&mut term, text);
        term
    }

    fn made(term: &mut Screen, cols: usize, rows: usize) {
        resize(term, &Size { cols, rows }, Console::Pseudoconsole);
    }

    fn row(term: &Screen, line: i32) -> String {
        let row = &term.grid()[Line(line)];
        let text: String = row[..].iter().map(|cell| cell.c).collect();
        text.trim_end().to_owned()
    }

    /// Every row there is, from the oldest, one after the other.
    fn all(term: &Screen) -> String {
        let grid = term.grid();
        (grid.topmost_line().0..=grid.bottommost_line().0)
            .map(|line| row(term, line))
            .collect()
    }

    /// Every cell and the cursor; the engine compares its spare rows too.
    fn assert_same(one: &Screen, other: &Screen, what: &str) {
        let (one, other) = (one.grid(), other.grid());
        assert_eq!(one.history_size(), other.history_size(), "{what}");
        assert_eq!(one.screen_lines(), other.screen_lines(), "{what}");
        assert_eq!(one.columns(), other.columns(), "{what}");
        for line in one.topmost_line().0..=one.bottommost_line().0 {
            let (row, same) = (&one[Line(line)][..], &other[Line(line)][..]);
            assert!(row == same, "{what}: line {line}");
        }
        assert_eq!(one.cursor.point, other.cursor.point, "{what}");
        let waits = (one.cursor.input_needs_wrap, other.cursor.input_needs_wrap);
        assert_eq!(waits.0, waits.1, "{what}");
    }

    fn short(n: usize) -> String {
        format!("line {n:02}")
    }

    /// 48 columns.
    fn long(n: usize) -> String {
        format!("line {n:02} {}", "w".repeat(40))
    }

    /// 30 lines, each ended.
    fn lines(line: fn(usize) -> String) -> String {
        (0..30).map(|n| line(n) + "\r\n").collect()
    }

    /// What Windows 11's pseudoconsole was recorded to write once it had
    /// `count` rows: the ones it has, from the top, and the cursor.
    fn repaint(rows: &[String], count: usize, cursor: usize) -> String {
        let all: Vec<_> = (0..count)
            .map(|n| rows.get(n).cloned().unwrap_or_default() + "\x1b[K")
            .collect();
        format!(
            "\x1b[?25l\x1b[H{}\x1b[{cursor};1H\x1b[?25h",
            all.join("\r\n")
        )
    }

    #[test]
    fn new_rows_are_blank_and_the_history_stays() {
        for cols in [60, 80] {
            let mut term = drawn(60, 10, &(lines(short) + "\x1b[41m"));
            made(&mut term, cols, 16);
            let grid = term.grid();
            assert_eq!(grid.history_size(), 21);
            assert_eq!(row(&term, -1), "line 20");
            assert_eq!(row(&term, 0), "line 21");
            assert_eq!(grid.cursor.point.line.0, 9);
            assert!((9..16).all(|line| grid[Line(line)].is_clear()));
            assert_eq!(grid.cursor.template.bg, Color::Named(NamedColor::Red));

            let rows: Vec<_> = (21..30).map(short).collect();
            feed(&mut term, &repaint(&rows, 16, 10));
            assert_eq!(all(&term), (0..30).map(short).collect::<String>());
        }
    }

    #[test]
    fn a_line_cut_by_the_top_is_whole_above_and_on_the_screen_when_wrapped_wider() {
        let mut term = drawn(30, 10, &lines(long));
        assert_eq!(row(&term, 0), "w".repeat(18));
        made(&mut term, 80, 16);
        assert_eq!(row(&term, 0), "w".repeat(18));
        assert_eq!(row(&term, 1), long(26));
        assert_eq!(term.grid().cursor.point.line.0, 5);

        let rows: Vec<_> = [&long(25)[30..]]
            .into_iter()
            .map(str::to_owned)
            .chain((26..30).map(long))
            .collect();
        feed(&mut term, &repaint(&rows, 16, 6));
        assert_eq!(all(&term), (0..30).map(long).collect::<String>());
    }

    #[test]
    fn a_screen_with_more_than_its_rows_once_wrapped_shows_the_last_of_it() {
        let mut term = drawn(60, 10, &lines(long));
        made(&mut term, 30, 16);
        assert_eq!(row(&term, 0), long(22)[30..]);
        assert_eq!(term.grid().cursor.point.line.0, 15);
        let rows: Vec<_> = [long(22)[30..].to_owned()]
            .into_iter()
            .chain((23..30).map(long))
            .collect();
        // Lines of two rows each go on without a new one.
        let drawn = format!("\x1b[H{}\r\n\x1b[K", rows.join("\x1b[K\r\n"));
        feed(&mut term, &drawn);
        assert_eq!(all(&term), (0..30).map(long).collect::<String>());
    }

    #[test]
    fn a_cleared_screen_wrapped_anew_begins_where_it_did_while_it_has_room() {
        let after = |count: usize, cols: usize| {
            let text: String = (0..count).map(|n| long(n) + "\r\n").collect();
            let mut term = drawn(60, 10, &(lines(short) + "\x1b[H\x1b[2J" + &text));
            made(&mut term, cols, 16);
            term
        };
        let term = after(3, 12);
        assert_eq!(row(&term, 0), long(0)[..12]);
        assert_eq!(row(&term, -1), "line 29");
        assert_eq!(term.grid().cursor.point.line.0, 12);
        // 16 rows and the cursor's, of which the first has no room.
        let term = after(8, 30);
        assert_eq!(row(&term, 0), long(0)[30..]);
        assert_eq!(row(&term, -1), long(0)[..30]);
        assert_eq!(term.grid().cursor.point.line.0, 15);
    }

    #[test]
    fn text_under_the_cursor_stays_on_the_screen() {
        let mut term = drawn(60, 10, &(lines(short) + "\x1b[8A"));
        made(&mut term, 60, 16);
        assert_eq!(row(&term, 0), "line 21");
        assert_eq!(row(&term, 8), "line 29");
        assert_eq!(term.grid().cursor.point.line.0, 1);
    }

    #[test]
    fn the_main_screen_keeps_its_history_behind_the_alternate_one() {
        let mut term = drawn(60, 10, &(lines(short) + "\x1b[?1049h\x1b[Hfull screen"));
        made(&mut term, 80, 16);
        assert_eq!(row(&term, 0), "full screen");
        assert_eq!(term.grid().history_size(), 0);
        assert!(term.mode().contains(TermMode::ALT_SCREEN));
        feed(&mut term, "\x1b[?1049l");
        assert_eq!(term.grid().history_size(), 21);
        assert_eq!(row(&term, 0), "line 21");
        assert_eq!(term.grid().cursor.point.line.0, 9);
    }

    #[test]
    fn no_more_history_is_kept_than_there_is_room_for() {
        let config = Config {
            scrolling_history: 20,
            ..Config::default()
        };
        let mut term = Term::new(config, &Size { cols: 60, rows: 10 }, VoidListener);
        feed(&mut term, &lines(short));
        made(&mut term, 60, 16);
        assert_eq!(term.grid().history_size(), 20);
        assert_eq!(row(&term, -20), "line 01");
        assert_eq!(row(&term, 0), "line 21");
    }

    /// What Windows 11's pseudoconsole was recorded to show of 30 lines of 48
    /// columns at another size: its first row, and the cursor's.
    #[test]
    fn the_screen_begins_where_a_pseudoconsoles_does() {
        const UP: &str = "\x1b[4A";
        let half = |n| long(n)[30..].to_owned();
        let begun = |n| long(n)[..30].to_owned();
        for (from, up, to, first, cursor) in [
            // Wider, with as many rows, more and fewer.
            ((30, 10), "", (80, 10), half(25), 5),
            ((30, 11), "", (80, 11), long(25), 5),
            ((30, 10), "", (80, 16), half(25), 5),
            ((30, 10), "", (80, 8), half(25), 5),
            ((30, 10), "", (80, 5), long(26), 4),
            ((30, 10), "", (80, 4), long(27), 3),
            ((30, 10), UP, (80, 8), half(25), 3),
            ((30, 10), UP, (80, 3), long(27), 1),
            // As wide.
            ((30, 10), "", (30, 16), half(25), 9),
            ((80, 10), UP, (80, 6), long(24), 2),
            // Narrower.
            ((80, 10), "", (30, 10), half(25), 9),
            ((80, 10), "", (30, 6), half(27), 5),
            ((80, 10), UP, (30, 10), begun(25), 2),
            ((80, 10), UP, (30, 6), begun(26), 0),
        ] {
            for (enter, leave) in [("", ""), ("\x1b[?1049h", "\x1b[?1049l")] {
                let what = format!("{from:?} to {to:?} {up:?} {enter:?}");
                let mut term = drawn(from.0, from.1, &(lines(long) + up + enter));
                made(&mut term, to.0, to.1);
                feed(&mut term, leave);
                assert_eq!(term.screen_lines(), to.1, "{what}");
                assert_eq!(row(&term, 0), first, "{what}");
                let at = term.grid().cursor.point;
                assert_eq!((at.line.0, at.column.0), (cursor, 0), "{what}");
                // The last has no room for a line under the cursor.
                let kept = if cursor == 0 { 29 } else { 30 };
                let expected: String = (0..kept).map(long).collect();
                assert_eq!(all(&term), expected, "{what}");
            }
        }
    }

    #[test]
    fn a_line_cut_by_the_top_is_still_one_when_nothing_is_wrapped_anew() {
        let mut term = drawn(30, 10, &lines(long));
        made(&mut term, 30, 16);
        assert!(goes_on(term.grid(), Line(-1)));
        made(&mut term, 80, 16);
        assert!(!goes_on(term.grid(), Line(-1)));
    }

    #[test]
    fn the_cursor_stays_at_its_character() {
        // Within its line, at its end, and waiting to wrap there.
        for (left, cols, line, column, waits) in [
            (0, 80, 4, 48, false),
            (0, 48, 4, 47, true),
            (0, 24, 9, 23, true),
            (10, 80, 4, 38, false),
        ] {
            let back = if left > 0 {
                format!("\x1b[1A\x1b[{}G", 48 - left + 1)
            } else {
                String::new()
            };
            // At 47 columns the last character is on a row of its own.
            let mut term = drawn(47, 10, &(lines(long) + &long(30) + &back));
            if left > 0 {
                assert_eq!(term.grid().cursor.point.column.0, 38);
            }
            made(&mut term, cols, 10);
            let cursor = &term.grid().cursor;
            assert_eq!(cursor.point.line.0, line, "at {cols}");
            assert_eq!(cursor.point.column.0, column, "at {cols}");
            assert_eq!(cursor.input_needs_wrap, waits, "at {cols}");
        }
    }

    #[test]
    fn all_else_is_as_the_engine_has_it() {
        let sizes = |console| match console {
            Console::Pty => vec![(60, 16), (30, 16), (80, 16), (30, 10), (80, 6)],
            // Those at which the engine takes nothing out of the history.
            Console::Pseudoconsole => vec![(60, 10), (60, 6), (30, 10), (30, 6)],
        };
        for console in [Console::Pty, Console::Pseudoconsole] {
            for (cols, rows) in sizes(console) {
                for alternate in ["", "\x1b[?1049hfull screen"] {
                    let mut term = drawn(60, 10, &(lines(long) + alternate));
                    let mut plain = drawn(60, 10, &(lines(long) + alternate));
                    resize(&mut term, &Size { cols, rows }, console);
                    plain.resize(Size { cols, rows });
                    for _ in 0..2 {
                        assert_same(&term, &plain, &format!("{console:?} {cols} by {rows}"));
                        term.swap_alt();
                        plain.swap_alt();
                    }
                }
            }
        }
    }

    #[test]
    fn the_alternate_screens_own_content_is_as_the_engine_has_it() {
        for (cols, rows) in [(80, 10), (80, 16), (80, 6), (20, 16), (20, 3)] {
            let text = lines(long) + "\x1b[?1049h" + &lines(short) + "at the foot";
            let (mut term, mut plain) = (drawn(30, 10, &text), drawn(30, 10, &text));
            made(&mut term, cols, rows);
            plain.resize(Size { cols, rows });
            assert_same(&term, &plain, &format!("{cols} by {rows}"));
        }
    }

    #[test]
    fn a_computer_with_a_windows_build_has_a_pseudoconsole() {
        assert_eq!(Console::of(Some(26_100)), Console::Pseudoconsole);
        assert_eq!(Console::of(None), Console::Pty);
    }
}
