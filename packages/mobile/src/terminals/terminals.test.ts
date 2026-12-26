import { expect, it } from 'vitest'
import type { Welcome } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostState, HostTerminal } from '../runtime/types'
import { terminalName } from './name'
import { reportedIn } from './reported'
import { listedAs, standingOf } from './standing'

const terminal = (id: number, more: Partial<HostTerminal> = {}): HostTerminal => ({
  id,
  folder: '/work/site',
  shell: 'C:\\Program Files\\Git\\bin\\bash.exe',
  title: null,
  running: [],
  startedAtMs: 5,
  openedBy: null,
  exited: false,
  ...more
})
const online = () => ({ state: 'online', welcome: {} as Welcome }) satisfies HostState
const AWAY: HostState = { state: 'connecting', step: 'reaching', after: null }

it('is called by what runs in it, and by its shell at the prompt', () => {
  expect(terminalName(terminal(1, { running: ['node.exe'] }))).toBe('node')
  expect(terminalName(terminal(1, { title: 'MINGW64:/c/work' }))).toBe('bash')
})

it('says what its program reports, until its shell is gone', () => {
  const report = { activity: 'busy', progress: 40, waitingFor: null, message: null, sinceMs: 1 } as const
  expect(reportedIn(terminal(1, { report }))).toEqual({ state: 'working', says: 'working 40%', detail: null })
  expect(reportedIn(terminal(1, { report: { ...report, activity: 'error', message: 'No disk' } }))).toEqual({
    state: 'error',
    says: 'error',
    detail: 'No disk'
  })
  expect(reportedIn(terminal(1))).toBeNull()
  expect(reportedIn(terminal(1, { report, exited: true }))).toBeNull()
})

it('is open only once the connection there is has listed the same one', () => {
  const which = { id: 1, startedAtMs: 5, openedOn: null }
  const at = (state: HostState, current: boolean, ...list: HostTerminal[]) => standingOf(state, { list, current }, which)
  expect(at(online(), true, terminal(1))).toBe('open')
  expect(at(online(), false, terminal(1))).toBe('away')
  expect(at(AWAY, true, terminal(1))).toBe('away')
  expect(at(online(), true)).toBe('closed')
  expect(at(online(), true, terminal(1, { exited: true }))).toBe('closed')
  // The host started anew and gave its number to another.
  expect(at(online(), true, terminal(1, { startedAtMs: 9 }))).toBe('closed')
})

it('one just opened is waited for on the connection that opened it, and no other', () => {
  const state = online()
  const which = { id: 1, startedAtMs: undefined, openedOn: state.welcome }
  const list = { list: [terminal(1, { exited: true, startedAtMs: 2 })], current: true }
  expect(standingOf(state, list, which)).toBe('opening')
  expect(standingOf(online(), list, which)).toBe('closed')
  expect(listedAs({ ...list, list: [...list.list, terminal(1)] }, which)?.startedAtMs).toBe(5)
})
