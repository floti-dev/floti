//! IMA ADPCM, which a phone sends its sound as: 4 bits for each sample, as
//! `SoundEncoding::ImaAdpcm` says. The phone writes it in
//! `packages/core/src/speech/adpcm.ts`, and `test/speech/adpcm.json` holds the
//! two to the same sound.

/// How large each step is.
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// How far a code moves the step, by its size without its sign.
const MOVES: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

const LAST_STEP: i32 = STEPS.len() as i32 - 1;

/// One piece as signed 16-bit samples, little-endian. `None` for what is no
/// piece.
pub(super) fn to_pcm16(piece: &[u8]) -> Option<Vec<u8>> {
    let (&[low, high, step, fills], codes) = piece.split_first_chunk::<4>()?;
    let mut sample = i32::from(i16::from_le_bytes([low, high]));
    let mut at = i32::from(step);
    let count = (codes.len() * 2).checked_sub(usize::from(fills))?;
    if at > LAST_STEP || fills > 1 {
        return None;
    }
    let mut samples = Vec::with_capacity(count * 2);
    let halves = codes.iter().flat_map(|byte| [byte & 0xf, byte >> 4]);
    for code in halves.take(count) {
        let step = STEPS[at as usize];
        let size = i32::from(code & 7);
        let moved = (step >> 3)
            + if size & 4 != 0 { step } else { 0 }
            + if size & 2 != 0 { step >> 1 } else { 0 }
            + if size & 1 != 0 { step >> 2 } else { 0 };
        let next = if code & 8 != 0 {
            sample - moved
        } else {
            sample + moved
        };
        sample = next.clamp(i16::MIN.into(), i16::MAX.into());
        at = (at + MOVES[size as usize]).clamp(0, LAST_STEP);
        samples.extend_from_slice(&(sample as i16).to_le_bytes());
    }
    Some(samples)
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::to_pcm16;

    #[derive(Deserialize)]
    struct Piece {
        /// In hexadecimal.
        written: String,
        heard: Vec<i16>,
    }

    fn bytes(hex: &str) -> Vec<u8> {
        let pairs = hex.as_bytes().chunks(2);
        pairs
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn what_the_phone_writes_is_read_as_it_expects() {
        let data = include_str!("../../../../test/speech/adpcm.json");
        let pieces: Vec<Piece> = serde_json::from_str(data).unwrap();
        assert!(!pieces.is_empty());
        for Piece { written, heard } in pieces {
            let read = to_pcm16(&bytes(&written)).unwrap();
            let read: Vec<i16> = read
                .chunks(2)
                .map(|two| i16::from_le_bytes([two[0], two[1]]))
                .collect();
            assert_eq!(read, heard);
        }
    }

    #[test]
    fn what_is_no_piece_is_refused() {
        assert_eq!(to_pcm16(&[]), None);
        assert_eq!(to_pcm16(&[0, 0, 0]), None);
        assert_eq!(to_pcm16(&[0, 0, 89, 0, 0]), None);
        assert_eq!(to_pcm16(&[0, 0, 0, 2, 0]), None);
        // It says that a code fills a byte, and there is none.
        assert_eq!(to_pcm16(&[0, 0, 0, 1]), None);
        assert_eq!(to_pcm16(&[0, 0, 0, 0]), Some(Vec::new()));
    }
}
