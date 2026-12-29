import { expect, it } from 'vitest'
import type { Capsule } from '../../panels/types'
import { childRows, itemState, itemWords, sectionsOf, type SideRun } from './sections'
import { child, file, holds } from './side.testkit'

const run = (more: Partial<SideRun> = {}): SideRun => ({
  key: 'a',
  name: 'pnpm dev',
  isLine: true,
  kind: 'command',
  state: 'running',
  says: null,
  age: '4m',
  port: null,
  child: null,
  output: null,
  open: false,
  ...more
})
const artifact = { id: 'a', title: 'Costs', version: 1, isPublic: false, open: false }

it('has the sections there is something for, always in the same order', () => {
  expect(sectionsOf(holds())).toEqual([])
  expect(sectionsOf(holds({ unread: 1, allFiles: false }))).toEqual(['files'])
  expect(sectionsOf(holds({ children: [child(1)], files: [file('a.ts')] }))).toEqual(['files', 'children'])
  const all = holds({ children: [child(1)], runs: [run()], artifacts: [artifact], files: [file('a.ts')], todos: [{ text: 'a', state: 'now' }] })
  expect(sectionsOf(all)).toEqual(['todos', 'files', 'pages', 'runs', 'children'])
})

it('counts each in the one line, and claims no number of files it does not know', () => {
  const page = { page: 1, name: 'Home', site: 'localhost', picture: null, open: false }
  expect(itemWords('todos', holds({ todos: [{ text: 'a', state: 'done' }, { text: 'b', state: 'now' }] }))).toBe('1 of 2 done')
  expect(itemWords('files', holds({ files: [file('a.ts')] }))).toBe('1 file')
  expect(itemWords('files', holds({ files: [file('a.ts')], allFiles: false }))).toBe('Changed files')
  expect(itemWords('pages', holds({ artifacts: [artifact], pages: [page, page] }))).toBe('1 artifact, 2 pages')
  const linked = { id: 'l', title: 'L-1', note: null, child: null, picture: null, open: false }
  expect(itemWords('pages', holds({ linked: [linked] }))).toBe('1 page')
  expect(itemWords('pages', holds({ pages: [page], linked: [linked, linked] }))).toBe('3 pages')
  expect(itemWords('runs', holds({ runs: [run({ port: { session: 1, port: 3000 } })] }))).toBe('Dev server')
  expect(itemWords('runs', holds({ runs: [run(), run({ state: 'failed' })] }))).toBe('1 running, 1 failed')
  expect(itemWords('runs', holds({ runs: [run({ state: 'failed' })] }))).toBe('1 failed')
  expect(itemWords('children', holds({ children: [child(1), child(2)] }))).toBe('2 child sessions')
})

it('marks what most wants a look', () => {
  const state = (...children: Capsule[]) => itemState('children', holds({ children }))
  expect(state(child(1, { state: 'idle' }))).toBeNull()
  expect(state(child(1), child(2, { state: 'idle' }))).toBe('busy')
  expect(state(child(1), child(2, { state: 'failed' }))).toBe('failed')
  expect(state(child(1, { state: 'failed' }), child(2, { state: 'waiting' }))).toBe('waiting')
  expect(itemState('runs', holds({ runs: [run(), run({ state: 'failed' })] }))).toBe('failed')
})

it('folds the finished child sessions, and leaves a request to where it is answered', () => {
  const asking = child(1, { state: 'waiting', open: true, request: { text: 'x', isCommand: true, answers: ['deny'], answered: false, problem: null } })
  const { rows, finished } = childRows([child(2, { state: 'ended' }), asking, child(3, { state: 'idle' })])
  expect(rows).toEqual([{ ...asking, request: null }])
  expect(finished.map(({ id }) => id)).toEqual([2, 3])
})
