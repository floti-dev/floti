import { expect, it } from 'vitest'
import { begin, beside, follow, settle, type Walk } from './walk'

const KEYS = ['a', 'b', 'c', 'd', 'e']
const mounted = ({ places }: Walk) => Object.fromEntries(places.map(({ key, slot }) => [key, slot]))

it('mounts the page on show and one on each side', () => {
  expect(mounted(begin(KEYS, 'c'))).toEqual({ b: -1, c: 0, d: 1 })
  expect(mounted(begin(KEYS, 'a'))).toEqual({ a: 0, b: 1 })
  expect(mounted(begin(['a'], 'a'))).toEqual({ a: 0 })
})

it('mounts the next neighbour only once the row rests', () => {
  const moving = follow(begin(KEYS, 'b'), KEYS, 'c')
  expect(moving).toMatchObject({ on: 'c', slot: 1, rests: false })
  expect(mounted(moving)).toEqual({ a: -1, b: 0, c: 1 })
  expect(mounted(settle(moving))).toEqual({ b: 0, c: 1, d: 2 })
})

it('a page from further off comes in from its own side, over the neighbour that was there', () => {
  const there = follow(begin(KEYS, 'b'), KEYS, 'e')
  expect(mounted(there)).toEqual({ a: -1, b: 0, e: 1 })
  expect(mounted(settle(there))).toEqual({ d: 0, e: 1 })
  expect(mounted(follow(settle(there), KEYS, 'a'))).toEqual({ a: 0, e: 1 })
})

it('a page that comes or goes leaves the one on show where it is', () => {
  const walk = begin(['a', 'c'], 'c')
  const more = follow(walk, ['a', 'b', 'c', 'd'], 'c')
  expect(more.slot).toBe(walk.slot)
  expect(mounted(more)).toEqual({ b: -1, c: 0, d: 1 })
  expect(mounted(follow(more, ['c'], 'c'))).toEqual({ c: 0 })
  expect(follow(walk, ['a', 'c'], 'c')).toBe(walk)
})

it('takes what changed while the row moved once it rests', () => {
  const moving = follow(begin(KEYS, 'a'), KEYS, 'b')
  const changed = follow(moving, ['a', 'b', 'x'], 'b')
  expect(mounted(changed)).toEqual(mounted(moving))
  expect(mounted(settle(changed))).toEqual({ a: 0, b: 1, x: 2 })
})

it('goes back where the page on show is gone', () => {
  expect(follow(begin(KEYS, 'c'), ['a', 'b'], 'b').slot).toBe(-1)
})

it('there is nothing beside the first and the last', () => {
  expect([beside(begin(KEYS, 'a'), -1), beside(begin(KEYS, 'a'), 1)]).toEqual([null, 'b'])
  expect([beside(begin(KEYS, 'e'), -1), beside(begin(KEYS, 'e'), 1)]).toEqual(['d', null])
})
