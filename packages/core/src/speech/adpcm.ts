/** How large each step is. */
const STEPS = [
  7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230,
  253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327,
  3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767
]
/** How far a code moves the step, by its size without its sign. */
const MOVES = [-1, -1, -1, -1, 2, 4, 6, 8]
const HEAD = 4

/**
 * Writes sound as IMA ADPCM, 4 bits for each sample, a piece at a time: the
 * protocol's `imaAdpcm`, which says what a piece begins with. One goes on where
 * the last ended, and is read without it. The host reads them in
 * `crates/host/src/speech/adpcm.rs`, and `test/speech/adpcm.json` holds the two
 * to the same sound.
 */
export function adpcmWriter(): (samples: Int16Array) => Uint8Array {
  /** The last sample, as it is heard. */
  let heard = 0
  let at = 0
  const codeOf = (sample: number): number => {
    let step = STEPS[at] as number
    const away = sample - heard
    let left = Math.abs(away)
    let size = 0
    let moved = step >> 3
    for (const bit of [4, 2, 1]) {
      if (left >= step) {
        size |= bit
        left -= step
        moved += step
      }
      step >>= 1
    }
    heard = Math.max(-32768, Math.min(32767, away < 0 ? heard - moved : heard + moved))
    at = Math.max(0, Math.min(STEPS.length - 1, at + (MOVES[size] as number)))
    return away < 0 ? size | 8 : size
  }
  return (samples) => {
    const piece = new Uint8Array(HEAD + Math.ceil(samples.length / 2))
    piece.set([heard & 0xff, (heard >> 8) & 0xff, at, samples.length % 2])
    samples.forEach((sample, index) => {
      const byte = HEAD + (index >> 1)
      const code = codeOf(sample)
      piece[byte] = index % 2 === 0 ? code : (piece[byte] as number) | (code << 4)
    })
    return piece
  }
}
