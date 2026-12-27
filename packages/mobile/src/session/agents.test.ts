import { expect, it } from 'vitest'
import type { HostSession } from '../runtime/types'
import { rowSays, tasksOf } from './agents'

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

it('a row says waiting or idle and for how long, and never waiting of one that needs the user', () => {
  const says = (state: HostSession['state'], since: number | null = 0) => rowSays({ state, since, command: null }, 600_000)
  expect([says('pending'), says('pending', 600_000), says('pending', null)]).toEqual(['waiting 10m', 'waiting', 'waiting'])
  expect([says('idle'), says('idle', null)]).toEqual(['idle 10m', 'idle'])
  expect([says('waiting'), says('waiting', null)]).toEqual(['10m', 'needs you'])
  expect([says('working'), says('working', null)]).toEqual(['10m', 'working'])
  expect([says('error'), says('crashed'), says('unknown')]).toEqual(['error', 'crashed', 'running'])
})

it('a command says what its program reports and how far it is', () => {
  const command = { command: 'pnpm build', since: 0 }
  expect(rowSays({ ...command, state: 'working', progress: 40 }, 600_000)).toBe('working 40%')
  expect(rowSays({ ...command, state: 'waiting' }, 600_000)).toBe('needs you')
})

it('takes the tasks by the phone’s clock, and none that could not be told or of a session that is gone', () => {
  const told = [{ id: 'b1', kind: 'command', name: 'pnpm build', nameIsCommandLine: true, startedAtMs: 1_000 }] as const
  expect(tasksOf(told, session(1, null), 500)).toEqual([
    { id: 'b1', kind: 'command', name: 'pnpm build', isCommandLine: true, since: 1_500, backend: 'claude-code' }
  ])
  expect(tasksOf(null, session(1, null), 0)).toEqual([])
  expect(tasksOf(told, undefined, 0)).toEqual([])
})
