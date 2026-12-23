//! QR codes: the modules of one, which clients draw, and one drawn in a
//! terminal.

use qrcode::{Color, EcLevel, QrCode};

/// The light margin a drawn code has on each side, in modules.
const MARGIN: usize = 2;

/// The QR code of `text`: a row of modules each, from the top, `1` for a dark
/// one and `0` for a light one, with no margin. It has the least error
/// correction, for fewer and so larger modules: a screen has no scratches.
///
/// # Errors
///
/// A sentence when `text` is more than a QR code holds.
pub fn rows(text: &str) -> Result<Vec<String>, String> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L)
        .map_err(|err| format!("A QR code could not be made: {err}."))?;
    let module = |color: &Color| match color {
        Color::Dark => '1',
        Color::Light => '0',
    };
    let colors = code.to_colors();
    let rows = colors.chunks(code.width());
    Ok(rows.map(|row| row.iter().map(module).collect()).collect())
}

/// `rows` drawn for a terminal, two rows of modules to a line, black on white
/// whatever the terminal's own colors are.
pub fn drawn(rows: &[String]) -> String {
    const BLACK_ON_WHITE: &str = "\x1b[38;5;16;48;5;231m";
    const PLAIN: &str = "\x1b[0m";
    let dark = |row: usize, column: usize| {
        let row = row.checked_sub(MARGIN).and_then(|row| rows.get(row));
        let column = column.checked_sub(MARGIN);
        row.zip(column)
            .is_some_and(|(row, column)| row.as_bytes().get(column) == Some(&b'1'))
    };
    let width = rows.first().map_or(0, String::len) + 2 * MARGIN;
    let mut drawn = String::new();
    for top in (0..rows.len() + 2 * MARGIN).step_by(2) {
        drawn.push_str(BLACK_ON_WHITE);
        drawn.extend(
            (0..width).map(|column| match (dark(top, column), dark(top + 1, column)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            }),
        );
        drawn.push_str(PLAIN);
        drawn.push('\n');
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_square_and_starts_with_a_finder_pattern() {
        let rows = rows("floti:1:abc").unwrap();
        assert!(rows.iter().all(|row| row.len() == rows.len()));
        for (row, starts) in rows.iter().zip([
            "11111110", "10000010", "10111010", "10111010", "10111010", "10000010", "11111110",
            "00000000",
        ]) {
            assert!(row.starts_with(starts), "{row}");
        }
        assert!(super::rows(&"a".repeat(3000)).is_err());
    }

    #[test]
    fn a_drawn_code_has_two_rows_to_a_line_and_a_light_margin() {
        let drawn = drawn(&["101".into(), "110".into(), "001".into()]);
        let lines: Vec<&str> = (drawn.lines())
            .map(|line| line.split_once('m').unwrap().1.strip_suffix("\x1b[0m"))
            .map(Option::unwrap)
            .collect();
        assert_eq!(lines, ["       ", "  █▄▀  ", "    ▀  ", "       "]);
    }
}
