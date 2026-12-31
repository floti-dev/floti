//! The header of a GGUF file: the metadata and the list of tensors, never the
//! tensors themselves.
//!
//! A file is somebody else's bytes. Every length and count it gives is
//! checked against what is left of the file and against a limit before
//! anything is allocated or read for it, and what is not wanted (the
//! tokenizer's lists) is skipped, not read.

use std::io::{self, BufReader, Read, Seek};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::agent::local::Thinking;

/// The most bytes of one file read or skipped as its header. A large
/// tokenizer's header is some tens of megabytes.
const MAX_HEADER: u64 = 256 * 1024 * 1024;
/// The most metadata entries.
const MAX_ENTRIES: u64 = 1 << 16;
/// The most tensors.
const MAX_TENSORS: u64 = 1 << 17;
/// The most elements in one array.
const MAX_ELEMENTS: u64 = 1 << 24;
/// The longest key, as the format says.
const MAX_KEY: u64 = 65_535;
/// The longest text kept. A longer one is skipped as if it were not there.
const MAX_TEXT: u64 = 1024;
/// The longest chat template looked into.
const MAX_TEMPLATE: u64 = 1024 * 1024;
/// How deep an array may hold arrays.
const MAX_NESTING: u32 = 4;
/// The most dimensions of one tensor.
const MAX_DIMENSIONS: u32 = 8;
/// What tensor data is aligned to when the file does not say.
const DEFAULT_ALIGNMENT: u64 = 32;
/// How many elements or tensors pass between two looks at whether to go on.
const CHECK_EVERY: u64 = 4096;

const STRING: u32 = 8;
const ARRAY: u32 = 9;

/// What the finder wants from a file's header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    pub architecture: Option<String>,
    /// `general.type`: a model, an adapter, a projector.
    pub kind: Option<String>,
    pub name: Option<String>,
    pub size_label: Option<String>,
    pub file_type: Option<u64>,
    pub context_length: Option<u64>,
    pub block_count: Option<u64>,
    pub expert_count: Option<u64>,
    pub pooling_type: Option<u64>,
    /// It names the classes it sorts into, as a reranker does.
    pub classifies: bool,
    pub chat_template: bool,
    /// What its chat template reads of a request about thinking.
    pub thinking: Thinking,
    /// Which part of a model in several files this is, from 0.
    pub split_no: Option<u64>,
    pub split_count: Option<u64>,
    pub tensor_count: u64,
}

/// Why a header could not be had.
#[derive(Debug)]
pub enum Fault {
    /// Not a GGUF file, or a damaged or cut off one.
    Bad(&'static str),
    /// The file could not be read.
    Io(io::Error),
    /// The look was given up.
    GaveUp,
}

impl From<io::Error> for Fault {
    fn from(err: io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::UnexpectedEof => Self::Bad(CUT_SHORT),
            _ => Self::Io(err),
        }
    }
}

const CUT_SHORT: &str = "the file is cut short";
const TOO_MUCH: &str = "its header is larger than Floti reads";

/// Reads the header of the `length` bytes in `file`.
pub fn read(file: impl Read + Seek, length: u64, give_up: &AtomicBool) -> Result<Header, Fault> {
    Cursor {
        file: BufReader::with_capacity(64 * 1024, file),
        at: 0,
        length,
        give_up,
    }
    .header()
}

struct Cursor<'a, R> {
    file: BufReader<R>,
    at: u64,
    length: u64,
    give_up: &'a AtomicBool,
}

impl<R: Read + Seek> Cursor<'_, R> {
    fn header(mut self) -> Result<Header, Fault> {
        if self.bytes::<4>()? != *b"GGUF" {
            return Err(Fault::Bad("it is not a GGUF file"));
        }
        // Version 1 counts in 32 bits, and a big-endian file reads as a
        // version far past these.
        if !matches!(self.u32()?, 2 | 3) {
            return Err(Fault::Bad("its GGUF version is not one Floti reads"));
        }
        let tensor_count = self.u64()?;
        let entries = self.u64()?;
        if tensor_count > MAX_TENSORS || entries > MAX_ENTRIES {
            return Err(Fault::Bad(TOO_MUCH));
        }
        let mut header = Header {
            tensor_count,
            ..Header::default()
        };
        // An architecture's keys may stand before the entry that names it,
        // so they are kept until the end.
        let mut numbers: Vec<(String, u64)> = Vec::new();
        let mut classifiers: Vec<String> = Vec::new();
        let mut alignment = DEFAULT_ALIGNMENT;
        for _ in 0..entries {
            self.check()?;
            let length = self.u64()?;
            if length > MAX_KEY {
                return Err(Fault::Bad("a key in its header is too long"));
            }
            let key = String::from_utf8_lossy(&self.take(length)?).into_owned();
            let kind = self.u32()?;
            match key.as_str() {
                "general.architecture" => header.architecture = self.text(kind)?,
                "general.type" => header.kind = self.text(kind)?,
                "general.name" => header.name = self.text(kind)?,
                "general.size_label" => header.size_label = self.text(kind)?,
                "general.file_type" => header.file_type = self.number(kind)?,
                "general.alignment" => {
                    alignment = self.number(kind)?.unwrap_or(DEFAULT_ALIGNMENT);
                }
                "split.no" => header.split_no = self.number(kind)?,
                "split.count" => header.split_count = self.number(kind)?,
                "tokenizer.chat_template" => {
                    header.chat_template = true;
                    header.thinking = self.thinking(kind)?;
                }
                _ if key.ends_with(".context_length")
                    || key.ends_with(".block_count")
                    || key.ends_with(".expert_count")
                    || key.ends_with(".pooling_type") =>
                {
                    if let Some(number) = self.number(kind)? {
                        numbers.push((key, number));
                    }
                }
                _ => {
                    if key.ends_with(".classifier.output_labels") {
                        classifiers.push(key);
                    }
                    self.skip_value(kind, 0)?;
                }
            }
        }
        if let Some(architecture) = &header.architecture {
            let of = |suffix: &str| {
                let wanted = format!("{architecture}.{suffix}");
                numbers
                    .iter()
                    .find(|(key, _)| *key == wanted)
                    .map(|(_, number)| *number)
            };
            header.context_length = of("context_length");
            header.block_count = of("block_count");
            header.expert_count = of("expert_count");
            header.pooling_type = of("pooling_type");
            header.classifies =
                classifiers.contains(&format!("{architecture}.classifier.output_labels"));
        }
        self.tensors_fit(tensor_count, alignment)?;
        Ok(header)
    }

    /// Walks the list of tensors and refuses a file too short to hold where
    /// the last one starts, as a half copied one is.
    fn tensors_fit(&mut self, count: u64, alignment: u64) -> Result<(), Fault> {
        let mut furthest = None;
        for index in 0..count {
            if index % CHECK_EVERY == 0 {
                self.check()?;
            }
            let name = self.u64()?;
            self.skip(name)?;
            let dimensions = self.u32()?;
            if dimensions > MAX_DIMENSIONS {
                return Err(Fault::Bad("a tensor in it has too many dimensions"));
            }
            // The dimensions and the tensor's type.
            self.skip(u64::from(dimensions) * 8 + 4)?;
            let offset = self.u64()?;
            furthest = furthest.max(Some(offset));
        }
        let Some(furthest) = furthest else {
            return Ok(());
        };
        let data = self
            .at
            .checked_next_multiple_of(alignment)
            .ok_or(Fault::Bad("its alignment is not one a file can have"))?;
        match data.checked_add(furthest) {
            Some(start) if start < self.length => Ok(()),
            _ => Err(Fault::Bad(CUT_SHORT)),
        }
    }

    fn check(&self) -> Result<(), Fault> {
        if self.give_up.load(Ordering::Relaxed) {
            return Err(Fault::GaveUp);
        }
        Ok(())
    }

    /// Claims the next `count` bytes, which the file and the limit must hold.
    fn advance(&mut self, count: u64) -> Result<(), Fault> {
        let end = self.at.checked_add(count).ok_or(Fault::Bad(CUT_SHORT))?;
        if end > self.length {
            return Err(Fault::Bad(CUT_SHORT));
        }
        if end > MAX_HEADER {
            return Err(Fault::Bad(TOO_MUCH));
        }
        self.at = end;
        Ok(())
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], Fault> {
        self.advance(N as u64)?;
        let mut bytes = [0; N];
        self.file.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn u32(&mut self) -> Result<u32, Fault> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }

    fn u64(&mut self) -> Result<u64, Fault> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }

    /// The next `count` bytes; callers hold `count` to a small limit.
    fn take(&mut self, count: u64) -> Result<Vec<u8>, Fault> {
        self.advance(count)?;
        let mut bytes = vec![0; count as usize];
        self.file.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn skip(&mut self, count: u64) -> Result<(), Fault> {
        self.advance(count)?;
        // `advance` holds `count` under the header limit, which fits.
        self.file.seek_relative(count as i64)?;
        Ok(())
    }

    /// A value that should be text: `None` when it is something else or too
    /// long to keep.
    fn text(&mut self, kind: u32) -> Result<Option<String>, Fault> {
        if kind != STRING {
            self.skip_value(kind, 0)?;
            return Ok(None);
        }
        let length = self.u64()?;
        if length > MAX_TEXT {
            self.skip(length)?;
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&self.take(length)?)
            .trim()
            .to_owned();
        Ok(Some(text).filter(|text| !text.is_empty()))
    }

    /// What the chat template, a value that should be text, reads of a request
    /// about thinking.
    fn thinking(&mut self, kind: u32) -> Result<Thinking, Fault> {
        if kind != STRING {
            self.skip_value(kind, 0)?;
            return Ok(Thinking::default());
        }
        let length = self.u64()?;
        if length > MAX_TEMPLATE {
            self.skip(length)?;
            return Ok(Thinking::default());
        }
        Ok(Thinking::read_by(&self.take(length)?))
    }

    /// A value that should be a whole number of zero or more: `None` when it
    /// is something else.
    fn number(&mut self, kind: u32) -> Result<Option<u64>, Fault> {
        let signed = |value: i64| u64::try_from(value).ok();
        Ok(match kind {
            0 => Some(u8::from_le_bytes(self.bytes()?).into()),
            1 => signed(i8::from_le_bytes(self.bytes()?).into()),
            2 => Some(u16::from_le_bytes(self.bytes()?).into()),
            3 => signed(i16::from_le_bytes(self.bytes()?).into()),
            4 => Some(self.u32()?.into()),
            5 => signed(i32::from_le_bytes(self.bytes()?).into()),
            10 => Some(self.u64()?),
            11 => signed(i64::from_le_bytes(self.bytes()?)),
            _ => {
                self.skip_value(kind, 0)?;
                None
            }
        })
    }

    fn skip_value(&mut self, kind: u32, depth: u32) -> Result<(), Fault> {
        match kind {
            STRING => {
                let length = self.u64()?;
                self.skip(length)
            }
            ARRAY => self.skip_array(depth + 1),
            _ => {
                let size = size_of_scalar(kind)?;
                self.skip(size)
            }
        }
    }

    fn skip_array(&mut self, depth: u32) -> Result<(), Fault> {
        if depth > MAX_NESTING {
            return Err(Fault::Bad("its header holds arrays too deep"));
        }
        let kind = self.u32()?;
        let count = self.u64()?;
        // The fewest bytes an element takes: a text's length, an array's type
        // and count.
        let smallest = match kind {
            STRING => 8,
            ARRAY => 12,
            _ => size_of_scalar(kind)?,
        };
        if count > MAX_ELEMENTS {
            return Err(Fault::Bad(TOO_MUCH));
        }
        if count * smallest > self.length - self.at {
            return Err(Fault::Bad(CUT_SHORT));
        }
        if !matches!(kind, STRING | ARRAY) {
            return self.skip(count * smallest);
        }
        for index in 0..count {
            if index % CHECK_EVERY == 0 {
                self.check()?;
            }
            self.skip_value(kind, depth)?;
        }
        Ok(())
    }
}

/// The bytes of a value that is neither a text nor an array.
fn size_of_scalar(kind: u32) -> Result<u64, Fault> {
    match kind {
        0 | 1 | 7 => Ok(1),
        2 | 3 => Ok(2),
        4..=6 => Ok(4),
        10..=12 => Ok(8),
        _ => Err(Fault::Bad(
            "its header holds a value of a type Floti does not know",
        )),
    }
}
