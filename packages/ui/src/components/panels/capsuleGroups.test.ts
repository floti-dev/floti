import { describe, expect, it } from 'vitest'
import { sessionFamilies, type UrgentState } from '@floti/core/types'
import { capsuleCount, capsulesOf, groupCapsules } from './capsuleGroups'
import type { Capsule } from './types'

const capsule = (id: number, more: Partial<Capsule> = {}): Capsule => ({
  id,
  name: `child ${String(id)}`,
  backend: 'claude-code',
  state: 'busy',
  below: null,
  doing: null,
  age: null,
  request: null,
  open: false,
  ...more
})
const ids = (capsules: readonly Capsule[]): number[] => capsules.map(({ id }) => id)

describe('where a capsule stands', () => {
  it('puts the most pressing first, and keeps the order given among equals', () => {
    const { rows } = groupCapsules([
      capsule(1),
      capsule(2, { state: null }),
      capsule(3, { state: 'lost' }),
      capsule(4),
      capsule(5, { state: 'waiting' }),
      capsule(6, { state: 'pending', below: 'waiting' })
    ])
    expect(ids(rows)).toEqual([5, 6, 3, 1, 4, 2])
  })

  it('folds those that are done, but not one alone, and not one whose own child needs the user', () => {
    const several = groupCapsules([capsule(1, { state: 'idle' }), capsule(2, { state: 'ended' }), capsule(3, { state: 'idle', below: 'waiting' })])
    expect([ids(several.rows), ids(several.finished)]).toEqual([[3], [1, 2]])
    const one = groupCapsules([capsule(1, { state: 'idle' })])
    expect([ids(one.rows), ids(one.finished)]).toEqual([[1], []])
  })

  it('names an open one in the heading alone, unless it needs the user', () => {
    const { rows, open } = groupCapsules([capsule(1, { open: true }), capsule(2, { open: true, state: 'waiting' })])
    expect([ids(rows), ids(open)]).toEqual([[2], [1, 2]])
  })
})

it('counts sessions and commands apart', () => {
  expect(capsuleCount([capsule(1), capsule(2)])).toBe('2 child sessions')
  expect(capsuleCount([capsule(1), capsule(2, { backend: null })])).toBe('1 child session, 1 command')
  expect(capsuleCount([capsule(2, { backend: null }), capsule(3, { backend: null })])).toBe('2 commands')
})

it('makes a capsule of each child in the session tree, with the most pressing state under it', () => {
  const states = new Map<number, UrgentState>([[2, 'idle'], [3, 'waiting'], [4, 'busy']])
  const [row] = sessionFamilies([
    { id: 1, status: 'running' },
    { id: 2, status: 'running', parentId: 1 },
    { id: 3, status: 'running', parentId: 2 },
    { id: 4, status: 'running', parentId: 1 }
  ])
  const made = capsulesOf(row!, ({ id }) => capsule(id), ({ id }) => states.get(id) ?? null)
  expect(made.map(({ id, below }) => [id, below])).toEqual([[2, 'waiting'], [4, null]])
})
