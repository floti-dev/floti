import { describe, expect, it } from 'vitest'
import { inserted, isSplit, neighbourAt, placeRects, placesIn, prune, resized, survivor, type PaneNode } from './tree'

const p = (place: number): PaneNode => ({ place })
const row = (children: PaneNode[], sizes = children.map(() => 1 / children.length)): PaneNode => ({ axis: 'row', children, sizes })
const column = (children: PaneNode[], sizes = children.map(() => 1 / children.length)): PaneNode => ({ axis: 'column', children, sizes })
const all = (node: PaneNode): ReadonlySet<number> => new Set(placesIn(node))
/** The tree once tidied. */
const tidy = (node: PaneNode): PaneNode => prune(node, all(node))!

/** The tree by place and share: `row(1:50, column(2:50, 3:50):50)`. */
const tree = (node: PaneNode): string =>
  isSplit(node)
    ? `${node.axis}(${node.children.map((child, at) => `${tree(child)}:${String(Math.round(node.sizes[at]! * 1000) / 10)}`).join(', ')})`
    : String(node.place)

describe('prune', () => {
  const three = row([p(1), p(2), p(3)], [0.2, 0.3, 0.5])

  it('gives the room of a place that goes to the one before it, or after it when it was first', () => {
    expect(tree(prune(three, new Set([1, 3]))!)).toBe('row(1:50, 3:50)')
    expect(tree(prune(three, new Set([2, 3]))!)).toBe('row(2:50, 3:50)')
  })

  it('makes a split left with one child that child, and nothing of none', () => {
    expect(tree(prune(row([p(1), column([p(2), p(3)])]), new Set([1, 2]))!)).toBe('row(1:50, 2:50)')
    expect(prune(three, new Set([2]))).toEqual(p(2))
    expect(prune(three, new Set())).toBeNull()
  })

  it('tidies a split of one, a split inside its own axis, and shares that do not sum to one or are missing', () => {
    expect(tree(tidy(row([column([p(1)], [1]), row([p(2), p(3)], [1, 3])], [2, 2])))).toBe('row(1:50, 2:12.5, 3:37.5)')
    expect(tree(tidy(row([p(1), p(2)], [0.5])))).toBe('row(1:50, 2:50)')
  })

  it('changes nothing in a tidy tree', () => {
    const kept = row([p(1), column([p(2), row([p(3), p(4)], [0.3, 0.7])], [0.45, 0.55])], [0.37, 0.63])
    expect(JSON.stringify(tidy(kept))).toBe(JSON.stringify(kept))
  })
})

describe('inserted', () => {
  it('shares the room of the place it goes beside, on the side asked for', () => {
    expect((['right', 'left', 'bottom', 'top'] as const).map((edge) => tree(inserted(p(1), 2, 1, edge)))).toEqual([
      'row(1:50, 2:50)',
      'row(2:50, 1:50)',
      'column(1:50, 2:50)',
      'column(2:50, 1:50)'
    ])
    const two = row([p(1), p(2)], [0.6, 0.4])
    expect(tree(tidy(inserted(two, 3, 2, 'right')))).toBe('row(1:60, 2:20, 3:20)')
    expect(tree(tidy(inserted(two, 3, 2, 'bottom')))).toBe('row(1:60, column(2:50, 3:50):40)')
  })

  it('takes half of the whole along a side of it', () => {
    expect(tree(tidy(inserted(row([p(1), p(2)]), 3, null, 'left')))).toBe('row(3:50, 1:25, 2:25)')
    expect(tree(inserted(row([p(1), p(2)]), 3, null, 'bottom'))).toBe('column(row(1:50, 2:50):50, 3:50)')
  })
})

describe('resized', () => {
  const kept = row([p(1), column([p(2), p(3)])])

  it('sets the shares of the split a path names', () => {
    expect(tree(resized(kept, [], [0.3, 0.7])!)).toBe('row(1:30, column(2:50, 3:50):70)')
    expect(tree(resized(kept, [1], [0.25, 0.75])!)).toBe('row(1:50, column(2:25, 3:75):50)')
  })

  it('is null when the path names no split of that many', () => {
    expect([resized(kept, [0], [0.5, 0.5]), resized(kept, [], [0.2, 0.3, 0.5]), resized(kept, [4], [0.5, 0.5])]).toEqual([null, null, null])
  })
})

describe('where the places are', () => {
  // 1 | 2
  //   |---
  //   | 3
  const grid = row([p(1), column([p(2), p(3)], [0.3, 0.7])])

  it('is the shares of a unit square, and nothing for no tree', () => {
    expect([...placeRects(grid)]).toEqual([
      [1, { x: 0, y: 0, width: 0.5, height: 1 }],
      [2, { x: 0.5, y: 0, width: 0.5, height: 0.3 }],
      [3, { x: 0.5, y: 0.3, width: 0.5, height: 0.7 }]
    ])
    expect(placeRects(null).size).toBe(0)
  })

  it('finds the place across each side, the one sharing most of it, the first on a tie', () => {
    expect(neighbourAt(grid, 1, 'right')).toBe(3)
    expect(neighbourAt(grid, 2, 'left')).toBe(1)
    expect(neighbourAt(grid, 2, 'bottom')).toBe(3)
    expect(neighbourAt(grid, 3, 'top')).toBe(2)
    expect([neighbourAt(grid, 2, 'top'), neighbourAt(grid, 1, 'left'), neighbourAt(null, 1, 'left')]).toEqual([null, null, null])
    expect(neighbourAt(row([p(1), column([p(2), p(3)])]), 1, 'right')).toBe(2)
  })

  it('moves the focus of a place that goes to the one before it, else the first', () => {
    expect(survivor([1, 2, 3], new Set([1, 2, 3]), 2)).toBe(2)
    expect(survivor([1, 2, 3], new Set([1, 3]), 2)).toBe(1)
    expect(survivor([1, 2, 3], new Set([2, 3]), 1)).toBe(2)
    expect([survivor([1], new Set([1]), null), survivor([1], new Set(), 1)]).toEqual([1, null])
  })
})
