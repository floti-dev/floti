//! What a frame is, for this engine and the one that cleans up a text
//! (`crates/cleanup-engine`): the length of its bytes (four bytes,
//! little-endian), its kind (one byte) and its bytes.

use std::io::{self, Read, Write};

/// The most bytes one frame carries. A longer sound is sent in several, and a
/// text never comes near it: ten minutes of speech is some ten thousand
/// letters.
pub const MOST_BYTES: usize = 1024 * 1024;

/// Writes a frame, whole, and flushes.
///
/// # Errors
///
/// When it could not be written, or holds more than [`MOST_BYTES`].
pub fn write(to: &mut impl Write, kind: u8, bytes: &[u8]) -> io::Result<()> {
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|_| bytes.len() <= MOST_BYTES)
        .ok_or_else(|| broken("more than one frame carries"))?;
    let [a, b, c, d] = length.to_le_bytes();
    to.write_all(&[a, b, c, d, kind])?;
    to.write_all(bytes)?;
    to.flush()
}

/// The kind and the bytes of the next frame, or `None` at the end.
///
/// # Errors
///
/// When it ends inside a frame, or the frame is too long.
pub fn read(from: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0; 5];
    // Ended between two frames is an end; inside one it is not.
    loop {
        match from.read(&mut head[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => return Err(err),
        }
    }
    from.read_exact(&mut head[1..])?;
    let [a, b, c, d, kind] = head;
    let length = usize::try_from(u32::from_le_bytes([a, b, c, d])).unwrap_or(usize::MAX);
    if length > MOST_BYTES {
        return Err(broken("a frame longer than any there is"));
    }
    let mut bytes = vec![0; length];
    from.read_exact(&mut bytes)?;
    Ok(Some((kind, bytes)))
}

/// What is no frame, and why.
pub fn broken(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}
