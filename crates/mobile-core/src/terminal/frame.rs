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

use alacritty_terminal::grid::{Dimensions, GridCell};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};

use super::engine::Engine;

pub(super) const HEAD: usize = 104;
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

// The desktop's terminal (`packages/desktop/src/renderer/src/terminal.ts`). Its
// look is the same in every theme (DESIGN.md, "Foreign-ground islands").
const GROUND: u32 = 0xff11_121a;
const TEXT: u32 = 0xffc9_d1d9;
const CURSOR: u32 = 0xfff0_c674;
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
/// stood at, as it is numbered now.
pub(super) fn write(
    engine: Option<&Engine>,
    change: u64,
    top: i64,
    rows: u32,
    stood: Option<i64>,
    into: &mut Vec<u8>,
) {
    into.clear();
    let Some(engine) = engine else {
        into.resize(HEAD, 0);
        put(into, 0, &change.to_ne_bytes());
        put(into, 80, &GROUND.to_ne_bytes());
        put(into, 96, &NOWHERE.to_ne_bytes());
        return;
    };
    let rows = rows.min(MOST_ROWS);
    let term = engine.term();
    let grid = term.grid();
    let colours = Palette(term.colors());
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
        for cell in &row[..] {
            let drawn = colours.cell(cell, &mut text, &mut hash);
            into[cell_at..cell_at + CELL].copy_from_slice(&drawn);
            cell_at += CELL;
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

fn put(into: &mut [u8], at: usize, bytes: &[u8]) {
    into[at..at + bytes.len()].copy_from_slice(bytes);
}

fn as_i64(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn as_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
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
    let [_, r, g, b] = Palette(set).at(index).to_be_bytes();
    Rgb { r, g, b }
}

/// The colours a program set, over the terminal's own.
struct Palette<'a>(&'a Colors);

impl Palette<'_> {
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
            BACKGROUND => GROUND,
            CURSOR_AT => CURSOR,
            _ => TEXT,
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
        write(Some(engine), 5, top, rows, None, &mut bytes);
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
        assert_eq!(of(0), [NAMED[1], GROUND, NAMED[1]]);
        assert_eq!(of(1)[0], 0xffff_8700);
        assert_eq!(of(2)[0], 0xff80_8080);
        assert_eq!(of(3)[0], 0xff01_0203);
        assert_eq!(of(4)[..2], [GROUND, TEXT]);
        assert_eq!(of(5)[0], 0xff6d_7179);
        assert_eq!(of(6), [GROUND; 3]);
        let set = frame(&engine(20, 2, "\x1b]4;1;rgb:10/20/30\x07\x1b[31ma"), 0, 1);
        assert_eq!(Frame::of(&set).cell(0, 0).1[0], 0xff10_2030);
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
    }
}
