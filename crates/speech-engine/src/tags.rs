//! Tags as bytes: a 1 and then seven bytes a tag, or a 0 alone for none.
//!
//! A tag is its kind (one byte), how sure it is (four, little-endian), its case
//! and its mark (one each), each the place in the tables below.

use std::io;

use floti_speech_cleanup::{Case, Kind, Mark, Tag};

use crate::frames::broken;

const KINDS: [Kind; 6] = [
    Kind::Keep,
    Kind::Opener,
    Kind::Filler,
    Kind::Restart,
    Kind::TakenBack,
    Kind::Cue,
];

const CASES: [Case; 4] = [Case::AsIs, Case::Capital, Case::Lower, Case::AllCapitals];

const MARKS: [Option<Mark>; 7] = [
    None,
    Some(Mark::Strip),
    Some(Mark::Comma),
    Some(Mark::Period),
    Some(Mark::Question),
    Some(Mark::Exclamation),
    Some(Mark::Colon),
];

/// The bytes of one tag.
const SIZE: usize = 7;

pub fn bytes(tags: Option<&[Tag]>) -> Vec<u8> {
    let Some(tags) = tags else { return vec![0] };
    let mut bytes = Vec::with_capacity(1 + SIZE * tags.len());
    bytes.push(1);
    for tag in tags {
        bytes.push(place(&KINDS, &tag.kind));
        bytes.extend(tag.sure.to_le_bytes());
        bytes.push(place(&CASES, &tag.case));
        bytes.push(place(&MARKS, &tag.mark));
    }
    bytes
}

/// The tables have every value there is, which a test sees to.
fn place<T: PartialEq>(table: &[T], value: &T) -> u8 {
    table.iter().position(|each| each == value).unwrap_or(0) as u8
}

pub fn read(bytes: &[u8]) -> io::Result<Option<Vec<Tag>>> {
    let wrong = || broken("tags this side does not know");
    match bytes {
        [0] => Ok(None),
        [1, rest @ ..] => {
            let (tags, []) = rest.as_chunks::<SIZE>() else {
                return Err(wrong());
            };
            let tags = tags.iter().map(tag).collect::<Option<_>>();
            tags.map(Some).ok_or_else(wrong)
        }
        _ => Err(wrong()),
    }
}

fn tag(&[kind, a, b, c, d, case, mark]: &[u8; SIZE]) -> Option<Tag> {
    Some(Tag {
        kind: *KINDS.get(usize::from(kind))?,
        sure: f32::from_le_bytes([a, b, c, d]),
        case: *CASES.get(usize::from(case))?,
        mark: *MARKS.get(usize::from(mark))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tag_there_is_comes_back_as_it_was() {
        let mut tags = Vec::new();
        for kind in KINDS {
            for case in CASES {
                for mark in MARKS {
                    tags.push(Tag {
                        kind,
                        sure: 0.1,
                        case,
                        mark,
                    });
                }
            }
        }
        assert_eq!(read(&bytes(Some(&tags))).unwrap(), Some(tags));
        // One more in an enum has to be one more in its table.
        for (kind, place) in KINDS.iter().zip(0..) {
            let known = match kind {
                Kind::Keep => 0,
                Kind::Opener => 1,
                Kind::Filler => 2,
                Kind::Restart => 3,
                Kind::TakenBack => 4,
                Kind::Cue => 5,
            };
            assert_eq!(known, place);
        }
        for (case, place) in CASES.iter().zip(0..) {
            let known = match case {
                Case::AsIs => 0,
                Case::Capital => 1,
                Case::Lower => 2,
                Case::AllCapitals => 3,
            };
            assert_eq!(known, place);
        }
        for (mark, place) in MARKS.iter().zip(0..) {
            let known = match mark {
                None => 0,
                Some(Mark::Strip) => 1,
                Some(Mark::Comma) => 2,
                Some(Mark::Period) => 3,
                Some(Mark::Question) => 4,
                Some(Mark::Exclamation) => 5,
                Some(Mark::Colon) => 6,
            };
            assert_eq!(known, place);
        }
    }

    #[test]
    fn what_is_cut_off_or_unknown_is_an_error() {
        let whole = bytes(Some(&[Tag::default()]));
        for end in (0..whole.len()).filter(|end| *end != 1) {
            assert!(read(&whole[..end]).is_err(), "cut at {end}");
        }
        for (at, unknown) in [(0, 2), (1, 6), (6, 4), (7, 7)] {
            let mut wrong = whole.clone();
            wrong[at] = unknown;
            assert!(read(&wrong).is_err(), "{unknown} at {at}");
        }
        assert!(read(&[0, 0]).is_err());
    }
}
