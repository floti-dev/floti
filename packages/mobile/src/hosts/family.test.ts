import { expect, test } from 'vitest'
import type { HostSession } from '../runtime/types'
import { familyOf, pagesTo } from './family'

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

const HOME = { key: 'home', name: 'Tabs' }
const page = (sessionId: number, hostId = 'studio') => ({
  key: `${hostId}/${sessionId}`,
  name: 'Session',
  params: { hostId, sessionId }
})
const opened = (sessionId: number) => ({ name: 'Session', params: { hostId: 'studio', sessionId } })

test.each([
  ['a parent to its child', [page(1)], 2, [page(1), opened(2)]],
  ['a child to its sibling', [page(1), page(2)], 5, [page(1), opened(5)]],
  ['a grandchild to its parent’s sibling', [page(1), page(2), page(3)], 5, [page(1), opened(5)]],
  ['a child to the parent under it', [page(1), page(2), page(3)], 1, [page(1)]],
  ['a child to a parent that was not opened', [page(2)], 1, [opened(1)]],
  ['a grandchild to a parent between that was not opened', [page(1), page(3)], 2, [page(1), opened(2)]],
  ['a session to itself', [page(1), page(2)], 2, [page(1), page(2)]],
  ['past the same number on another host', [page(1, 'attic')], 2, [opened(2)]]
])('from %s, only its ancestors’ pages stay under it', (_, pages, to, expected) => {
  expect(pagesTo([HOME, ...pages], 'studio', to, LIST)).toEqual([HOME, ...expected])
})
