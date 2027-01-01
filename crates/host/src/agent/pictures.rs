//! The pictures an agent's record holds: what a reader tells of one without
//! keeping its bytes, and where the bytes are.
//!
//! A record holds a picture as base64 in one of its lines, or names a file
//! on this computer. A reader gives each as a [`Picture`]: what a client is
//! shown of it, and its [`PictureAt`], which stays in the host.
//! [`crate::conversation`] reads the bytes there when a client asks.
//!
//! Four formats are pictures here (PNG, JPEG, GIF and WebP), told by content
//! and never by what a record calls them. Only the first bytes are decoded
//! for the format and the size in pixels.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use floti_protocol::channels::sessions::BlockPicture;
use serde_json::Value;

use super::live::LineAt;

/// The folder of a launch folder that keeps the pictures its user sent the
/// session.
pub(crate) const SENT_FOLDER: &str = "pictures";

/// Base64 as any agent writes it, with its padding or without.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// How many characters of a picture's base64 tell its format, and its size
/// in every format but JPEG.
pub(crate) const HEAD_CHARS: usize = 64;

/// How many characters of a JPEG's base64 reach its size in most.
const JPEG_HEAD_CHARS: usize = 4096;

/// How far into a picture its size in pixels is looked for: a JPEG has it
/// after whatever its camera wrote, such as a preview.
const HEAD_BYTES: usize = 64 * 1024;

const TAG: &str = "[Image #";

/// Where a picture's bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureAt {
    /// Base64, or a `data:` address of it, in the record's `line`, at the
    /// JSON pointer `pointer`.
    Recorded { line: LineAt, pointer: String },
    /// A file the record names.
    File(PathBuf),
}

/// A picture a record holds or names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub shown: BlockPicture,
    pub at: PictureAt,
}

impl Picture {
    /// About how much memory it takes.
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + match &self.at {
                PictureAt::Recorded { pointer, .. } => pointer.len(),
                PictureAt::File(file) => file.as_os_str().len(),
            }
    }
}

/// What a picture is, by its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl Format {
    /// The format of the picture that starts with `head`, or `None` for
    /// anything else.
    pub fn of(head: &[u8]) -> Option<Self> {
        if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if head.starts_with(b"\xff\xd8\xff") {
            Some(Self::Jpeg)
        } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else {
            None
        }
    }

    /// The format a file's name says it is.
    fn of_name(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        [
            ("png", Self::Png),
            ("jpg", Self::Jpeg),
            ("jpeg", Self::Jpeg),
            ("gif", Self::Gif),
            ("webp", Self::Webp),
        ]
        .into_iter()
        .find_map(|(name, format)| extension.eq_ignore_ascii_case(name).then_some(format))
    }

    pub fn media_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }

    /// What a file of it is called after its name's dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }

    /// The width and height of the picture that starts with `head`, where
    /// `head` reaches them.
    fn pixels(self, head: &[u8]) -> Option<(u32, u32)> {
        let bytes = |from: usize, count: usize| head.get(from..from + count);
        let big = |from, count| {
            Some(
                bytes(from, count)?
                    .iter()
                    .fold(0, |all, &byte| all << 8 | u32::from(byte)),
            )
        };
        let little = |from, count| {
            Some(
                bytes(from, count)?
                    .iter()
                    .rev()
                    .fold(0, |all, &byte| all << 8 | u32::from(byte)),
            )
        };
        match self {
            Self::Png => Some((big(16, 4)?, big(20, 4)?)),
            Self::Gif => Some((little(6, 2)?, little(8, 2)?)),
            Self::Webp => match bytes(12, 4)? {
                b"VP8X" => Some((little(24, 3)? + 1, little(27, 3)? + 1)),
                b"VP8L" => {
                    let sizes = little(21, 4)?;
                    Some(((sizes & 0x3fff) + 1, (sizes >> 14 & 0x3fff) + 1))
                }
                b"VP8 " => Some((little(26, 2)? & 0x3fff, little(28, 2)? & 0x3fff)),
                _ => None,
            },
            Self::Jpeg => {
                let mut at = 2;
                loop {
                    if *head.get(at)? != 0xff {
                        return None;
                    }
                    match *head.get(at + 1)? {
                        // A byte that fills the space before a marker.
                        0xff => at += 1,
                        // Markers with nothing after them.
                        0x01 | 0xd0..=0xd8 => at += 2,
                        // The picture itself: its size was not told.
                        0xd9 | 0xda => return None,
                        // Tables that share the range of the frames' markers.
                        marker @ 0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                            return Some((big(at + 7, 2)?, big(at + 5, 2)?));
                        }
                        _ => at += 2 + big(at + 2, 2)? as usize,
                    }
                }
            }
        }
    }
}

/// The base64 in `text`, which is that alone or a `data:` address of it.
fn base64_in(text: &str) -> Option<&str> {
    match text.strip_prefix("data:") {
        Some(address) => Some(address.split_once(";base64,")?.1),
        None => Some(text),
    }
}

/// How many bytes `encoded` decodes to.
fn decoded_len(encoded: &str) -> u64 {
    encoded.trim_end_matches('=').len() as u64 * 3 / 4
}

/// The bytes of a picture recorded as `text`, where there are no more than
/// `most` of them: `Ok(None)` for more, and `Err` for no base64.
pub(crate) fn decoded(text: &str, most: u64) -> Result<Option<Vec<u8>>, ()> {
    let encoded = base64_in(text).ok_or(())?;
    if decoded_len(encoded) > most {
        return Ok(None);
    }
    BASE64.decode(encoded).map(Some).map_err(drop)
}

/// The picture recorded as `text`, at `pointer` in the record's line
/// `line`, or `None` where that is no picture.
pub fn recorded(text: &str, line: LineAt, pointer: String) -> Option<Picture> {
    let encoded = base64_in(text)?;
    let head = |chars: usize| {
        let most = encoded.len().min(chars);
        BASE64.decode(encoded.get(..most)?).ok()
    };
    let start = head(HEAD_CHARS)?;
    let format = Format::of(&start)?;
    let pixels = match format {
        Format::Jpeg => [JPEG_HEAD_CHARS, HEAD_BYTES / 3 * 4]
            .into_iter()
            .find_map(|chars| format.pixels(&head(chars)?)),
        _ => format.pixels(&start),
    };
    Some(Picture {
        shown: BlockPicture {
            media_type: format.media_type().to_owned(),
            bytes: Some(decoded_len(encoded)),
            width: pixels.map(|(width, _)| width),
            height: pixels.map(|(_, height)| height),
        },
        at: PictureAt::Recorded { line, pointer },
    })
}

/// The pictures among `parts`, a list at the pointer `under` in the record's
/// line `line`, whose picture parts have their base64 at `within`.
pub fn recorded_in(parts: &Value, under: &str, within: &str, line: LineAt) -> Vec<Picture> {
    parts
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(n, part)| {
            let text = part.pointer(within)?.as_str()?;
            recorded(text, line, format!("{under}/{n}{within}"))
        })
        .collect()
}

/// The file at `path` that a record names, where its name says it is a
/// picture. It is not looked at: whether it is one, and there, is found out
/// when it is asked for.
pub fn named(path: &str) -> Option<Picture> {
    let path = Path::new(path);
    let format = Format::of_name(path).filter(|_| path.is_absolute())?;
    Some(Picture {
        shown: BlockPicture {
            media_type: format.media_type().to_owned(),
            bytes: None,
            width: None,
            height: None,
        },
        at: PictureAt::File(path.to_path_buf()),
    })
}

/// `text` without the tags (`[Image #1]`) an agent put before or after it for
/// the pictures that came with it. A text that has them among its words
/// refers to the pictures by them, and stays as it is.
pub fn without_tags(text: &str) -> &str {
    let after_tag = |text: &str| {
        let rest = text.strip_prefix(TAG)?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0 && rest[digits..].starts_with(']'))
            .then(|| text.len() - rest.len() + digits + 1)
    };
    let whole = text.trim();
    let mut inner = whole;
    while let Some(len) = after_tag(inner) {
        inner = inner[len..].trim_start();
    }
    while let Some(at) = inner.rfind(TAG)
        && after_tag(&inner[at..]) == Some(inner.len() - at)
    {
        inner = inner[..at].trim_end();
    }
    let among = inner
        .match_indices(TAG)
        .any(|(at, _)| after_tag(&inner[at..]).is_some());
    if among { whole } else { inner }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testkit::pictures;

    const LINE: LineAt = LineAt {
        number: 3,
        start: 90,
    };

    fn base64(bytes: &[u8]) -> String {
        BASE64.encode(bytes)
    }

    #[test]
    fn a_picture_is_told_by_its_content_with_its_size() {
        let shown = |bytes: &[u8]| {
            recorded(&base64(bytes), LINE, "/x".to_owned()).map(|picture| {
                let BlockPicture {
                    media_type,
                    bytes,
                    width,
                    height,
                } = picture.shown;
                (media_type, bytes, width.zip(height))
            })
        };
        let vp8 = |kind: &[u8; 4], rest: &[u8]| [b"RIFF\0\0\0\0WEBP", &kind[..], rest].concat();
        let cases = [
            (pictures::png(640, 480), "image/png", Some((640, 480))),
            (
                pictures::jpeg(320, 200, 9_000),
                "image/jpeg",
                Some((320, 200)),
            ),
            // Its size comes after more than is looked at.
            (pictures::jpeg(320, 200, 65_520), "image/jpeg", None),
            (
                b"GIF89a\x20\x03\x58\x02\0\0\0".to_vec(),
                "image/gif",
                Some((800, 600)),
            ),
            (
                vp8(b"VP8X", b"\0\0\0\0\0\0\0\0\x1f\x03\0\x57\x02\0"),
                "image/webp",
                Some((800, 600)),
            ),
            (
                vp8(b"VP8L", b"\0\0\0\0\x2f\x1f\xc3\x95\0"),
                "image/webp",
                Some((800, 600)),
            ),
            (
                vp8(b"VP8 ", b"\0\0\0\0\0\0\0\x9d\x01\x2a\x20\x03\x58\x02"),
                "image/webp",
                Some((800, 600)),
            ),
        ];
        for (bytes, media_type, pixels) in cases {
            assert_eq!(
                shown(&bytes),
                Some((media_type.to_owned(), Some(bytes.len() as u64), pixels))
            );
        }
        for other in [
            &b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..],
            b"<!doctype html>",
            b"%PDF-1.7",
            b"BM123456",
            b"",
        ] {
            assert_eq!(shown(other), None, "{other:?}");
        }
        assert_eq!(recorded("not base64!", LINE, String::new()), None);
        assert_eq!(
            recorded("https://example.com/a.png", LINE, String::new()),
            None
        );
    }

    #[test]
    fn a_picture_cut_short_has_no_size_and_no_panic() {
        for whole in [
            pictures::png(640, 480),
            pictures::jpeg(320, 200, 40),
            b"GIF89a\x20\x03\x58\x02".to_vec(),
            b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0\x1f\x03\0\x57\x02\0".to_vec(),
        ] {
            let format = Format::of(&whole).unwrap();
            for cut in 0..whole.len() {
                let _ = format.pixels(&whole[..cut]);
            }
            assert_eq!(format.pixels(&whole[..9]), None);
        }
    }

    #[test]
    fn a_lines_pictures_are_named_by_where_their_base64_is() {
        let png = base64(&pictures::png(2, 1));
        let parts = json!([
            { "type": "text", "text": "two" },
            { "type": "image", "source": { "type": "base64", "data": png } },
            { "type": "image", "source": { "type": "url", "url": "https://example.com/a.png" } },
            { "type": "document", "source": { "type": "base64", "data": base64(b"%PDF-1.7") } },
            { "type": "image", "source": { "type": "base64", "data": format!("data:image/svg+xml;base64,{png}") } },
        ]);
        let found = recorded_in(&parts, "/message/content", "/source/data", LINE);
        let at: Vec<PictureAt> = found.into_iter().map(|picture| picture.at).collect();
        let recorded = |n: usize| PictureAt::Recorded {
            line: LINE,
            pointer: format!("/message/content/{n}/source/data"),
        };
        assert_eq!(at, [recorded(1), recorded(4)]);
        assert_eq!(decoded(&png, 1024), Ok(Some(pictures::png(2, 1))));
        assert_eq!(decoded(&png, 4), Ok(None));
        assert_eq!(decoded("not base64!", 1024), Err(()));
    }

    #[test]
    fn a_named_file_is_a_picture_by_its_name_and_whole_path() {
        let dirs = crate::testkit::TestDirs::new();
        let path = |name: &str| dirs.root().join(name).to_string_lossy().into_owned();
        assert_eq!(named(&path("a.PNG")).unwrap().shown.media_type, "image/png");
        for name in ["a.svg", "a.html", "a", "png"] {
            assert_eq!(named(&path(name)), None, "{name}");
        }
        assert_eq!(named("shots/a.png"), None);
    }

    #[test]
    fn tags_around_a_text_go_and_tags_among_its_words_stay() {
        for (text, left) in [
            ("[Image #1] [Image #2]\nwhy is it red?", "why is it red?"),
            ("why is it red? [Image #1][Image #2] ", "why is it red?"),
            ("[Image #1]", ""),
            (
                "[Image #1] beside [Image #2] is red",
                "[Image #1] beside [Image #2] is red",
            ),
            ("see [Image #x] and [Image", "see [Image #x] and [Image"),
            (" plain ", "plain"),
        ] {
            assert_eq!(without_tags(text), left);
        }
    }
}
