//! The numbers in a text, however they are written: "twenty five", "20 5" and
//! "25" are the same one.

use floti_speech_text::words::plain_apostrophes;

const UNITS: &[&str] = &[
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: &[&str] = &[
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const ORDINALS: &[&str] = &[
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    "eleventh", "twelfth",
];
const SCALES: &[(&str, u64)] = &[
    ("hundred", 100),
    ("thousand", 1_000),
    ("million", 1_000_000),
];
/// The most words one number is said in.
const LONGEST: usize = 8;

/// A number in digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number {
    pub digits: String,
    /// The place of its last word in the text.
    pub place: usize,
}

impl Number {
    /// "One" is mostly no number, and "first, second" may have become a list.
    pub fn counts(&self) -> bool {
        self.digits != "1" && ordinal(&self.digits).is_none()
    }
}

/// The numbers in `text`, in their order.
pub fn numbers_in(text: &str) -> Vec<Number> {
    let mut words: Vec<(String, usize)> = Vec::new();
    for (place, chunk) in text.split_whitespace().enumerate() {
        words.extend(pieces(chunk).into_iter().map(|piece| (piece, place)));
    }
    let mut found = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let ends = (at + 1..=words.len().min(at + LONGEST)).rev();
        let number = ends.into_iter().find_map(|end| {
            let said: Vec<&str> = words[at..end]
                .iter()
                .map(|(word, _)| word.as_str())
                .collect();
            number(&said).map(|digits| (digits, end))
        });
        if let Some((digits, end)) = number {
            found.push(Number {
                digits,
                place: words[end - 1].1,
            });
            at = end;
        } else {
            at += 1;
        }
    }
    found
}

/// The words of a chunk in lower case, a number word in digits: "$1,200" is
/// "1200", "3:30" is "3" and "30", and "2.5" is one.
fn pieces(chunk: &str) -> Vec<String> {
    let chunk = plain_apostrophes(chunk).to_lowercase().replace('\'', "");
    let letters: Vec<char> = chunk.chars().collect();
    let is_digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
    let mut pieces: Vec<String> = Vec::new();
    let mut piece = String::new();
    for (at, letter) in letters.iter().enumerate() {
        let between_digits = at > 0 && is_digit(at - 1) && is_digit(at + 1);
        match letter {
            // "1,200" but not "1,2".
            ',' if between_digits && is_digit(at + 2) && is_digit(at + 3) => {}
            '.' if between_digits && !piece.contains(char::is_alphabetic) => piece.push('.'),
            _ if letter.is_alphanumeric() => piece.push(*letter),
            _ => pieces.push(std::mem::take(&mut piece)),
        }
    }
    pieces.push(piece);
    pieces.retain(|piece| !piece.is_empty());
    pieces.into_iter().map(in_digits).collect()
}

fn in_digits(word: String) -> String {
    let place = |list: &[&str]| list.iter().position(|each| *each == word);
    if let Some(value) = place(UNITS) {
        value.to_string()
    } else if let Some(at) = place(TENS) {
        (20 + 10 * at).to_string()
    } else if let Some(at) = place(ORDINALS) {
        let ending = ["st", "nd", "rd"].get(at).unwrap_or(&"th");
        format!("{}{ending}", at + 1)
    } else {
        word
    }
}

/// The value of "3rd".
fn ordinal(word: &str) -> Option<(u64, &str)> {
    let digits = word.trim_end_matches(char::is_alphabetic);
    let ending = &word[digits.len()..];
    let value = digits.bytes().all(|byte| byte.is_ascii_digit());
    (value && matches!(ending, "st" | "nd" | "rd" | "th"))
        .then(|| digits.parse().ok())
        .flatten()
        .map(|value| (value, ending))
}

fn is_number(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit())
        && (word.chars().all(|c| c.is_ascii_digit() || c == '.') || ordinal(word).is_some())
}

fn scale(word: &str) -> Option<u64> {
    let found = SCALES.iter().find(|(name, _)| *name == word);
    found.map(|(_, value)| *value)
}

/// Digits for number words in a row: 25 for "20 5", 591 for "5 90 1", 3.5 for
/// "3 point 5".
fn number(words: &[&str]) -> Option<String> {
    let (first, last) = (words.first()?, words.last()?);
    if !is_number(first) || !(is_number(last) || scale(last).is_some()) {
        return None;
    }
    let mut done = String::new();
    let (mut total, mut current) = (0_u64, None::<u64>);
    // A number below this still belongs to the one under way.
    let mut room = 0;
    for (at, word) in words.iter().enumerate() {
        let is_whole = word.bytes().all(|byte| byte.is_ascii_digit());
        if is_whole && (*word == "0" || !word.starts_with('0')) {
            let value: u64 = word.parse().ok()?;
            current = Some(match current {
                Some(before) if value < room => before.checked_add(value)?,
                Some(before) => {
                    done += &total.checked_add(before)?.to_string();
                    total = 0;
                    value
                }
                None => value,
            });
            room = if (20..100).contains(&value) && value.is_multiple_of(10) {
                10
            } else {
                0
            };
        } else if let Some(scale) = scale(word) {
            let before = current.filter(|before| *before > 0)?;
            let scaled = before.checked_mul(scale)?;
            if scale == 100 {
                current = Some(scaled);
            } else {
                total = total.checked_add(scaled)?;
                current = Some(0);
            }
            room = scale;
        } else if *word == "and" {
            if room < 100 {
                return None;
            }
        } else {
            let ordinal = ordinal(word);
            if ordinal.is_some() && at + 1 < words.len() {
                return None;
            }
            if let (Some((value, ending)), Some(before)) = (ordinal, current)
                && value < room
            {
                let sum = total.checked_add(before)?.checked_add(value)?;
                return Some(format!("{done}{sum}{ending}"));
            }
            if let Some(before) = current {
                done += &total.checked_add(before)?.to_string();
            }
            (total, current, room) = (0, None, 0);
            match *word {
                "point" | "dot" => done.push('.'),
                word if is_number(word) => done += word,
                _ => return None,
            }
        }
    }
    if let Some(before) = current {
        done += &total.checked_add(before)?.to_string();
    }
    Some(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<(String, usize)> {
        let numbers = numbers_in(text).into_iter();
        numbers.map(|each| (each.digits, each.place)).collect()
    }

    #[test]
    fn a_number_is_the_same_however_it_is_written() {
        for (text, digits) in [
            ("twenty five", "25"),
            ("5 90 one", "591"),
            ("three point 5", "3.5"),
            ("two hundred and six", "206"),
            ("three thousand 4 hundred", "3400"),
            ("$1,200", "1200"),
            ("3:30", "330"),
            ("2.5", "2.5"),
            ("twenty third", "23rd"),
            ("007", "007"),
        ] {
            let last = text.split_whitespace().count() - 1;
            assert_eq!(found(text), [(digits.to_owned(), last)], "{text}");
        }
    }

    #[test]
    fn words_that_are_no_number_are_none() {
        assert_eq!(
            found("Read the point and dot the i's, and a hundred more"),
            []
        );
        assert_eq!(found("the 3pm call"), []);
        assert_eq!(found("99999999999999999999999 years"), []);
        let two = [("4".to_owned(), 1), ("6".to_owned(), 3)];
        assert_eq!(found("between 4 and 6"), two);
    }
}
