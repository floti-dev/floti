import type { Span } from './markdown'

/** The space at each side of a cell. */
export const CELL_EDGE = 10
const NARROWEST = 56
/** A cell that is longer than this wraps between its words. */
const WRAPS = 220
/** A word that is longer than this is broken. */
const BREAKS = 320

/** The room a character takes at the size a table is written in, a little over what it does. */
function widthOf(character: string, code: boolean): number {
  const point = character.codePointAt(0) as number
  if (point >= 0x1100) return 16
  if (code) return 8.4
  if (/[MW@%mw—…]/.test(character)) return 13.5
  if (/[A-Z&#+<=>~]/.test(character)) return 10.6
  if (/[ijltfr.,:;'!|()[\]/\\ ]/.test(character)) return 5.8
  return 8.6
}

/**
 * How wide each column is: enough for its longest word, so that none is broken
 * within reason, and for its longest cell where that is short. `scale` is the
 * phone's text size.
 */
export function columnWidths(rows: readonly (readonly (readonly Span[])[])[], scale: number): number[] {
  return (rows[0] ?? []).map((_, column) => {
    let [longest, longestWord] = [0, 0]
    for (const row of rows) {
      let [cell, word] = [0, 0]
      for (const { text, code } of row[column] ?? []) {
        for (const character of text) {
          const width = widthOf(character, code === true)
          cell += width
          word = /\s/.test(character) ? 0 : word + width
          longestWord = Math.max(longestWord, word)
        }
      }
      longest = Math.max(longest, cell)
    }
    const text = Math.max(longestWord, Math.min(longest, WRAPS)) * scale
    return Math.ceil(Math.min(BREAKS * Math.max(1, scale), Math.max(NARROWEST, text + 2 * CELL_EDGE)))
  })
}
