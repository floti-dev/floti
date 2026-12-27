import { describe, expect, it } from 'vitest'
import { gridOf, type CellSize } from './grid'

const DEFAULT_CELL: CellSize = { width: 8, height: 17 }

describe('gridOf', () => {
  it('counts the cells that fit, leaving the ruler’s 14px out of the columns only', () => {
    expect(gridOf({ width: 800, height: 600 }, DEFAULT_CELL, 10_000)).toEqual({ cols: 98, rows: 35 })
  })

  it('leaves no strip for the ruler in a terminal that keeps no scrollback', () => {
    expect(gridOf({ width: 800, height: 600 }, DEFAULT_CELL, 0)).toEqual({ cols: 100, rows: 35 })
  })

  it('never answers fewer than two columns or two rows', () => {
    expect(gridOf({ width: 3, height: 3 }, DEFAULT_CELL, 10_000)).toEqual({ cols: 2, rows: 2 })
  })
})
