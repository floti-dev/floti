import { expect, it } from 'vitest'
import type { HostSession } from '../runtime/types'
import { agentsOf, countOf, mattersOf, rowSays, type Task, tasksOf } from './agents'

const session = (id: number, parentId: number | null, more: Partial<HostSession> = {}): HostSession => ({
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
const ids = (sessions: readonly HostSession[] = []) => sessions.map(({ id }) => id)
const of = (list: readonly HostSession[], id = 1) => {
  const agents = agentsOf(list, id)
  if (!agents) throw new Error('It has no family')
  return agents
}

it('a session by itself has nobody', () => {
  expect(agentsOf([session(1, null), session(2, null)], 1)).toBeNull()
})

it('those that need the user come first, the longest waiting of them before the others', () => {
  const agents = of([
    session(1, null),
    session(2, 1),
    session(3, 1, { state: 'waiting', since: 500 }),
    session(4, 1, { state: 'waiting', since: 100 }),
    session(5, 1, { state: 'waiting' })
  ])
  expect(ids(agents.asking)).toEqual([4, 3, 5])
  expect(ids(agents.others)).toEqual([2])
  expect(mattersOf(agents, true)).toMatchObject({ one: { id: 4 }, name: 'agent-4', says: 'and 2 more need you' })
})

it('a parent that needs the user is on its child’s line', () => {
  const agents = of([session(1, null, { state: 'waiting' }), session(2, 1)], 2)
  expect(mattersOf(agents, true)).toMatchObject({ one: { id: 1 }, says: 'needs you' })
})

it('folds those whose turn is over once there are two, but never who is over the session or waits on work of its own', () => {
  const idle = { state: 'idle' } as const
  const list = [session(1, null, idle), session(2, 1, idle), session(3, 2), session(4, 2, idle), session(5, 1, { state: 'pending' })]
  expect(ids(of(list, 3).others)).toEqual([1, 2, 4, 5])
  const more = of([...list, session(6, 1, idle)], 3)
  expect(ids(more.others)).toEqual([1, 2, 5])
  expect(ids(more.idle)).toEqual([4, 6])
})

it('says the one with an error, then the only one, then how many there are', () => {
  const failed = session(2, 1, { state: 'error' })
  expect(mattersOf(of([session(1, null), failed, session(3, 1)]), true)).toMatchObject({ one: { id: 2 }, says: 'has an error' })
  expect(mattersOf(of([session(1, null), session(2, 1)]), true)).toMatchObject({ name: 'agent-2', says: 'working' })
  expect(mattersOf(of([session(1, null), session(2, 1, { state: 'pending' })]), true)).toMatchObject({ says: 'waiting' })
  const several = of([
    session(1, null),
    session(2, 1),
    session(3, 1, { state: 'idle' }),
    session(4, 1, { command: 'pnpm dev', state: 'unknown' })
  ])
  expect(mattersOf(several, true)).toEqual({ one: null, name: '2 agents, 1 command', says: '1 working' })
})

it('says no state of a host that is away', () => {
  const agents = of([session(1, null), session(2, 1, { state: 'waiting' }), session(3, 1)])
  expect(mattersOf(agents, false)).toEqual({ one: null, name: '2 agents', says: '' })
  expect(countOf(agents, false).says).toBe('')
})

it('a row says waiting or idle and for how long, and never waiting of one that needs the user', () => {
  const says = (state: HostSession['state'], since: number | null = 0) => rowSays({ state, since, command: null }, 600_000)
  expect([says('pending'), says('pending', 600_000), says('pending', null)]).toEqual(['waiting 10m', 'waiting', 'waiting'])
  expect([says('idle'), says('idle', null)]).toEqual(['idle 10m', 'idle'])
  expect([says('waiting'), says('waiting', null)]).toEqual(['10m', 'needs you'])
  expect([says('working'), says('working', null)]).toEqual(['10m', 'working'])
  expect([says('error'), says('crashed'), says('unknown')]).toEqual(['error', 'crashed', 'running'])
})

it('a command says what its program reports and how far it is, and is counted as one that works', () => {
  const command = { command: 'pnpm build', since: 0 }
  expect(rowSays({ ...command, state: 'working', progress: 40 }, 600_000)).toBe('working 40%')
  expect(rowSays({ ...command, state: 'waiting' }, 600_000)).toBe('needs you')
  const build = session(2, 1, { ...command, state: 'working', progress: 40 })
  expect(mattersOf(of([session(1, null), build]), true)).toMatchObject({ one: { id: 2 }, says: 'working 40%' })
  expect(countOf(of([session(1, null), build, session(3, 1)]), true).says).toBe('2 working')
})

const task = (id: string, kind: Task['kind'] = 'command'): Task => ({
  id,
  kind,
  name: `the ${id}`,
  isCommandLine: false,
  since: 0,
  backend: 'claude-code'
})
const withTasks = (list: readonly HostSession[], ...tasks: Task[]) => {
  const agents = agentsOf(list, 1, list, tasks)
  if (!agents) throw new Error('Nothing runs beside it')
  return agents
}

it('what the agent runs in the background has the line to itself, by its name where it is the only one', () => {
  const alone = withTasks([session(1, null)], task('build'))
  expect(mattersOf(alone, true)).toMatchObject({ one: null, task: { id: 'build' }, name: 'the build', says: 'running' })
  expect(mattersOf(withTasks([session(1, null)], task('look', 'agent')), true)).toMatchObject({ says: 'working' })
  expect(mattersOf(alone, false).says).toBe('')
  const several = mattersOf(withTasks([session(1, null)], task('build'), task('watch'), task('look', 'agent')), true)
  expect(several).toEqual({ one: null, name: '1 agent, 2 commands', says: '1 working' })
})

it('is counted with what Floti runs, after who needs the user', () => {
  const list = [session(1, null), session(2, 1), session(3, 1, { command: 'pnpm dev', state: 'unknown' })]
  expect(mattersOf(withTasks(list, task('build'), task('look', 'agent')), true)).toEqual({
    one: null,
    name: '2 agents, 2 commands',
    says: '2 working'
  })
  expect(mattersOf(withTasks(list.slice(0, 2), task('build')), true).name).toBe('1 agent, 1 command')
  const asked = withTasks([session(1, null), session(2, 1, { state: 'waiting' })], task('build'))
  expect(mattersOf(asked, true)).toMatchObject({ one: { id: 2 }, says: 'needs you' })
})

it('takes the tasks by the phone’s clock, and none that could not be told or of a session that is gone', () => {
  const told = [{ id: 'b1', kind: 'command', name: 'pnpm build', nameIsCommandLine: true, startedAtMs: 1_000 }] as const
  expect(tasksOf(told, session(1, null), 500)).toEqual([
    { id: 'b1', kind: 'command', name: 'pnpm build', isCommandLine: true, since: 1_500, backend: 'claude-code' }
  ])
  expect(tasksOf(null, session(1, null), 0)).toEqual([])
  expect(tasksOf(told, undefined, 0)).toEqual([])
})
