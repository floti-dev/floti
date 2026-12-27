import { expect, it } from 'vitest'
import type { KeptArtifact } from '../artifacts/artifacts'
import type { HostSession } from '../runtime/types'
import type { Task } from './agents'
import { nameOf, type Panel, panelsOf, placeOf, sessionKey, stripRows, stripSays } from './panels'

const session = (id: number, parentId: number | null = null, more: Partial<HostSession> = {}): HostSession => ({
  id,
  name: `agent-${id}`,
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
  detail: null,
  ...more
})
const artifact = (id: string, by: number | null, more: Partial<KeptArtifact> = {}): KeptArtifact => ({
  id,
  title: `page ${id}`,
  summary: '',
  kind: 'html',
  version: 1,
  session: by,
  sessionTitle: null,
  backend: 'claude-code',
  createdAt: '2026-12-01T10:00:00Z',
  updatedAt: '2026-12-01T10:00:00Z',
  picture: false,
  ...more
})
const of = (list: readonly HostSession[], anchor: number, artifacts: readonly KeptArtifact[] = [], known = list) =>
  panelsOf({ list, known, artifacts, anchor })
const keys = (panels: readonly Panel[]) => panels.map(({ key }) => key)

const command = { command: 'pnpm dev', name: 'pnpm dev', state: 'unknown' } as const
/** 1 started 2, a command 3 and 4; 2 started 5. 6 stands by itself. */
const LIST = [session(1), session(2, 1), session(5, 2), session(3, 1, command), session(4, 1), session(6)]

it('has the session, its child sessions, their commands, then what they made, whoever of them is open', () => {
  const artifacts = [artifact('late', 1, { createdAt: '2026-12-02T10:00:00Z' }), artifact('early', 5), artifact('other', 6)]
  const expected = ['session 1', 'session 2', 'session 5', 'session 4', 'session 3', 'artifact early', 'artifact late']
  for (const anchor of [1, 2, 3, 4, 5]) expect(keys(of(LIST, anchor, artifacts))).toEqual(expected)
  expect(of(LIST, 1, artifacts).map(({ depth }) => depth)).toEqual([0, 1, 2, 1, 1, 1, 1])
  expect(keys(of(LIST, 6, artifacts))).toEqual(['session 6', 'artifact other'])
})

it('a child’s own command stays with it', () => {
  const list = [session(1), session(2, 1), session(3, 2, command), session(4, 1), session(5, 1, command)]
  expect(keys(of(list, 1))).toEqual(['session 1', 'session 2', 'session 3', 'session 4', 'session 5'])
})

it('an artifact stays with the session that goes on with its work', () => {
  const goesOn = [session(9, null, { thread: 't' })]
  expect(keys(of(goesOn, 9, [artifact('a', 1, { thread: 't' }), artifact('b', 1, { thread: 'u' })]))).toEqual(['session 9', 'artifact a'])
})

it('one that has ended keeps its page where it stood while it is the one open', () => {
  const without = LIST.filter(({ id }) => id !== 2 && id !== 5)
  expect(keys(of(without, 2, [], LIST))).toEqual(['session 1', 'session 2', 'session 4', 'session 3'])
  expect(keys(of(without, 1, [], LIST))).toEqual(['session 1', 'session 4', 'session 3'])
  expect(keys(of([], 1, [], LIST))).toEqual(['session 1'])
})

it('one the phone has never seen has a page and what it made', () => {
  const panels = of(LIST, 8, [artifact('a', 8)])
  expect(keys(panels)).toEqual(['session 8', 'artifact a'])
  expect(panels.map(nameOf)).toEqual(['Session', 'page a'])
})

it('says what a page is and whose', () => {
  const panels = of([session(1, null, { ownTitle: 'Clip editor' }), session(2, 1), session(3, 1, command)], 1, [artifact('a', 2)])
  expect(panels.map(placeOf)).toEqual([null, 'Clip editor · Child session', 'Clip editor · Command', 'agent-2 · Artifact'])
  expect(panels.map(nameOf)).toEqual(['Clip editor', 'agent-2', 'pnpm dev', 'page a'])
})

const lines = (panels: readonly Panel[], on: number, live = true) =>
  stripRows(panels, sessionKey(on), live).map((row) => (row.kind === 'panel' ? row.panel.key : row.panels.map(({ id }) => id)))

it('folds the children that are done after those that are not, once there are two and never the one on show', () => {
  const idle = { state: 'idle' } as const
  const panels = of([session(1, null, idle), session(2, 1, idle), session(3, 1, command), session(4, 1), session(5, 1, idle)], 1)
  expect(lines(panels, 1)).toEqual(['session 1', 'session 4', [2, 5], 'session 3'])
  expect(lines(panels, 2)).toEqual(['session 1', 'session 2', 'session 4', 'session 5', 'session 3'])
  // What they do is not known while the host is away.
  expect(lines(panels, 1, false)).toEqual(['session 1', 'session 2', 'session 4', 'session 5', 'session 3'])
})

const task = (id: string, kind: Task['kind']): Task => ({ id, kind, name: `the ${id}`, isCommandLine: false, since: 0, backend: 'claude-code' })

it('says which is on show, who works, and who needs the user, the longest waiting first', () => {
  const waiting = { state: 'waiting' } as const
  const panels = of(
    [session(1), session(2, 1, { ...waiting, since: 500 }), session(3, 1, { ...waiting, since: 100 }), session(4, 1, { state: 'error' })],
    1
  )
  const tasks = [task('look', 'agent'), task('build', 'command')]
  expect(stripSays(panels, sessionKey(1), tasks, true)).toEqual({
    at: 1,
    of: 4,
    working: ['agent-1', 'the look'],
    asking: ['agent-3', 'agent-2'],
    failed: ['agent-4'],
    commands: 1
  })
  expect(stripSays(panels, sessionKey(3), [], true)).toMatchObject({ at: 3, asking: ['agent-2'] })
  expect(stripSays(panels, sessionKey(1), tasks, false)).toMatchObject({ at: 1, of: 4, working: [], asking: [], failed: [] })
})
