/** Below this nothing is drawn, and this much over it is as tall as a bar gets, in decibels. */
const QUIET_DB = -52
const RANGE_DB = 36

/** How loud a stretch of 16-bit samples is, from 0 to 1, as it is drawn. */
export function loudness(samples: Int16Array): number {
  if (samples.length === 0) return 0
  let sum = 0
  for (const sample of samples) sum += (sample / 32768) ** 2
  const db = 10 * Math.log10(sum / samples.length)
  return Math.max(0, Math.min(1, (db - QUIET_DB) / RANGE_DB))
}

/** The bars one piece of sound adds: its first half and its second. */
export const barsOf = (piece: Int16Array): number[] => {
  const half = Math.ceil(piece.length / 2)
  return [piece.subarray(0, half), piece.subarray(half)].map(loudness)
}
