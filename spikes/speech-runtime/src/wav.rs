//! Reads the one kind of WAV file the test sounds are: one channel, 16 bit.

use std::path::Path;

use crate::Error;

fn number(bytes: &[u8]) -> usize {
    bytes.iter().rev().fold(0, |all, byte| all << 8 | usize::from(*byte))
}

/// The samples a second, and the samples from -1 to 1.
pub fn read(file: &Path) -> Result<(u32, Vec<f32>), Error> {
    let bytes = std::fs::read(file)?;
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV file".into());
    }
    let mut rate = 0;
    let mut rest = &bytes[12..];
    while rest.len() >= 8 {
        let (head, body) = rest.split_at(8);
        let size = number(&head[4..]).min(body.len());
        match &head[..4] {
            b"fmt " if size >= 16 => {
                if (number(&body[2..4]), number(&body[14..16])) != (1, 16) {
                    return Err("not one channel of 16 bit".into());
                }
                rate = u32::try_from(number(&body[4..8]))?;
            }
            b"data" if rate > 0 => {
                let samples = body[..size].chunks_exact(2);
                let samples = samples.map(|two| f32::from(i16::from_le_bytes([two[0], two[1]])) / 32768.0);
                return Ok((rate, samples.collect()));
            }
            _ => {}
        }
        rest = &body[(size + size % 2).min(body.len())..];
    }
    Err("a WAV file without sound".into())
}
