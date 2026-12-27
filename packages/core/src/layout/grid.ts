/** A size in CSS pixels. */
export interface PixelSize {
  width: number
  height: number
}

/** One terminal cell in CSS pixels, as the terminal's font measures it. */
export interface CellSize {
  width: number
  height: number
}

/** A terminal's columns and rows. */
export interface TerminalGrid {
  cols: number
  rows: number
}

/**
 * The strip the terminal's fit holds back for the overview ruler, which is
 * where the scrollbar is drawn: a flat 14 CSS pixels, and its own constant
 * rather than a measurement, so an estimate that is not this constant is a
 * column or two wide on every pane.
 */
export const RULER_RESERVE_PX = 14

/** The ruler's strip for a terminal that keeps `scrollback` lines: none when it keeps none. */
export function rulerReserve(scrollback: number): number {
  return scrollback === 0 ? 0 : RULER_RESERVE_PX
}

/**
 * How many cells fit in `size` with `cell` cells: a column count that leaves
 * the ruler's strip out and a row count that does not, neither under two
 * (a terminal of one column is not one any program can draw in).
 */
export function gridOf(size: PixelSize, cell: CellSize, scrollback: number): TerminalGrid {
  return {
    cols: Math.max(Math.floor((size.width - rulerReserve(scrollback)) / cell.width), 2),
    rows: Math.max(Math.floor(size.height / cell.height), 2)
  }
}
