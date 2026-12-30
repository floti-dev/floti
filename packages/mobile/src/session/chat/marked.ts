import type { Stretch } from '../../../../core/src/speech/improved'

export interface Piece {
  readonly start: number
  readonly text: string
  readonly isMarked: boolean
}

/** The whole of `draft` in pieces, each in one of `marks` or in none. The marks come in the order they have in it. */
export function piecesOf(draft: string, marks: readonly Stretch[]): Piece[] {
  const pieces: Piece[] = []
  let at = 0
  const add = (end: number, isMarked: boolean) => {
    if (end > at) pieces.push({ start: at, text: draft.slice(at, end), isMarked })
    at = Math.max(at, end)
  }
  for (const { start, end } of marks) {
    add(start, false)
    add(end, true)
  }
  add(draft.length, false)
  return pieces
}
