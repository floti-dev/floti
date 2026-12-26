//! A window of a terminal's rows, as a view reads it: one block of memory in
//! this machine's byte order, so that no cell crosses into Kotlin or Swift by
//! itself. `include/floti_terminal.h` has the same layout, and so has the
//! Android view's `Frame.kt`.
//!
//! The head, then each row's mark, then the rows' cells, then the characters of
//! cells that hold more than one. A row's hash says whether it has to be drawn
//! again.
//!
//! Colours are ARGB, worked out here: a view knows nothing of a palette.

use std::ops::Range;
use std::sync::{Arc, PoisonError, RwLock};

use alacritty_terminal::grid::{Dimensions, GridCell};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};

use super::engine::Engine;
use super::scroll::Shown;
use super::select::Selection;

pub(super) const HEAD: usize = 176;
pub(super) const ROW: usize = 16;
pub(super) const CELL: usize = 20;

/// The most rows a view may read at once.
const MOST_ROWS: u32 = 1024;

/// The most marks a cell is given with its character. No text has as many, but
/// a program may write any number.
const MOST_MARKS: usize = 16;

/// A row's flags. `EMPTY`: there is no such line.
const EMPTY: u32 = 1;
const WRAPPED: u32 = 1 << 1;

/// A cell's flags.
const BOLD: u16 = 1;
const ITALIC: u16 = 1 << 1;
const STRIKE: u16 = 1 << 2;
const WIDE: u16 = 1 << 3;
/// The second half of a wide character, or the gap before one that wrapped.
const SPACER: u16 = 1 << 4;
/// The cell has several characters: its code is where they start in the
/// frame's text, and its length how many UTF-16 units they are.
const JOINED: u16 = 1 << 5;
const UNDERLINE: u16 = 1 << 6;
const DOUBLE: u16 = 2 << 6;
const CURL: u16 = 3 << 6;
const DOTTED: u16 = 4 << 6;
const DASHED: u16 = 5 << 6;

/// What a view has to know of the program's modes.
const ALTERNATE: u32 = 1;
const ALTERNATE_SCROLL: u32 = 1 << 1;
const MOUSE: u32 = 1 << 2;
const APPLICATION_ARROWS: u32 = 1 << 3;
const BRACKETED_PASTE: u32 = 1 << 4;

/// What nobody coloured: the terminal's ground, its text and its cursor, and
/// what lies under selected text, which may let the ground through. The app says
/// it once for every terminal, from its theme.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Look {
    pub ground: u32,
    pub text: u32,
    pub cursor: u32,
    pub selection: u32,
}

/// The desktop's terminal (`packages/desktop/src/renderer/src/terminal.ts`),
/// until the app says another.
static LOOK: RwLock<Look> = RwLock::new(Look {
    ground: 0xff11_121a,
    text: 0xffc9_d1d9,
    cursor: 0xfff0_c674,
    selection: 0xff2b_4a6f,
});

impl Look {
    fn now() -> Self {
        *LOOK.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every row read from here on is drawn in it. Answers whether it is
    /// another than before.
    pub fn wear(self) -> bool {
        let mut look = LOOK.write().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *look, self) != self
    }
}

// The palette is the same in every theme (DESIGN.md, "Foreign-ground islands").
const NAMED: [u32; 16] = [
    0xff1c_1e26,
    0xffe0_6c75,
    0xff98_c379,
    0xffe5_c07b,
    0xff61_afef,
    0xffc6_78dd,
    0xff56_b6c2,
    0xffab_b2bf,
    0xff5c_6370,
    0xffff_7b86,
    0xffb5_e890,
    0xffff_d68a,
    0xff7c_c4ff,
    0xffdd_93f0,
    0xff6f_d3e0,
    0xffff_ffff,
];

/// What a frame says of the line a view stood at when there is no knowing.
pub(super) const NOWHERE: i64 = i64::MIN;

/// Writes `rows` rows of `engine` from line `top` on. `None` is a terminal with
/// no screen yet, whose frame is a head alone. `stood` is the line the view
/// stood at, as it is numbered now, and `selection` is of these lines.
pub(super) fn write(
    engine: Option<&Engine>,
    change: u64,
    top: i64,
    rows: u32,
    stood: Option<i64>,
    selection: Option<&Selection>,
    into: &mut Vec<u8>,
) {
    into.clear();
    let Some(engine) = engine else {
        into.resize(HEAD, 0);
        put(into, 0, &change.to_ne_bytes());
        put(into, 80, &Look::now().ground.to_ne_bytes());
        put(into, 96, &NOWHERE.to_ne_bytes());
        return;
    };
    let rows = rows.min(MOST_ROWS);
    let term = engine.term();
    let grid = term.grid();
    let colours = Palette::of_now(term.colors());
    let (cols, screen) = (grid.columns(), grid.screen_lines());
    let history = grid.history_size();
    let above = engine.above();
    let count = rows as usize;
    into.resize(HEAD + count * (ROW + cols * CELL), 0);

    let mut text: Vec<u16> = Vec::new();
    let mut cell_at = HEAD + count * ROW;
    for index in 0..count {
        // A view may ask for any line at all.
        let line = top.saturating_add(as_i64(index)).saturating_sub(above);
        let row_at = HEAD + index * ROW;
        if line < -as_i64(history) || line >= as_i64(screen) {
            put(into, row_at + 8, &EMPTY.to_ne_bytes());
            cell_at += cols * CELL;
            continue;
        }
        let row = &grid[Line(i32::try_from(line).unwrap_or(0))];
        let mut hash = Hash::default();
        let cells_at = cell_at;
        for cell in &row[..] {
            let drawn = colours.cell(cell, &mut text, &mut hash);
            into[cell_at..cell_at + CELL].copy_from_slice(&drawn);
            cell_at += CELL;
        }
        let is_spacer =
            |col: usize| col < cols && row[Column(col)].flags.contains(Flags::WIDE_CHAR_SPACER);
        let selected =
            selection.and_then(|selection| selection.cells(line + above, cols, is_spacer));
        if let Some(selected) = selected {
            select(&mut into[cells_at..cell_at], selected, &mut hash);
        }
        put(into, row_at, &hash.0.to_ne_bytes());
        if row[Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
            put(into, row_at + 8, &WRAPPED.to_ne_bytes());
        }
    }
    for unit in &text {
        into.extend_from_slice(&unit.to_ne_bytes());
    }

    let cursor = grid.cursor.point;
    let written = (0..screen)
        .rev()
        .find(|&line| !row_is_empty(&grid[line_at(line)][..]))
        .unwrap_or(0);
    let written = as_i64(written).max(i64::from(cursor.line.0));
    put(into, 0, &change.to_ne_bytes());
    put(into, 8, &top.to_ne_bytes());
    put(into, 16, &(above - as_i64(history)).to_ne_bytes());
    put(into, 24, &above.to_ne_bytes());
    put(into, 32, &(above + i64::from(cursor.line.0)).to_ne_bytes());
    put(into, 40, &(above + written).to_ne_bytes());
    put(into, 48, &engine.epoch().to_ne_bytes());
    put(into, 96, &stood.unwrap_or(NOWHERE).to_ne_bytes());
    put_selection(into, selection);
    let mode = *term.mode();
    let shape = if mode.contains(TermMode::SHOW_CURSOR) {
        match term.cursor_style().shape {
            CursorShape::Block | CursorShape::HollowBlock => 1,
            CursorShape::Underline => 2,
            CursorShape::Beam => 3,
            CursorShape::Hidden => 0,
        }
    } else {
        0
    };
    for (at, value) in [
        (56, as_u32(cols)),
        (60, as_u32(screen)),
        (64, rows),
        (68, as_u32(cursor.column.0)),
        (72, shape),
        (76, modes(mode)),
        (80, colours.of(Color::Named(NamedColor::Background))),
        (84, colours.of(Color::Named(NamedColor::Cursor))),
        (88, as_u32(text.len())),
        (92, 1),
    ] {
        put(into, at, &value.to_ne_bytes());
    }
}

/// A row of a full-screen program's text, as it was drawn.
pub(super) struct Row {
    pub hash: u64,
    /// Nothing is on it, and nothing behind.
    pub blank: bool,
    /// Its line goes on in the next one.
    pub wraps: bool,
    /// The cells the program marked as links, and where those lead.
    links: Vec<(Range<usize>, String)>,
    cells: Vec<u8>,
    text: Vec<u16>,
}

impl Row {
    pub fn cols(&self) -> usize {
        self.cells.len() / CELL
    }

    /// Whether `col` is the second half of a wide character.
    pub fn is_spacer(&self, col: usize) -> bool {
        let is_wide = |col: usize| self.flags(col) & WIDE != 0;
        self.flags(col) & SPACER != 0 && col > 0 && is_wide(col - 1)
    }

    fn flags(&self, col: usize) -> u16 {
        let cell = self.cells.get(col * CELL + 16..col * CELL + 18);
        cell.map_or(0, |flags| u16::from_ne_bytes([flags[0], flags[1]]))
    }

    /// The character at `col`, without its marks, or `None` where there is no
    /// character of its own.
    pub fn char(&self, col: usize) -> Option<char> {
        if self.flags(col) & SPACER != 0 {
            return None;
        }
        let (text, cell) = self.look(col)?;
        if !text.is_empty() {
            return char::decode_utf16(text.iter().copied()).next()?.ok();
        }
        char::from_u32(u32::from_ne_bytes([cell[0], cell[1], cell[2], cell[3]]))
    }

    /// Writes all that is at `col`.
    pub fn write(&self, col: usize, into: &mut String) {
        match self.look(col) {
            Some((text, _)) if !text.is_empty() => into.push_str(&String::from_utf16_lossy(text)),
            _ => into.extend(self.char(col)),
        }
    }

    /// Where the link leads that the program marked at `col`.
    pub fn link(&self, col: usize) -> Option<&str> {
        let marked = self.links.iter().find(|(cols, _)| cols.contains(&col));
        marked.map(|(_, link)| link.as_str())
    }

    /// Whether `col` looks as it does in `other`.
    pub fn has_cell_of(&self, other: &Self, col: usize) -> bool {
        self.look(col) == other.look(col)
    }

    /// What is seen of a cell: its text where that is more than a character,
    /// and all else that is drawn.
    fn look(&self, col: usize) -> Option<(&[u16], &[u8])> {
        let cell = self.cells.get(col * CELL..(col + 1) * CELL)?;
        if u16::from_ne_bytes([cell[16], cell[17]]) & JOINED == 0 {
            return Some((&[], cell));
        }
        let from = u32::from_ne_bytes([cell[0], cell[1], cell[2], cell[3]]) as usize;
        let len = usize::from(u16::from_ne_bytes([cell[18], cell[19]]));
        // Where the text stands is no part of what the cell looks like.
        Some((self.text.get(from..from + len)?, &cell[4..]))
    }
}

/// The rows of a program's screen.
pub(super) fn screen(engine: &Engine) -> Vec<Arc<Row>> {
    let term = engine.term();
    let colours = Palette::of_now(term.colors());
    (0..term.grid().screen_lines())
        .map(|line| Arc::new(row_of(engine, &colours, line_at(line))))
        .collect()
}

/// The row numbered `line`, or `None` when there is none.
pub(super) fn row(engine: &Engine, line: i64) -> Option<Row> {
    let grid = engine.term().grid();
    let line = line.checked_sub(engine.above())?;
    if line < -as_i64(grid.history_size()) || line >= as_i64(grid.screen_lines()) {
        return None;
    }
    let colours = Palette::of_now(engine.term().colors());
    Some(row_of(engine, &colours, Line(i32::try_from(line).ok()?)))
}

fn row_of(engine: &Engine, colours: &Palette, line: Line) -> Row {
    let grid = engine.term().grid();
    let ground = colours.of(Color::Named(NamedColor::Background));
    let nothing = u32::from(' ');
    let row = &grid[line];
    let mut hash = Hash::default();
    let mut text = Vec::new();
    let mut cells = Vec::with_capacity(grid.columns() * CELL);
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    let mut blank = true;
    for (col, cell) in row[..].iter().enumerate() {
        let drawn = colours.cell(cell, &mut text, &mut hash);
        blank &= drawn[0..4] == nothing.to_ne_bytes()
            && drawn[8..12] == ground.to_ne_bytes()
            && !cell
                .flags
                .intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT);
        cells.extend_from_slice(&drawn);
        if let Some(link) = cell.hyperlink() {
            match links.last_mut() {
                Some((cols, last)) if cols.end == col && last == link.uri() => cols.end += 1,
                _ => links.push((col..col + 1, link.uri().to_owned())),
            }
        }
    }
    Row {
        hash: hash.0,
        blank,
        wraps: row[Column(grid.columns() - 1)]
            .flags
            .contains(Flags::WRAPLINE),
        links,
        cells,
        text,
    }
}

/// Has `cols` of a row's cells lie on the selection's colour.
fn select(cells: &mut [u8], cols: Range<usize>, hash: &mut Hash) {
    let colour = Look::now().selection;
    hash.add(u64::from(colour));
    hash.add(as_u64(cols.start) << 32 | as_u64(cols.end));
    for col in cols {
        let at = col * CELL + 8;
        let back = [cells[at], cells[at + 1], cells[at + 2], cells[at + 3]];
        let back = over(colour, u32::from_ne_bytes(back));
        put(cells, at, &back.to_ne_bytes());
    }
}

/// The head's words on what is selected.
fn put_selection(into: &mut [u8], selection: Option<&Selection>) {
    let Some((from, to)) = selection.map(Selection::ends) else {
        return;
    };
    put(into, 144, &1_u32.to_ne_bytes());
    put(into, 148, &as_u32(from.col).to_ne_bytes());
    put(into, 152, &as_u32(to.col).to_ne_bytes());
    put(into, 160, &from.line.to_ne_bytes());
    put(into, 168, &to.line.to_ne_bytes());
}

/// What moves over a full-screen program's screen, for a view to draw there.
pub(super) struct Scrolled<'a> {
    /// Where the rows are that are shown in place of the program's own, or
    /// `None` at rest.
    pub shown: Option<Shown>,
    /// Those rows, and one more.
    pub rows: Vec<Option<Arc<Row>>>,
    /// The cells of the first and of the last one that the program lays over
    /// them.
    pub over: [Range<usize>; 2],
    pub selection: Option<&'a Selection>,
    /// Whether there is more to come of it by itself.
    pub moves: bool,
    /// Steps of the wheel for the app to send, more than 0 for what is older.
    pub steps: i32,
}

/// Writes the rows that scroll, and one more, as [`write`] does. The head says
/// where they go.
pub(super) fn write_scrolled(scrolled: &Scrolled, cols: usize, into: &mut Vec<u8>) {
    into.clear();
    into.resize(HEAD, 0);
    put(into, 96, &NOWHERE.to_ne_bytes());
    put(into, 120, &(u32::from(scrolled.moves) << 1).to_ne_bytes());
    put(into, 124, &scrolled.steps.to_ne_bytes());
    let Some(shown) = &scrolled.shown else {
        return;
    };
    let count = shown.region.len() + 1;
    let top = shown.top + as_i64(shown.region.start);
    into.resize(HEAD + count * (ROW + cols * CELL), 0);
    let mut text: Vec<u16> = Vec::new();
    for index in 0..count {
        let row_at = HEAD + index * ROW;
        let there = scrolled.rows.get(index).and_then(Option::as_ref);
        let Some(row) = there.filter(|row| row.cols() == cols) else {
            put(into, row_at + 8, &EMPTY.to_ne_bytes());
            continue;
        };
        let mut hash = Hash(row.hash);
        let cells_at = HEAD + count * ROW + index * cols * CELL;
        put(into, cells_at, &row.cells);
        let selected = scrolled.selection.and_then(|selection| {
            selection.cells(top + as_i64(index), cols, |col| row.is_spacer(col))
        });
        if let Some(selected) = selected {
            let cells = &mut into[cells_at..cells_at + cols * CELL];
            select(cells, selected, &mut hash);
        }
        put(into, row_at, &hash.0.to_ne_bytes());
        if !row.text.is_empty() {
            let before = as_u32(text.len());
            for at in (cells_at..cells_at + cols * CELL).step_by(CELL) {
                let flags = u16::from_ne_bytes([into[at + 16], into[at + 17]]);
                if flags & JOINED != 0 {
                    let from = [into[at], into[at + 1], into[at + 2], into[at + 3]];
                    let from = u32::from_ne_bytes(from) + before;
                    put(into, at, &from.to_ne_bytes());
                }
            }
            text.extend_from_slice(&row.text);
        }
    }
    for unit in &text {
        into.extend_from_slice(&unit.to_ne_bytes());
    }
    let [first, last] = &scrolled.over;
    put_selection(into, scrolled.selection);
    put(into, 8, &top.to_ne_bytes());
    put(into, 104, &shown.part.to_ne_bytes());
    for (at, value) in [
        (56, as_u32(cols)),
        (60, as_u32(shown.region.len())),
        (64, as_u32(count)),
        (88, as_u32(text.len())),
        (92, 1),
        (112, as_u32(shown.region.start)),
        (116, as_u32(shown.region.end)),
        (120, 1 | u32::from(scrolled.moves) << 1),
        (128, as_u32(first.start)),
        (132, as_u32(first.end)),
        (136, as_u32(last.start)),
        (140, as_u32(last.end)),
    ] {
        put(into, at, &value.to_ne_bytes());
    }
}

fn put(into: &mut [u8], at: usize, bytes: &[u8]) {
    into[at..at + bytes.len()].copy_from_slice(bytes);
}

fn as_i64(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn as_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn as_u64(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn line_at(line: usize) -> Line {
    Line(i32::try_from(line).unwrap_or(0))
}

fn row_is_empty(cells: &[Cell]) -> bool {
    cells.iter().all(GridCell::is_empty)
}

fn modes(mode: TermMode) -> u32 {
    [
        (TermMode::ALT_SCREEN, ALTERNATE),
        (TermMode::ALTERNATE_SCROLL, ALTERNATE_SCROLL),
        (TermMode::MOUSE_MODE, MOUSE),
        (TermMode::APP_CURSOR, APPLICATION_ARROWS),
        (TermMode::BRACKETED_PASTE, BRACKETED_PASTE),
    ]
    .into_iter()
    .filter(|(on, _)| mode.intersects(*on))
    .fold(0, |all, (_, bit)| all | bit)
}

/// The colour a terminal draws `index` in.
pub(super) fn colour(set: &Colors, index: usize) -> Rgb {
    let [_, r, g, b] = Palette::of_now(set).at(index).to_be_bytes();
    Rgb { r, g, b }
}

/// The colours a program set, over the terminal's own.
struct Palette<'a>(&'a Colors, Look);

impl<'a> Palette<'a> {
    fn of_now(set: &'a Colors) -> Self {
        Self(set, Look::now())
    }

    fn of(&self, colour: Color) -> u32 {
        match colour {
            Color::Spec(rgb) => argb(rgb),
            Color::Indexed(index) => self.at(usize::from(index)),
            Color::Named(name) => self.at(match name {
                NamedColor::BrightForeground | NamedColor::DimForeground => {
                    NamedColor::Foreground as usize
                }
                NamedColor::DimBlack
                | NamedColor::DimRed
                | NamedColor::DimGreen
                | NamedColor::DimYellow
                | NamedColor::DimBlue
                | NamedColor::DimMagenta
                | NamedColor::DimCyan
                | NamedColor::DimWhite => name as usize - NamedColor::DimBlack as usize,
                _ => name as usize,
            }),
        }
    }

    fn at(&self, index: usize) -> u32 {
        const BACKGROUND: usize = NamedColor::Background as usize;
        const CURSOR_AT: usize = NamedColor::Cursor as usize;
        if let Some(set) = self.0[index] {
            return argb(set);
        }
        match index {
            0..16 => NAMED[index],
            // Six steps of each of red, green and blue, then 24 greys.
            16..232 => {
                let step = |of: usize| if of == 0 { 0 } else { of * 40 + 55 };
                let at = index - 16;
                rgb(step(at / 36), step(at / 6 % 6), step(at % 6))
            }
            232..=255 => {
                let grey = (index - 232) * 10 + 8;
                rgb(grey, grey, grey)
            }
            BACKGROUND => self.1.ground,
            CURSOR_AT => self.1.cursor,
            _ => self.1.text,
        }
    }

    fn cell(&self, cell: &Cell, text: &mut Vec<u16>, hash: &mut Hash) -> [u8; CELL] {
        let flags = cell.flags;
        let (mut front, mut back) = (self.of(cell.fg), self.of(cell.bg));
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut front, &mut back);
        }
        if flags.contains(Flags::DIM) {
            front = half_way(front, back);
        }
        let mut line = cell.underline_color().map_or(front, |line| self.of(line));
        if flags.contains(Flags::HIDDEN) {
            (front, line) = (back, back);
        }
        let mut drawn = underline(flags);
        for (flag, bit) in [
            (Flags::BOLD, BOLD),
            (Flags::ITALIC, ITALIC),
            (Flags::STRIKEOUT, STRIKE),
            (Flags::WIDE_CHAR, WIDE),
            (Flags::WIDE_CHAR_SPACER, SPACER),
            (Flags::LEADING_WIDE_CHAR_SPACER, SPACER),
        ] {
            if flags.contains(flag) {
                drawn |= bit;
            }
        }
        let mut code = match cell.c {
            '\0' | '\t' => u32::from(' '),
            _ if drawn & SPACER != 0 => u32::from(' '),
            c => u32::from(c),
        };
        let mut len = 0;
        if let Some(marks) = cell.zerowidth()
            && !marks.is_empty()
            && drawn & SPACER == 0
        {
            let from = text.len();
            let mut units = [0; 2];
            for c in std::iter::once(&cell.c).chain(marks.iter().take(MOST_MARKS)) {
                text.extend_from_slice(c.encode_utf16(&mut units));
                hash.add(u64::from(u32::from(*c)));
            }
            drawn |= JOINED;
            // Where the text stands is no part of what the row looks like.
            code = as_u32(from);
            len = u16::try_from(text.len() - from).unwrap_or(0);
        } else {
            hash.add(u64::from(code));
        }
        // A space is seen by its ground alone. Programs leave some behind in the
        // colours of other text, and a cell that has those looks no different.
        let is_lined = flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT);
        if code == u32::from(' ') && drawn & JOINED == 0 && !is_lined {
            (front, line) = (back, back);
            drawn &= SPACER;
        }
        hash.add(u64::from(front) << 32 | u64::from(back));
        hash.add(u64::from(line) << 32 | u64::from(drawn));

        let mut bytes = [0; CELL];
        put(&mut bytes, 0, &code.to_ne_bytes());
        put(&mut bytes, 4, &front.to_ne_bytes());
        put(&mut bytes, 8, &back.to_ne_bytes());
        put(&mut bytes, 12, &line.to_ne_bytes());
        put(&mut bytes, 16, &drawn.to_ne_bytes());
        put(&mut bytes, 18, &len.to_ne_bytes());
        bytes
    }
}

fn underline(flags: Flags) -> u16 {
    [
        (Flags::DOUBLE_UNDERLINE, DOUBLE),
        (Flags::UNDERCURL, CURL),
        (Flags::DOTTED_UNDERLINE, DOTTED),
        (Flags::DASHED_UNDERLINE, DASHED),
        (Flags::UNDERLINE, UNDERLINE),
    ]
    .into_iter()
    .find(|(flag, _)| flags.contains(*flag))
    .map_or(0, |(_, bits)| bits)
}

fn argb(Rgb { r, g, b }: Rgb) -> u32 {
    u32::from_be_bytes([0xff, r, g, b])
}

fn rgb(r: usize, g: usize, b: usize) -> u32 {
    0xff00_0000 | as_u32(r << 16 | g << 8 | b)
}

/// Dim text, as the desktop has it: half of its colour, over what is behind it.
fn half_way(front: u32, back: u32) -> u32 {
    let [_, r, g, b] = front.to_be_bytes();
    let [_, under_r, under_g, under_b] = back.to_be_bytes();
    u32::from_be_bytes([
        0xff,
        r.midpoint(under_r),
        g.midpoint(under_g),
        b.midpoint(under_b),
    ])
}

/// `colour` over an opaque one, as far as it lets that through.
fn over(colour: u32, under: u32) -> u32 {
    let [part, colour @ ..] = colour.to_be_bytes().map(u32::from);
    let [_, under @ ..] = under.to_be_bytes().map(u32::from);
    let mixed = |at: usize| (colour[at] * part + under[at] * (255 - part) + 127) / 255;
    0xff00_0000 | mixed(0) << 16 | mixed(1) << 8 | mixed(2)
}

/// What a row looks like, or a line says, in a number. Every frame hashes each of its cells,
/// so it is a quick one.
#[derive(Default)]
pub(super) struct Hash(pub u64);

impl Hash {
    pub fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::engine::Size;
    use super::*;

    /// A frame, read as a view reads it.
    pub struct Frame<'a>(&'a [u8]);

    impl<'a> Frame<'a> {
        pub fn of(bytes: &'a [u8]) -> Self {
            Self(bytes)
        }

        fn u32(&self, at: usize) -> u32 {
            u32::from_ne_bytes(self.0[at..at + 4].try_into().unwrap())
        }

        fn i64(&self, at: usize) -> i64 {
            i64::from_ne_bytes(self.0[at..at + 8].try_into().unwrap())
        }

        pub fn is_shown(&self) -> bool {
            self.u32(92) == 1
        }

        /// The number of the first row, and how much of it is out of view.
        pub fn top(&self) -> (i64, f64) {
            let part = f64::from_ne_bytes(self.0[104..112].try_into().unwrap());
            (self.i64(8), part)
        }

        /// The rows of the screen that these take the place of.
        pub fn region(&self) -> Option<std::ops::Range<usize>> {
            let region = self.u32(112) as usize..self.u32(116) as usize;
            (self.u32(120) & 1 == 1).then_some(region)
        }

        pub fn moves(&self) -> bool {
            self.u32(120) & 2 == 2
        }

        pub fn steps(&self) -> i32 {
            self.u32(124).cast_signed()
        }

        /// The cells of the first and the last row that are the program's own.
        pub fn over(&self) -> [(u32, u32); 2] {
            [128, 136].map(|at| (self.u32(at), self.u32(at + 4)))
        }

        pub fn is_there(&self, row: usize) -> bool {
            self.row_flags(row) & EMPTY == 0
        }

        /// The line and the column of the first and of the last cell that is
        /// selected.
        pub fn selected(&self) -> Option<((i64, u32), (i64, u32))> {
            let ends = (
                (self.i64(160), self.u32(148)),
                (self.i64(168), self.u32(152)),
            );
            (self.u32(144) == 1).then_some(ends)
        }

        /// What is behind a cell.
        pub fn ground(&self, row: usize, col: usize) -> u32 {
            self.cell(row, col).1[1]
        }

        pub fn stood(&self) -> Option<i64> {
            Some(self.i64(96)).filter(|&line| line != NOWHERE)
        }

        fn hash(&self, row: usize) -> i64 {
            self.i64(HEAD + row * ROW)
        }

        fn row_flags(&self, row: usize) -> u32 {
            self.u32(HEAD + row * ROW + 8)
        }

        /// A cell's code, its colours (text, ground, line), flags and length.
        fn cell(&self, row: usize, col: usize) -> (u32, [u32; 3], u16, u16) {
            let (cols, rows) = (self.u32(56) as usize, self.u32(64) as usize);
            let at = HEAD + rows * ROW + (row * cols + col) * CELL;
            let last = self.u32(at + 16).to_ne_bytes();
            let short = |low: usize| u16::from_ne_bytes([last[low], last[low + 1]]);
            let colours = [self.u32(at + 4), self.u32(at + 8), self.u32(at + 12)];
            (self.u32(at), colours, short(0), short(2))
        }

        pub fn text(&self, row: usize) -> String {
            let (cols, rows) = (self.u32(56) as usize, self.u32(64) as usize);
            let units = HEAD + rows * (ROW + cols * CELL);
            let mut text = String::new();
            for col in 0..cols {
                let (code, _, flags, len) = self.cell(row, col);
                if flags & SPACER != 0 {
                    continue;
                }
                if flags & JOINED == 0 {
                    text.push(char::from_u32(code).unwrap());
                    continue;
                }
                let from = units + code as usize * 2;
                let joined: Vec<u16> = self.0[from..from + usize::from(len) * 2]
                    .chunks(2)
                    .map(|unit| u16::from_ne_bytes([unit[0], unit[1]]))
                    .collect();
                text.push_str(&String::from_utf16(&joined).unwrap());
            }
            text.trim_end().to_owned()
        }
    }

    fn engine(cols: u16, rows: u16, text: &str) -> Engine {
        let mut engine = Engine::new(Size::new(cols, rows));
        engine.feed(text.as_bytes());
        engine
    }

    fn frame(engine: &Engine, top: i64, rows: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        write(Some(engine), 5, top, rows, None, None, &mut bytes);
        bytes
    }

    #[test]
    fn a_window_reaches_into_the_history_and_says_where_the_lines_end() {
        let written: String = (0..10).map(|n| format!("line {n}\r\n")).collect();
        let bytes = frame(&engine(20, 4, &written), 6, 6);
        let frame = Frame::of(&bytes);
        assert_eq!([frame.text(0), frame.text(1)], ["line 6", "line 7"]);
        assert_eq!(frame.row_flags(4), 0);
        assert_eq!(frame.row_flags(5), EMPTY);
        // The first line there is, the screen's top, the cursor and the end.
        assert_eq!([16, 24, 32, 40].map(|at| frame.i64(at)), [0, 7, 10, 10]);
        assert_eq!(frame.i64(0), 5);
    }

    #[test]
    fn what_is_written_ends_at_its_last_row_under_the_cursor() {
        let bytes = frame(&engine(20, 8, "a\r\nb\r\nc\x1b[1;1H"), 0, 1);
        assert_eq!([32, 40].map(|at| Frame::of(&bytes).i64(at)), [0, 2]);
    }

    #[test]
    fn colours_are_the_desktops_and_a_programs_own() {
        let text = "\x1b[31ma\x1b[38;5;208mb\x1b[38;5;244mc\x1b[38;2;1;2;3md\x1b[0;7me\x1b[0;2mf\x1b[0;8mg";
        let bytes = frame(&engine(20, 2, text), 0, 1);
        let of = |col| Frame::of(&bytes).cell(0, col).1;
        let Look { ground, text, .. } = Look::now();
        assert_eq!(of(0), [NAMED[1], ground, NAMED[1]]);
        assert_eq!(of(1)[0], 0xffff_8700);
        assert_eq!(of(2)[0], 0xff80_8080);
        assert_eq!(of(3)[0], 0xff01_0203);
        assert_eq!(of(4)[..2], [ground, text]);
        assert_eq!(of(5)[0], 0xff6d_7179);
        assert_eq!(of(6), [ground; 3]);
        let set = frame(&engine(20, 2, "\x1b]4;1;rgb:10/20/30\x07\x1b[31ma"), 0, 1);
        assert_eq!(Frame::of(&set).cell(0, 0).1[0], 0xff10_2030);
    }

    #[test]
    fn the_theme_colours_only_what_nobody_else_did() {
        let mut set = Colors::default();
        let look = Look {
            ground: 1,
            text: 2,
            cursor: 3,
            ..Look::now()
        };
        let named = [
            NamedColor::Background,
            NamedColor::Foreground,
            NamedColor::Cursor,
            NamedColor::Red,
        ];
        let drawn = |set: &Colors| named.map(|name| Palette(set, look).of(Color::Named(name)));
        assert_eq!(drawn(&set), [1, 2, 3, NAMED[1]]);
        set[NamedColor::Background] = Some(Rgb { r: 9, g: 9, b: 9 });
        assert_eq!(drawn(&set)[0], 0xff09_0909);
    }

    #[test]
    fn styles_wide_characters_and_marks_are_told_apart() {
        let text = "\x1b[1;3;9ma\x1b[0;4:3;58;5;1mb\x1b[0m中e\u{301}";
        let bytes = frame(&engine(20, 2, text), 0, 1);
        let frame = Frame::of(&bytes);
        let flags = |col| frame.cell(0, col).2;
        assert_eq!(flags(0), BOLD | ITALIC | STRIKE);
        assert_eq!(flags(1), CURL);
        assert_eq!(frame.cell(0, 1).1[2], NAMED[1]);
        assert_eq!([flags(2), flags(3)], [WIDE, SPACER]);
        assert_eq!(flags(4), JOINED);
        assert_eq!(frame.text(0), "ab中e\u{301}");
    }

    #[test]
    fn a_cell_with_marks_without_end_is_given_a_few() {
        let text = format!("e{}x", "\u{301}".repeat(70_000));
        let bytes = frame(&engine(20, 2, &text), 0, 1);
        let frame = Frame::of(&bytes);
        assert_eq!(usize::from(frame.cell(0, 0).3), 1 + MOST_MARKS);
        assert_eq!(frame.text(0), format!("e{}x", "\u{301}".repeat(MOST_MARKS)));
    }

    #[test]
    fn a_window_past_every_line_is_empty() {
        for lines in [0, 10] {
            let engine = engine(20, 4, &"\r\n".repeat(lines));
            for top in [i64::MIN, i64::MAX - 1, i64::MAX] {
                let bytes = frame(&engine, top, 3);
                let frame = Frame::of(&bytes);
                assert_eq!([0, 1, 2].map(|row| frame.row_flags(row)), [EMPTY; 3]);
            }
        }
    }

    #[test]
    fn a_row_has_another_hash_once_it_looks_different_and_only_then() {
        let hash = |text: &str, row| {
            let bytes = frame(&engine(20, 2, text), 0, 2);
            Frame::of(&bytes).hash(row)
        };
        // The same row, with other text before it in the frame.
        assert_eq!(hash("a\r\ne\u{301}", 1), hash("o\u{301}\r\ne\u{301}", 1));
        let plain = hash("abc", 0);
        for other in ["abd", "\x1b[1mabc", "\x1b[31mabc", "\x1b[41mabc", "ab c"] {
            assert_ne!(hash(other, 0), plain, "{other:?}");
        }
        // Nobody sees the colour of a space's text, but its ground and its line.
        for same in ["abc\x1b[31m  ", "abc\x1b[1;2;32m "] {
            assert_eq!(hash(same, 0), plain, "{same:?}");
        }
        for other in ["abc\x1b[41m ", "abc\x1b[4m ", "abc\x1b[9m "] {
            assert_ne!(hash(other, 0), plain, "{other:?}");
        }
    }
}
