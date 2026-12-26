//! What a finger selects of a terminal's text, and the links in it. All of it
//! is said in numbers of lines and in cells, so that a scroll keeps it.
//!
//! The lines of the main screen keep their numbers whatever comes after them.
//! A full-screen program draws over its own, so its text is held on a [`Page`]
//! as it was when the finger came, and that is what is seen until the selection
//! is let go. The page takes the rows it lacks from the [`Strip`] as the program
//! is scrolled to them.

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;
use std::sync::Arc;

use super::engine::Engine;
use super::frame::{self, Row};
use super::strip::{Screen, Strip};

/// What ends a word, besides a blank.
const BETWEEN_WORDS: &str = "\"'`()[]{}<>,;|│┃║";

/// What a word or a link does not end with, though it may be in one.
const TAILS: &str = ".:,;!?'\"";

/// What no link has in it.
const NOT_IN_LINKS: &str = "\"<>`{}|\\^│┃║";

/// The most cells looked at to either side for the ends of a word or a link.
const MOST: usize = 4_096;

/// A cell of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    pub line: i64,
    pub col: usize,
}

/// Rows by their numbers.
pub(super) trait Rows {
    fn row(&self, line: i64) -> Option<Arc<Row>>;
}

impl Rows for Engine {
    fn row(&self, line: i64) -> Option<Arc<Row>> {
        frame::row(self, line).map(Arc::new)
    }
}

impl Rows for Strip {
    fn row(&self, line: i64) -> Option<Arc<Row>> {
        Strip::row(self, line).cloned()
    }
}

impl Rows for Screen {
    fn row(&self, line: i64) -> Option<Arc<Row>> {
        self.get(usize::try_from(line).ok()?).cloned()
    }
}

/// A full-screen program's text, held as it was.
pub(super) struct Page {
    rows: BTreeMap<i64, Arc<Row>>,
    /// The rows of the screen that scroll.
    pub region: Range<usize>,
    /// The number of the row at the screen's top, had it been one of the text's.
    pub top: f64,
    /// The screen it began with, until it is known which of its rows scroll.
    whole: Option<usize>,
}

impl Page {
    /// All of a screen, of which nobody knows what scrolls.
    pub fn of_screen(screen: Screen) -> Self {
        Self {
            region: 0..screen.len(),
            top: 0.0,
            whole: Some(screen.len()),
            rows: (0..).zip(screen).collect(),
        }
    }

    /// What is known of the text of a program whose `screen` is on `strip`.
    pub fn of_strip(strip: &Strip, screen: &Screen, top: f64) -> Self {
        let mut rows: BTreeMap<_, _> = strip
            .sure_rows()
            .map(|(number, row)| (number, Arc::clone(row)))
            .collect();
        for (number, row) in (strip.at()..).zip(screen).skip(strip.region().start) {
            if number < strip.at() + index(strip.region().end) {
                rows.entry(number).or_insert_with(|| Arc::clone(row));
            }
        }
        Self {
            rows,
            region: strip.region(),
            top,
            whole: None,
        }
    }

    /// Takes the rows `strip` has and this has not. Answers the lines there may
    /// be a selection in, once it is known which rows of the screen scroll.
    pub fn grow(&mut self, strip: &Strip) -> Option<Range<i64>> {
        let learned = self.whole.take().map(|high| {
            let region = strip.region();
            for row in (0..high).filter(|row| !region.contains(row)) {
                self.rows.remove(&index(row));
            }
            index(region.start)..index(region.end)
        });
        self.region = strip.region();
        for (number, row) in strip.sure_rows() {
            self.rows.entry(number).or_insert_with(|| Arc::clone(row));
        }
        learned
    }

    /// Moves it by what of `by` there is text for, and answers that.
    pub fn shift(&mut self, by: f64) -> f64 {
        let (Some((first, _)), Some((last, _))) =
            (self.rows.first_key_value(), self.rows.last_key_value())
        else {
            return 0.0;
        };
        let least = to_f64(first - index(self.region.start)).min(self.top);
        let most = to_f64(last + 1 - index(self.region.end)).max(self.top);
        let to = (self.top + by).clamp(least, most);
        let went = to - self.top;
        self.top = to;
        went
    }
}

impl Rows for Page {
    fn row(&self, line: i64) -> Option<Arc<Row>> {
        self.rows.get(&line).cloned()
    }
}

/// What is selected.
pub(super) struct Selection {
    /// The numbering its lines are of.
    pub epoch: u64,
    /// What stays while a finger moves the other end.
    fixed: (Place, Place),
    moves: Option<Place>,
    /// The text of a full-screen program, or `None` on the main screen.
    pub page: Option<Page>,
}

impl Selection {
    /// The word at `at`.
    pub fn of_word(epoch: u64, rows: &dyn Rows, at: Place) -> Option<Self> {
        Some(Self {
            epoch,
            fixed: word(rows, at)?,
            moves: None,
            page: None,
        })
    }

    pub fn with_page(self, page: Page) -> Self {
        Self {
            page: Some(page),
            ..self
        }
    }

    /// The first and the last cell of it.
    pub fn ends(&self) -> (Place, Place) {
        let (from, to) = self.fixed;
        self.moves
            .map_or((from, to), |moves| (from.min(moves), to.max(moves)))
    }

    /// A finger takes its first end, or its last one.
    pub fn grab(&mut self, first: bool) {
        let (from, to) = self.ends();
        let (moves, stays) = if first { (from, to) } else { (to, from) };
        self.fixed = (stays, stays);
        self.moves = Some(moves);
    }

    /// Has the end that a finger holds at `to`.
    pub fn drag(&mut self, to: Place) {
        self.moves = Some(to);
    }

    pub fn set(&mut self, from: Place, to: Place) {
        self.fixed = (from, to);
        self.moves = None;
    }

    /// Moves its ends into `lines`.
    pub fn bring_into(&mut self, lines: &Range<i64>) {
        let bring = |place: Place| Place {
            line: place.line.clamp(lines.start, lines.end - 1),
            ..place
        };
        self.fixed = (bring(self.fixed.0), bring(self.fixed.1));
        self.moves = self.moves.map(bring);
    }

    /// The cells of `line` that are selected, of a row with `cols` of them.
    /// `is_spacer`: whether one is the second half of a wide character.
    pub fn cells(
        &self,
        line: i64,
        cols: usize,
        is_spacer: impl Fn(usize) -> bool,
    ) -> Option<Range<usize>> {
        let (from, to) = self.ends();
        if line < from.line || line > to.line {
            return None;
        }
        let mut start = if line == from.line { from.col } else { 0 };
        let mut end = if line == to.line { to.col + 1 } else { cols };
        // Both halves of a wide character are.
        if start > 0 && is_spacer(start) {
            start -= 1;
        }
        if is_spacer(end) {
            end += 1;
        }
        Some(start.min(cols)..end.min(cols))
    }

    /// What it says, or `None` when that is nothing but blanks. A line that
    /// takes several rows is one, and the blanks that fill a row are none of it.
    pub fn text(&self, rows: &dyn Rows) -> Option<String> {
        let (from, to) = self.ends();
        let mut text = String::new();
        for line in from.line..=to.line {
            let mut goes_on = false;
            if let Some(row) = rows.row(line)
                && let Some(cells) = self.cells(line, row.cols(), |col| row.is_spacer(col))
            {
                goes_on = row.wraps && cells.end == row.cols();
                let begins = text.len();
                cells.for_each(|col| row.write(col, &mut text));
                if !goes_on {
                    let kept = text[begins..].trim_end_matches(' ').len();
                    text.truncate(begins + kept);
                }
            }
            if line < to.line && !goes_on {
                text.push('\n');
            }
        }
        (!text.trim().is_empty()).then_some(text)
    }

    /// Everything there is on its page.
    pub fn take_page(&mut self) {
        let Some(page) = &self.page else {
            return;
        };
        if let (Some((first, _)), Some((last, row))) =
            (page.rows.first_key_value(), page.rows.last_key_value())
        {
            let (from, to) = (*first, *last);
            let col = row.cols().saturating_sub(1);
            self.set(Place { line: from, col: 0 }, Place { line: to, col });
        }
    }
}

/// The character there, or `None` for the second half of one.
fn char_at(rows: &dyn Rows, at: Place) -> Option<char> {
    rows.row(at.line)?.char(at.col)
}

/// The cell before, on the row above where that goes on in this one.
fn before(rows: &dyn Rows, at: Place) -> Option<Place> {
    if at.col > 0 {
        return Some(Place {
            col: at.col - 1,
            ..at
        });
    }
    let line = at.line - 1;
    let row = rows.row(line).filter(|row| row.wraps)?;
    Some(Place {
        line,
        col: row.cols() - 1,
    })
}

/// The cell after, on the row below where this one goes on there.
fn after(rows: &dyn Rows, at: Place) -> Option<Place> {
    let row = rows.row(at.line)?;
    if at.col + 1 < row.cols() {
        return Some(Place {
            col: at.col + 1,
            ..at
        });
    }
    let line = at.line + 1;
    (row.wraps && rows.row(line).is_some()).then_some(Place { line, col: 0 })
}

/// The first and the last cell of the word at `at`. What is between words is by
/// itself.
fn word(rows: &dyn Rows, at: Place) -> Option<(Place, Place)> {
    let cols = rows.row(at.line)?.cols();
    let mut at = Place {
        col: at.col.min(cols.checked_sub(1)?),
        ..at
    };
    if at.col > 0 && char_at(rows, at).is_none() {
        at.col -= 1;
    }
    let is_in =
        |place| char_at(rows, place).is_none_or(|c| !is_blank(c) && !BETWEEN_WORDS.contains(c));
    if !is_in(at) {
        return Some((at, at));
    }
    let mut from = at;
    for _ in 0..MOST {
        match before(rows, from) {
            Some(place) if is_in(place) => from = place,
            _ => break,
        }
    }
    let mut to = at;
    for _ in 0..MOST {
        match after(rows, to) {
            Some(place) if is_in(place) => to = place,
            _ => break,
        }
    }
    while to > at && char_at(rows, to).is_some_and(|c| TAILS.contains(c)) {
        let Some(place) = before(rows, to) else {
            break;
        };
        to = place;
    }
    Some((from, to))
}

/// Where the link at `at` leads, one the program marked or one that is written
/// out. Only what a browser opens is one.
pub(super) fn link(rows: &dyn Rows, at: Place) -> Option<String> {
    let row = rows.row(at.line)?;
    if let Some(marked) = row.link(at.col) {
        return is_web(marked).then(|| marked.to_owned());
    }
    let is_in = |place| {
        char_at(rows, place)
            .is_none_or(|c| !is_blank(c) && !c.is_control() && !NOT_IN_LINKS.contains(c))
    };
    if !is_in(at) {
        return None;
    }
    let mut run = VecDeque::from([at]);
    let mut from = at;
    while run.len() < MOST {
        match before(rows, from).or_else(|| broken_before(rows, from)) {
            Some(place) if is_in(place) => from = place,
            _ => break,
        }
        run.push_front(from);
    }
    let tapped = run.len() - 1;
    let mut to = at;
    while run.len() < MOST {
        match after(rows, to).or_else(|| broken_after(rows, to)) {
            Some(place) if is_in(place) => to = place,
            _ => break,
        }
        run.push_back(to);
    }
    let chars: Vec<char> = run
        .iter()
        .map(|place| char_at(rows, *place).unwrap_or('\0'))
        .collect();
    let start = (0..=tapped)
        .rev()
        .find(|&from| begins_web(&chars[from..]))?;
    let mut end = chars.len();
    loop {
        let last = *chars[start..end].last()?;
        let is_unpaired = |open: char| {
            let count = |of: char| chars[start..end].iter().filter(|c| **c == of).count();
            count(last) > count(open)
        };
        let is_tail = match last {
            ')' => is_unpaired('('),
            ']' => is_unpaired('['),
            '\0' => true,
            _ => TAILS.contains(last),
        };
        if !is_tail {
            break;
        }
        end -= 1;
    }
    let link: String = chars[start..end].iter().filter(|c| **c != '\0').collect();
    (tapped < end && is_web(&link)).then_some(link)
}

/// The cell after the last of a full row, where a program broke a link itself.
fn broken_after(rows: &dyn Rows, at: Place) -> Option<Place> {
    let row = rows.row(at.line)?;
    let next = Place {
        line: at.line + 1,
        col: 0,
    };
    (at.col + 1 == row.cols() && !row.wraps && goes_on(&*rows.row(next.line)?)).then_some(next)
}

fn broken_before(rows: &dyn Rows, at: Place) -> Option<Place> {
    let above = rows.row(at.line - 1)?;
    let is_broken = at.col == 0 && !above.wraps && goes_on(&*rows.row(at.line)?);
    is_broken.then_some(Place {
        line: at.line - 1,
        col: above.cols() - 1,
    })
}

/// Whether a row begins with what looks like the rest of a link, and not like
/// a word that follows one.
fn goes_on(row: &Row) -> bool {
    let run: Vec<char> = (0..row.cols())
        .map_while(|col| row.char(col).filter(|c| !is_blank(*c)))
        .collect();
    !begins_web(&run)
        && run
            .iter()
            .any(|c| c.is_ascii_digit() || "/?&=%#_".contains(*c))
}

fn begins_web(chars: &[char]) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        chars.len() > scheme.len()
            && scheme
                .chars()
                .zip(chars)
                .all(|(one, other)| one == other.to_ascii_lowercase())
    })
}

fn is_web(link: &str) -> bool {
    let chars: Vec<char> = link.chars().collect();
    begins_web(&chars) && !chars.iter().any(|c| c.is_control() || c.is_whitespace())
}

fn is_blank(c: char) -> bool {
    c.is_whitespace()
}

fn index(row: usize) -> i64 {
    i64::try_from(row).unwrap_or(i64::MAX)
}

#[expect(clippy::cast_precision_loss, reason = "no row is that far")]
fn to_f64(rows: i64) -> f64 {
    rows as f64
}

#[cfg(test)]
mod tests {
    use super::super::engine::Size;
    use super::*;

    fn fed(cols: u16, text: &str) -> Engine {
        let mut engine = Engine::new(Size::new(cols, 6));
        engine.feed(text.as_bytes());
        engine
    }

    fn at(line: i64, col: usize) -> Place {
        Place { line, col }
    }

    fn word_at(engine: &Engine, line: i64, col: usize) -> Option<String> {
        Selection::of_word(0, engine, at(line, col))?.text(engine)
    }

    fn link_at(engine: &Engine, line: i64, col: usize) -> Option<String> {
        link(engine, at(line, col))
    }

    #[test]
    fn a_word_ends_at_blanks_and_brackets_and_goes_on_where_its_line_does() {
        let engine = fed(10, "see (src/lib.rs:12). 日本 x");
        assert_eq!(word_at(&engine, 0, 1).as_deref(), Some("see"));
        for (line, col) in [(0, 5), (0, 9), (1, 0), (1, 7)] {
            let word = word_at(&engine, line, col);
            assert_eq!(word.as_deref(), Some("src/lib.rs:12"), "{line} {col}");
        }
        assert_eq!(word_at(&engine, 0, 4).as_deref(), Some("("));
        // Its second half.
        assert_eq!(word_at(&engine, 2, 2).as_deref(), Some("日本"));
        assert_eq!(word_at(&engine, 0, 3), None);
    }

    #[test]
    fn what_wraps_is_one_line_and_what_fills_a_row_is_none_of_it() {
        let engine = fed(10, "one two three\r\n\r\n  four   \r\nfive");
        let mut all = Selection::of_word(0, &engine, at(0, 5)).unwrap();
        all.drag(at(4, 9));
        assert_eq!(
            all.text(&engine).as_deref(),
            Some("two three\n\n  four\nfive")
        );
        // The other way, over the word it began with.
        all.drag(at(0, 0));
        assert_eq!(all.text(&engine).as_deref(), Some("one two"));
    }

    #[test]
    fn an_end_goes_past_the_other_one() {
        let engine = fed(20, "one two three four");
        let mut selection = Selection::of_word(0, &engine, at(0, 5)).unwrap();
        selection.grab(true);
        selection.drag(at(0, 12));
        assert_eq!(selection.text(&engine).as_deref(), Some("o three"));
        selection.grab(false);
        selection.drag(at(0, 0));
        assert_eq!(selection.text(&engine).as_deref(), Some("one two"));
    }

    #[test]
    fn a_link_is_what_is_written_of_it_without_what_follows() {
        let engine = fed(
            60,
            "(see https://a.dev/b_(c)?d=1), or http://e.dev. file:///etc",
        );
        assert_eq!(
            link_at(&engine, 0, 10).as_deref(),
            Some("https://a.dev/b_(c)?d=1")
        );
        assert_eq!(link_at(&engine, 0, 38).as_deref(), Some("http://e.dev"));
        for col in [0, 2, 28, 31, 50] {
            assert_eq!(link_at(&engine, 0, col), None, "{col}");
        }
    }

    #[test]
    fn a_link_goes_on_in_the_next_row_whoever_broke_it() {
        let link = "https://a.dev/one/two/three?x=4";
        let wrapped = fed(12, &format!("{link} end"));
        // A program that breaks its text itself moves to each row.
        let broken = fed(12, "https://a.de\x1b[2Hv/one/two/th\x1b[3Hree?x=4 end");
        for engine in [&wrapped, &broken] {
            for line in 0..3 {
                assert_eq!(link_at(engine, line, 3).as_deref(), Some(link));
            }
            assert_eq!(link_at(engine, 2, 9), None);
        }
        let ends = fed(12, "https://a.de\x1b[2Hnext words");
        assert_eq!(link_at(&ends, 0, 3).as_deref(), Some("https://a.de"));
        assert_eq!(link_at(&ends, 1, 1), None);
    }

    #[test]
    fn a_marked_link_leads_where_the_program_says_and_only_to_the_web() {
        let engine = fed(
            40,
            "\x1b]8;;https://a.dev/x\x07docs\x1b]8;;\x07 \x1b]8;;file:///etc\x07http://b.dev\x1b]8;;\x07",
        );
        assert_eq!(link_at(&engine, 0, 1).as_deref(), Some("https://a.dev/x"));
        assert_eq!(link_at(&engine, 0, 4), None);
        assert_eq!(link_at(&engine, 0, 8), None);
    }
}
