//! Frames: a 4-byte big-endian length, then one CBOR value of that length.
//!
//! Binary on purpose: terminal output is most of the traffic, and base64
//! inside JSON would add a third to it. The decoder takes bytes however the
//! transport splits them and hands back whole messages in order.
//!
//! The decoder never allocates what a length prefix claims. It checks the
//! prefix against [`MAX_FRAME_LEN`] before buffering anything of the body, and
//! it buffers only bytes that have arrived. A frame over the limit loses the
//! framing for good, so the decoder stays failed; a malformed body inside a
//! valid frame is reported and skipped, since the next frame still starts
//! where the length said.
//!
//! **A body may be compressed** where both sides named
//! [`Capability::Compressed`]: from the message after `welcome` on, the top
//! bit of a frame's length, which no length reaches, says that its body is raw
//! deflate of the CBOR value. Each body is compressed by itself, so the length
//! of one says nothing of the text of another. It is inflated a piece at a
//! time and given up on once it passes [`MAX_FRAME_LEN`], which ends the
//! framing as a length over the limit does.

use std::io::{ErrorKind, Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::capability::Capability;
use crate::error::ProtocolError;
use crate::message::Message;

/// The largest frame body, in bytes: 16 MiB.
pub const MAX_FRAME_LEN: u32 = 16 * 1024 * 1024;

const PREFIX_LEN: usize = 4;

/// Set in a frame's length where its body is compressed.
const COMPRESSED: u32 = 1 << 31;

/// A body shorter than this is sent as it is: there is little to win.
const LEAST_COMPRESSED: usize = 1024;

/// How much is inflated at a time.
const PIECE: usize = 16 * 1024;

/// How one side of a connection writes its frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Framing {
    #[default]
    Plain,
    /// Longer bodies are compressed, where that makes them shorter.
    Compressed,
}

impl Framing {
    /// What a connection welcomed with `capabilities` writes, and reads
    /// ([`FrameDecoder::reads`]), after its `welcome`.
    pub fn agreed(capabilities: &[Capability]) -> Self {
        if capabilities.contains(&Capability::Compressed) {
            Self::Compressed
        } else {
            Self::Plain
        }
    }

    /// One message as one frame.
    pub fn encode(self, message: &Message) -> Result<Vec<u8>, ProtocolError> {
        let frame = encode_frame(message)?;
        if self == Self::Plain || frame.len() - PREFIX_LEN < LEAST_COMPRESSED {
            return Ok(frame);
        }
        Ok(compressed(&frame[PREFIX_LEN..]).unwrap_or(frame))
    }
}

/// A frame of `body` compressed, or `None` where that is no shorter.
fn compressed(body: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(vec![0; PREFIX_LEN], Compression::fast());
    encoder.write_all(body).ok()?;
    let mut frame = encoder.finish().ok()?;
    let len = frame.len() - PREFIX_LEN;
    if len >= body.len() {
        return None;
    }
    let prefix = u32::try_from(len).ok()? | COMPRESSED;
    frame[..PREFIX_LEN].copy_from_slice(&prefix.to_be_bytes());
    Some(frame)
}

/// `body` inflated. What is held never passes [`MAX_FRAME_LEN`].
fn inflated(body: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    let max = MAX_FRAME_LEN as usize;
    let mut decoder = DeflateDecoder::new(body);
    let mut whole = Vec::new();
    let mut piece = [0; PIECE];
    loop {
        let read = decoder
            .read(&mut piece)
            .map_err(|error| ProtocolError::Malformed(format!("a compressed body: {error}")))?;
        if read == 0 {
            return Ok(whole);
        }
        let len = whole.len() + read;
        if len > max {
            return Err(ProtocolError::FrameTooLarge {
                len: len as u64,
                max: MAX_FRAME_LEN,
            });
        }
        if len > whole.capacity() {
            let room = (whole.capacity() * 2).clamp(len, max);
            whole.reserve_exact(room - whole.len());
        }
        whole.extend_from_slice(&piece[..read]);
    }
}

/// One message as one frame.
pub fn encode_frame(message: &Message) -> Result<Vec<u8>, ProtocolError> {
    let mut frame = vec![0; PREFIX_LEN];
    ciborium::into_writer(message, &mut frame)
        .map_err(|error| ProtocolError::Encode(error.to_string()))?;
    let body_len = frame.len() - PREFIX_LEN;
    let len = u32::try_from(body_len)
        .ok()
        .filter(|len| *len <= MAX_FRAME_LEN)
        .ok_or(ProtocolError::Encode(format!(
            "a {body_len}-byte frame exceeds the {MAX_FRAME_LEN}-byte limit"
        )))?;
    frame[..PREFIX_LEN].copy_from_slice(&len.to_be_bytes());
    Ok(frame)
}

/// Turns bytes, split anywhere, back into messages.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
    /// Where the unread bytes in `buffer` start.
    start: usize,
    /// Set once framing is lost; every later call reports it.
    failed: Option<ProtocolError>,
    framing: Framing,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The frames after the last one answered are written as `framing`. Until
    /// this is called a compressed one is a length over the limit.
    pub fn reads(&mut self, framing: Framing) {
        self.framing = framing;
    }

    /// Bytes as they arrived. Ignored once the decoder has failed.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.failed.is_some() {
            return;
        }
        if self.start > 0 && self.start >= self.buffer.len() / 2 {
            self.buffer.drain(..self.start);
            self.start = 0;
        }
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole message, `None` while one is still arriving.
    pub fn next_message(&mut self) -> Result<Option<Message>, ProtocolError> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        let unread = &self.buffer[self.start..];
        let Some(prefix) = unread.first_chunk::<PREFIX_LEN>() else {
            return Ok(None);
        };
        let prefix = u32::from_be_bytes(*prefix);
        let is_compressed = self.framing == Framing::Compressed && prefix & COMPRESSED != 0;
        let len = if is_compressed {
            prefix & !COMPRESSED
        } else {
            prefix
        };
        if len > MAX_FRAME_LEN {
            return Err(self.fail(ProtocolError::FrameTooLarge {
                len: u64::from(len),
                max: MAX_FRAME_LEN,
            }));
        }
        let frame_len = PREFIX_LEN + len as usize;
        if unread.len() < frame_len {
            return Ok(None);
        }
        let body = &unread[PREFIX_LEN..frame_len];
        let decoded = if is_compressed {
            inflated(body).and_then(|body| decode_body(&body))
        } else {
            decode_body(body)
        };
        if let Err(error @ ProtocolError::FrameTooLarge { .. }) = decoded {
            return Err(self.fail(error));
        }
        self.start += frame_len;
        if self.start == self.buffer.len() {
            self.buffer.clear();
            self.start = 0;
        }
        decoded.map(Some)
    }

    /// The framing is lost: nothing is kept, and every later call answers
    /// `error`.
    fn fail(&mut self, error: ProtocolError) -> ProtocolError {
        self.failed = Some(error.clone());
        self.buffer = Vec::new();
        self.start = 0;
        error
    }

    /// Every whole message buffered so far, stopping at the first error.
    pub fn drain(&mut self) -> Result<Vec<Message>, ProtocolError> {
        let mut messages = Vec::new();
        while let Some(message) = self.next_message()? {
            messages.push(message);
        }
        Ok(messages)
    }

    /// Bytes received and not yet returned as a message.
    pub fn buffered(&self) -> usize {
        self.buffer.len() - self.start
    }

    /// Call when the connection ends: an error if it ended inside a frame.
    pub fn finish(&self) -> Result<(), ProtocolError> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        match self.buffered() {
            0 => Ok(()),
            partial => Err(ProtocolError::Truncated(format!(
                "the connection ended {partial} bytes into a frame"
            ))),
        }
    }
}

fn decode_body(body: &[u8]) -> Result<Message, ProtocolError> {
    let mut rest = body;
    let message = ciborium::from_reader::<Message, _>(&mut rest).map_err(|error| match error {
        ciborium::de::Error::Io(io) if io.kind() == ErrorKind::UnexpectedEof => {
            ProtocolError::Truncated(format!(
                "the {}-byte body ends before its CBOR value does",
                body.len()
            ))
        }
        other => ProtocolError::Malformed(other.to_string()),
    })?;
    if !rest.is_empty() {
        return Err(ProtocolError::Malformed(format!(
            "{} bytes follow the frame's CBOR value",
            rest.len()
        )));
    }
    Ok(message)
}
