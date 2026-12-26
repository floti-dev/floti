//! Gives a screen another size, its lines where the terminal behind it has
//! them. The host's screens and the phone's are resized here, so that both
//! show the same.
//!
//! A Windows pseudoconsole knows the rows of its screen and nothing that
//! scrolled off it. When it gets more rows it leaves the new ones blank under
//! the ones it has, wraps those anew by themselves when the columns change too,
//! and draws all of it again from the top. `alacritty_terminal` fills new rows
//! with the lines that scrolled off last, and the pseudoconsole would draw over
//! those. So there they stay above the screen ([`Console::Pseudoconsole`]).
//!
//! It draws the main screen again when a program leaves the alternate one, so
//! the same goes for the main screen while that shows. The alternate one has
//! nothing above it.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line};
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
    if console == Console::Pty || rows <= term.screen_lines() {
        term.resize(Size { cols, rows });
        return;
    }
    let is_wrapped_anew = cols != term.columns();
    let top = on_main_screen(term, |grid| {
        if is_wrapped_anew {
            part_from_history(grid);
        }
        Top::of(grid)
    });
    term.resize(Size { cols, rows });
    on_main_screen(term, |grid| top.restore(grid));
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

/// Ends a line that goes on from the history into the screen where the screen
/// begins: the pseudoconsole wraps what it has of it as a line of its own.
fn part_from_history(grid: &mut Grid<Cell>) {
    if grid.history_size() > 0 && goes_on(grid, Line(-1)) {
        let last = grid.last_column();
        grid[Line(-1)][last].flags.remove(Flags::WRAPLINE);
    }
}

/// Where the screen begins, in a way that holds when it is wrapped anew.
struct Top {
    /// How many lines, each of however many rows, begin there or under it and
    /// end above the cursor's.
    lines: usize,
}

impl Top {
    fn of(grid: &Grid<Cell>) -> Self {
        let above_cursor = 0..grid.cursor.point.line.0;
        let ended = above_cursor.filter(|&line| !goes_on(grid, Line(line)));
        Self {
            lines: ended.count(),
        }
    }

    /// The row it is at, which is less than 0 when it is above the screen.
    fn find(&self, grid: &Grid<Cell>) -> i32 {
        let oldest = grid.topmost_line();
        let mut row = first_row(grid, grid.cursor.point.line);
        for _ in 0..self.lines {
            if row <= oldest {
                break;
            }
            row = first_row(grid, row - 1);
        }
        row.0
    }

    /// Has the screen begin there again, or as far under it as takes the last
    /// row with something on it to the foot.
    fn restore(&self, grid: &mut Grid<Cell>) {
        let foot = grid.bottommost_line().0;
        let last = (grid.cursor.point.line.0..=foot)
            .rev()
            .find(|&line| !grid[Line(line)].is_clear())
            .unwrap_or(grid.cursor.point.line.0);
        let top = self.find(grid).max(last - foot);
        let rows = usize::try_from(top.abs()).unwrap_or(0);
        if top > 0 {
            leave_in_history(grid, rows);
        } else if top < 0 {
            take_from_history(grid, rows);
        }
    }
}

/// Moves the screen's first `rows` rows into the history. Blank ones come at
/// its foot.
fn leave_in_history(grid: &mut Grid<Cell>, rows: usize) {
    // The new rows are blank whatever the program writes with.
    let pen = std::mem::take(&mut grid.cursor.template);
    let screen = Line(0)..grid.bottommost_line() + 1;
    grid.scroll_up(&screen, rows);
    grid.cursor.template = pen;
    grid.cursor.point.line = (grid.cursor.point.line - rows).max(Line(0));
    grid.saved_cursor.point.line = (grid.saved_cursor.point.line - rows).max(Line(0));
}

/// Takes `rows` rows out of the history, for as many blank ones at the
/// screen's foot.
fn take_from_history(grid: &mut Grid<Cell>, rows: usize) {
    let (lines, columns) = (grid.screen_lines(), grid.columns());
    grid.resize(true, lines - rows, columns);
    grid.resize(true, lines, columns);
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

    #[test]
    fn all_else_is_as_the_engine_has_it() {
        let sizes = |console| match console {
            Console::Pty => vec![(60, 16), (30, 16), (80, 16), (30, 10), (80, 6)],
            Console::Pseudoconsole => vec![(60, 6), (30, 6), (80, 6), (30, 10), (80, 10)],
        };
        for console in [Console::Pty, Console::Pseudoconsole] {
            for (cols, rows) in sizes(console) {
                for alternate in ["", "\x1b[?1049hfull screen"] {
                    let mut term = drawn(40, 10, &(lines(long) + alternate));
                    let mut plain = drawn(40, 10, &(lines(long) + alternate));
                    resize(&mut term, &Size { cols, rows }, console);
                    plain.resize(Size { cols, rows });
                    for _ in 0..2 {
                        assert!(term.grid() == plain.grid(), "{console:?} {cols} by {rows}");
                        assert_eq!(term.grid().cursor.point, plain.grid().cursor.point);
                        term.swap_alt();
                        plain.swap_alt();
                    }
                }
            }
        }
    }

    #[test]
    fn a_computer_with_a_windows_build_has_a_pseudoconsole() {
        assert_eq!(Console::of(Some(26_100)), Console::Pseudoconsole);
        assert_eq!(Console::of(None), Console::Pty);
    }
}
