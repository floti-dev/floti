import { expect, test } from 'vitest'
import type { HostSession } from '../runtime/types'
import { familyOf } from './family'

const session = (id: number, parentId: number | null = null): HostSession => ({
  id,
  name: `session ${id}`,
  title: null,
  backend: 'claude-code',
  folder: '/work',
  branch: null,
  parentId,
  parentName: null,
  outlives: false,
  command: null,
  state: 'working',
  since: null,
  detail: null
})

/** 1 started 2 and 5, and 2 started 3; 6 stands by itself, and 8's parent has ended. */
const LIST = [session(1), session(2, 1), session(3, 2), session(5, 1), session(6), session(8, 7), session(9, 8)]
const without = (...ids: number[]) => LIST.filter(({ id }) => !ids.includes(id))
const ids = (family: readonly HostSession[]) => family.map(({ id }) => id)

test.each([1, 2, 3, 5])('session %i has the whole family, the top parent first', (id) => {
  expect(ids(familyOf(LIST, id))).toEqual([1, 2, 3, 5])
})

test('a session by itself has no family, and one whose parent has ended is the top of its own', () => {
  expect(familyOf(LIST, 6)).toEqual([])
  expect(familyOf(without(9), 8)).toEqual([])
  expect(ids(familyOf(LIST, 9))).toEqual([8, 9])
})

test('a session that has ended still has the way to the nearest one over it that runs', () => {
  expect(ids(familyOf(without(3), 3, LIST))).toEqual([1, 2, 5])
  expect(ids(familyOf(without(2, 3, 5), 3, LIST))).toEqual([1])
  expect(familyOf(without(1, 2, 3, 5), 3, LIST)).toEqual([])
  expect(familyOf(without(3), 3)).toEqual([])
})
