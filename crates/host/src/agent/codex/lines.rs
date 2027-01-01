//! A rollout's lines, read as a stream whether Codex left it plain
//! (`.jsonl`) or compressed it (`.jsonl.zst`), as Codex does to older
//! conversations.
//!
//! The file is never held whole, decompressed or not: lines are cut from a
//! buffered stream, one at a time, and a line longer than [`MAX_LINE`] is
//! passed over without being kept. A compressed record is decoded frame by
//! frame (Zstandard allows several in one file, and skippable frames between
//! them), and a frame whose checksum does not match what it decoded to is
//! refused, so a corrupt record is never read as if it were whole.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::Path;
use std::thread;

use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

use crate::agent::live::LineAt;

/// The longest line kept. Codex writes a tool's whole output, and an image
/// as base64, on one line; a line past this is no turn anybody wants to
/// read again, and is passed over rather than held.
pub(crate) const MAX_LINE: usize = 32 * 1024 * 1024;

/// The largest window a compressed record may ask the decoder to hold. A
/// frame names its own window, and the decoder allocates it before reading
/// a block, so a record could otherwise claim the decoder's default of
/// 128 MiB. Codex's records ask for 2 MiB, or for their whole size when
/// that is smaller, and a frame asking for more is refused as corrupt.
pub(super) const MAX_WINDOW: u64 = 32 * 1024 * 1024;

/// How much of a file is read at once.
const PIECE: usize = 256 * 1024;

/// How many threads count a long file's lines.
const COUNTING: u64 = 4;

/// What Codex keeps a rollout's lines as, from its file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    /// `.jsonl`, appended to as the conversation goes.
    Plain,
    /// `.jsonl.zst`, Zstandard, written once Codex has done with it.
    Zstd,
}

impl Encoding {
    pub(super) const PLAIN_SUFFIX: &'static str = ".jsonl";
    pub(super) const ZSTD_SUFFIX: &'static str = ".jsonl.zst";

    /// The encoding a file name's suffix says, and the name without it, or
    /// `None` for a file that is neither.
    pub(crate) fn split(file_name: &str) -> Option<(&str, Self)> {
        if let Some(stem) = file_name.strip_suffix(Self::ZSTD_SUFFIX) {
            return Some((stem, Self::Zstd));
        }
        file_name
            .strip_suffix(Self::PLAIN_SUFFIX)
            .map(|stem| (stem, Self::Plain))
    }
}

/// Calls `each` with every complete line of `file` and its place among the
/// file's lines, counting from 0 and counting blank and overlong lines too,
/// so a line's place is the same whichever encoding holds it.
///
/// Only lines that end are read: a plain rollout may be half written at its
/// end, even mid-character, and its last line is read once it ends. A line
/// over [`MAX_LINE`] bytes is skipped. An error is the file failing to open
/// or read, or a compressed record that is cut short or corrupt; the lines
/// before it have been given to `each` by then, and the caller decides what
/// they are worth.
pub(crate) fn for_each_line(
    file: &Path,
    encoding: Encoding,
    mut each: impl FnMut(usize, &[u8]),
) -> io::Result<()> {
    for_each_line_from(file, encoding, LineAt::default(), |at, line| {
        each(at.number, line);
        ControlFlow::Continue(())
    })
    .map(drop)
}

/// What a read of a file's lines took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LinesRead {
    /// The bytes of the lines read, their ends included: past `from`, where
    /// the next read of a plain file goes on.
    pub bytes: u64,
    /// How many lines that was.
    pub lines: usize,
}

/// [`for_each_line`] from the line `from` of `file` on, until `each` breaks.
/// A compressed file is only read from its start.
pub(crate) fn for_each_line_from(
    file: &Path,
    encoding: Encoding,
    from: LineAt,
    each: impl FnMut(LineAt, &[u8]) -> ControlFlow<()>,
) -> io::Result<LinesRead> {
    let mut opened = File::open(file)?;
    match encoding {
        Encoding::Plain => {
            opened.seek(SeekFrom::Start(from.start))?;
            split_lines(
                BufReader::with_capacity(PIECE, opened),
                MAX_LINE,
                from,
                each,
            )
        }
        Encoding::Zstd => split_lines(
            BufReader::new(Frames::new(BufReader::new(opened))),
            MAX_LINE,
            LineAt::default(),
            each,
        ),
    }
}

/// Where the first line that begins at `from` or after it begins in plain
/// `file`, or `None` where none does before `to`.
pub(crate) fn line_from(file: &Path, from: u64, to: u64) -> io::Result<Option<u64>> {
    if from == 0 {
        return Ok(Some(0));
    }
    let mut opened = File::open(file)?;
    opened.seek(SeekFrom::Start(from - 1))?;
    let mut reader = BufReader::with_capacity(PIECE, opened);
    let mut at = from - 1;
    while at < to {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            break;
        }
        if let Some(end) = memchr::memchr(b'\n', available) {
            let begins = at + end as u64 + 1;
            return Ok((begins < to).then_some(begins));
        }
        let read = available.len();
        reader.consume(read);
        at += read as u64;
    }
    Ok(None)
}

/// How many lines of plain `file` end between `from` and `to`.
pub(crate) fn count_lines(file: &Path, from: u64, to: u64) -> io::Result<usize> {
    let count = |from: u64, to: u64| -> io::Result<usize> {
        let mut opened = File::open(file)?;
        opened.seek(SeekFrom::Start(from))?;
        let mut reader = BufReader::with_capacity(PIECE, opened.take(to - from));
        let mut lines = 0;
        loop {
            let available = reader.fill_buf()?;
            if available.is_empty() {
                return Ok(lines);
            }
            lines += memchr::memchr_iter(b'\n', available).count();
            let read = available.len();
            reader.consume(read);
        }
    };
    let share = (to.saturating_sub(from) / COUNTING).max(PIECE as u64);
    thread::scope(|scope| {
        let mut counting = Vec::new();
        let mut at = from;
        while at < to {
            let end = to.min(at + share);
            counting.push(scope.spawn(move || count(at, end)));
            at = end;
        }
        counting
            .into_iter()
            .map(|lines| {
                lines
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("the lines could not be counted")))
            })
            .sum()
    })
}

/// Cuts `reader` into lines at `\n`, the first of them the file's line `first`,
/// keeping at most `max_line` bytes of one at a time.
fn split_lines(
    mut reader: impl BufRead,
    max_line: usize,
    first: LineAt,
    mut each: impl FnMut(LineAt, &[u8]) -> ControlFlow<()>,
) -> io::Result<LinesRead> {
    let mut line = Vec::new();
    let mut overlong = false;
    let mut read = LinesRead { bytes: 0, lines: 0 };
    let mut begun = 0;
    loop {
        let (used, ended) = {
            let available = match reader.fill_buf() {
                Ok(available) => available,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            };
            if available.is_empty() {
                // What is left never ended: a line still being written.
                return Ok(read);
            }
            let end = memchr::memchr(b'\n', available);
            let piece = &available[..end.unwrap_or(available.len())];
            if !overlong {
                if line.len() + piece.len() > max_line {
                    overlong = true;
                    line = Vec::new();
                } else {
                    line.extend_from_slice(piece);
                }
            }
            (piece.len() + usize::from(end.is_some()), end.is_some())
        };
        reader.consume(used);
        begun += used as u64;
        if ended {
            let at = LineAt {
                number: first.number + read.lines,
                start: first.start + read.bytes,
            };
            read.lines += 1;
            read.bytes += std::mem::take(&mut begun);
            if !overlong && each(at, &line).is_break() {
                return Ok(read);
            }
            line.clear();
            overlong = false;
        }
    }
}

/// A Zstandard stream's decoded bytes, across every frame in it.
struct Frames<R> {
    source: R,
    decoder: FrameDecoder,
    /// Whether a frame has been started and not yet drained.
    in_frame: bool,
}

impl<R: BufRead> Frames<R> {
    fn new(source: R) -> Self {
        let mut decoder = FrameDecoder::new();
        decoder.set_max_window_size(MAX_WINDOW);
        Self {
            source,
            decoder,
            in_frame: false,
        }
    }

    /// Starts the next frame, past any skippable ones. `false` at the end of
    /// the stream.
    fn next_frame(&mut self) -> io::Result<bool> {
        loop {
            if self.source.fill_buf()?.is_empty() {
                return Ok(false);
            }
            match self.decoder.reset(&mut self.source) {
                Ok(()) => return Ok(true),
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame {
                    length,
                    ..
                })) => {
                    let skipped = io::copy(
                        &mut (&mut self.source).take(u64::from(length)),
                        &mut io::sink(),
                    )?;
                    if skipped != u64::from(length) {
                        return Err(corrupt("a skippable frame is cut short"));
                    }
                }
                Err(err) => return Err(corrupt(err)),
            }
        }
    }

    /// Refuses a finished frame whose checksum, where it carries one, is
    /// not that of what it decoded to.
    fn check_finished_frame(&self) -> io::Result<()> {
        match (
            self.decoder.get_checksum_from_data(),
            self.decoder.get_calculated_checksum(),
        ) {
            (Some(written), Some(decoded)) if written != decoded => {
                Err(corrupt("its checksum does not match what it decodes to"))
            }
            _ => Ok(()),
        }
    }
}

impl<R: BufRead> Read for Frames<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if !self.in_frame {
                if !self.next_frame()? {
                    return Ok(0);
                }
                self.in_frame = true;
            }
            while self.decoder.can_collect() == 0 && !self.decoder.is_finished() {
                self.decoder
                    .decode_blocks(&mut self.source, BlockDecodingStrategy::UptoBlocks(1))
                    .map_err(corrupt)?;
            }
            let read = self.decoder.read(buf)?;
            if read > 0 {
                return Ok(read);
            }
            // Finished and drained.
            self.check_finished_frame()?;
            self.in_frame = false;
        }
    }
}

fn corrupt(reason: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.to_string())
}

#[cfg(test)]
mod tests {
    use ruzstd::encoding::{CompressionLevel, compress_to_vec};

    use super::*;

    fn lines_of(
        bytes: &[u8],
        max_line: usize,
        first: usize,
    ) -> (Vec<(usize, String)>, io::Result<LinesRead>) {
        let mut seen = Vec::new();
        let first = LineAt {
            number: first,
            start: 0,
        };
        let result = split_lines(bytes, max_line, first, |at, line| {
            seen.push((at.number, String::from_utf8_lossy(line).into_owned()));
            ControlFlow::Continue(())
        });
        (seen, result)
    }

    fn decoded(bytes: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        Frames::new(bytes).read_to_end(&mut out)?;
        Ok(out)
    }

    #[test]
    fn a_file_names_encoding_is_its_suffix() {
        assert_eq!(
            Encoding::split("rollout-x.jsonl"),
            Some(("rollout-x", Encoding::Plain))
        );
        assert_eq!(
            Encoding::split("rollout-x.jsonl.zst"),
            Some(("rollout-x", Encoding::Zstd))
        );
        assert_eq!(Encoding::split("rollout-x.jsonl.bak"), None);
        assert_eq!(Encoding::split("rollout-x.zst"), None);
    }

    #[test]
    fn only_lines_that_end_are_read_and_each_keeps_its_place() {
        let (seen, result) = lines_of(b"one\n\nthree\r\nhalf wri", 64, 0);
        // Up to where the unfinished line starts, which the next read takes.
        assert_eq!(
            result.unwrap(),
            LinesRead {
                bytes: 12,
                lines: 3
            }
        );
        assert_eq!(
            seen,
            [
                (0, "one".to_owned()),
                (1, String::new()),
                (2, "three\r".to_owned()),
            ]
        );
    }

    #[test]
    fn a_read_that_goes_on_counts_from_the_line_it_is_given_and_stops_where_it_is_told() {
        let (seen, _) = lines_of(b"four\nfive\n", 64, 3);
        assert_eq!(seen, [(3, "four".to_owned()), (4, "five".to_owned())]);
        let from = LineAt {
            number: 7,
            start: 40,
        };
        let read = split_lines(&b"a\nbb\nc\n"[..], 64, from, |at, _| {
            if at.number == 8 {
                assert_eq!(at.start, 42);
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        assert_eq!(read.unwrap(), LinesRead { bytes: 5, lines: 2 });
    }

    #[test]
    fn a_line_is_found_from_any_byte_and_the_lines_before_it_are_counted() {
        let dirs = crate::testkit::TestDirs::new();
        let file = dirs.root().join("a record.jsonl");
        let lines: Vec<String> = (0..60)
            .map(|n| "x".repeat(n * n * 20 % 30_011) + "\n")
            .collect();
        let text = lines.concat() + "half";
        std::fs::write(&file, &text).unwrap();
        let len = text.len() as u64;
        let mut start = 0;
        for (n, line) in lines.iter().enumerate() {
            assert_eq!(line_from(&file, start, len).unwrap(), Some(start));
            assert_eq!(count_lines(&file, 0, start).unwrap(), n);
            let next = start + line.len() as u64;
            assert_eq!(line_from(&file, start + 1, len).unwrap(), Some(next));
            assert_eq!(count_lines(&file, start, next).unwrap(), 1);
            start = next;
        }
        assert_eq!(line_from(&file, start + 1, len).unwrap(), None);
        assert_eq!(line_from(&file, 1, 1).unwrap(), None);
    }

    #[test]
    fn a_line_past_the_limit_is_passed_over_and_still_counted() {
        let long = "x".repeat(40);
        let text = format!("short\n{long}\nafter\n");
        // A reader that hands out a few bytes at a time, so the long line
        // arrives in pieces, as it would from a large file.
        let reader = BufReader::with_capacity(7, text.as_bytes());
        let mut seen = Vec::new();
        split_lines(reader, 16, LineAt::default(), |at, line| {
            seen.push((
                at.number,
                at.start,
                String::from_utf8_lossy(line).into_owned(),
            ));
            ControlFlow::Continue(())
        })
        .unwrap();
        assert_eq!(
            seen,
            [(0, 0, "short".to_owned()), (2, 47, "after".to_owned())]
        );
    }

    #[test]
    fn a_compressed_stream_decodes_to_what_was_compressed_across_frames_and_skippable_ones() {
        let first = "line one\nline two\n".repeat(500);
        let second = "line three\n".repeat(500);
        let mut stream = compress_to_vec(first.as_bytes(), CompressionLevel::Fastest);
        // A skippable frame: magic 0x184D2A50, a length, that many bytes.
        stream.extend_from_slice(&0x184D_2A50_u32.to_le_bytes());
        stream.extend_from_slice(&3_u32.to_le_bytes());
        stream.extend_from_slice(b"abc");
        stream.extend(compress_to_vec(
            second.as_bytes(),
            CompressionLevel::Fastest,
        ));
        assert_eq!(
            decoded(&stream).unwrap(),
            format!("{first}{second}").into_bytes()
        );
        assert!(decoded(&[]).unwrap().is_empty());
    }

    /// A frame header asking for a window of `2^(10 + exponent)` bytes,
    /// with nothing after it.
    fn frame_asking_for_window(exponent: u8) -> Vec<u8> {
        let mut header = 0xFD2F_B528_u32.to_le_bytes().to_vec();
        // No single segment, content size, checksum or dictionary: the
        // window descriptor alone sizes the window.
        header.push(0x00);
        header.push(exponent << 3);
        header
    }

    #[test]
    fn a_frame_asking_for_a_window_past_the_cap_is_refused_before_it_is_allocated() {
        assert_eq!(1_u64 << (10 + 15), MAX_WINDOW);
        let refused = decoded(&frame_asking_for_window(16)).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        assert!(
            refused.to_string().contains("window_size is too big"),
            "{refused}"
        );
        // At the cap the header is taken, and what fails is the missing
        // block after it.
        let taken = decoded(&frame_asking_for_window(15)).unwrap_err();
        assert!(!taken.to_string().contains("too big"), "{taken}");
    }

    #[test]
    fn a_compressed_stream_cut_short_or_damaged_is_an_error_not_a_shorter_record() {
        let text = (0..2000)
            .map(|n| format!("{{\"n\":{n},\"text\":\"turn {n}\"}}\n"))
            .collect::<String>();
        let whole = compress_to_vec(text.as_bytes(), CompressionLevel::Fastest);
        let cut = &whole[..whole.len() / 2];
        assert_eq!(
            decoded(cut).unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "cut short"
        );
        // A byte changed inside the last block: its checksum, or the block
        // itself, says so.
        let mut damaged = whole.clone();
        let at = damaged.len() - 8;
        damaged[at] ^= 0x5a;
        assert_eq!(
            decoded(&damaged).unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "damaged"
        );
        assert_eq!(
            decoded(b"not zstd at all").unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "not a frame"
        );
    }
}
