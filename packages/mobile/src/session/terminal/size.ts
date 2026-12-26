/** A screen's size, in characters. */
export interface Grid {
  readonly cols: number
  readonly rows: number
}

/** A screen there is to see. */
export interface Held {
  /** When it was last followed, epoch ms, or null while it is. */
  readonly until: number | null
}

/** A host that cannot say a session's size gets the size the desktop draws it at. */
export const UNSAID: Grid = { cols: 120, rows: 32 }

/** How long after the session wrote its size is asked for again, in ms. */
export const RESIZED_MS = 1_500

export const same = (a: Grid, b: Grid | null) => a.cols === b?.cols && a.rows === b.rows
