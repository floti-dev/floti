import { expect, it } from 'vitest'
import type { KeptPanel } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostSession, HostState } from '../runtime/types'
import { groupsOf, isInGroup, joinable } from './groups'
import { homeOf, type HostNow } from './home'

const session = (id: number, parentId: number | null, state: HostSession['state'], thread: string): HostSession => ({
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
  state,
  since: null,
  detail: null,
  thread
})
const put = (thread: string, name: string): KeptPanel => ({
  id: 1,
  shows: { kind: 'session', session: thread },
  maker: null,
  kept: false,
  openedAt: '2026-12-01T10:00:00Z',
  session: { id: 1, name, conversationId: 'c', backend: 'codex' }
})
const group = (id: string, name: string) => ({ id, name, createdAt: '2026-12-01T10:00:00Z' })
const now: HostNow = {
  host: { id: 'studio', name: 'studio', address: { user: 'dev', host: 'studio', port: 22 } },
  state: { state: 'online' } as HostState,
  sessions: { asOf: 1, current: true, list: [session(1, null, 'working', 'a'), session(2, 1, 'waiting', 'b'), session(3, null, 'idle', 'c')] },
  terminals: { list: [], current: true },
  panels: {
    groups: [group('m', 'Morning'), group('r', 'Release checks')],
    owners: new Map([
      ['group m', [put('a', 'old name'), put('gone', 'Audio export')]],
      ['group r', [put('c', 'x')]]
    ])
  }
}

it('has a group’s sessions under it with those they started, names those that ended, and says when one waits', () => {
  expect(groupsOf([now]).map(({ group, rows, ended, needsYou }) => [group.name, rows.map(({ session }) => session.id), ended, needsYou])).toEqual([
    ['Morning', [1, 2], ['Audio export'], true],
    ['Release checks', [3], [], false]
  ])
  expect(groupsOf([now])[0]!.rows[0]!.group).toBe('m')
  // What waited when the host was last there may not wait now.
  expect(groupsOf([{ ...now, state: { state: 'connecting' } as HostState }])[0]).toMatchObject({ needsYou: false, live: false })
})

it('finds a group by its name and by its sessions', () => {
  const found = (typed: string) => groupsOf([now], typed).map(({ group }) => group.id)
  expect(found('morn')).toEqual(['m'])
  expect(found('AGENT-3')).toEqual(['r'])
  expect(found('nothing')).toEqual([])
  // By a session, only that one is under it.
  expect(groupsOf([now], 'audio').map(({ rows, ended }) => [rows.length, ended])).toEqual([[0, ['Audio export']]])
})

it('leaves the sessions that are in no group to the list below, and what waits to the top', () => {
  const list = [...now.sessions.list, session(4, null, 'idle', 'd'), session(5, 1, 'idle', 'e')]
  const home = homeOf([{ ...now, sessions: { ...now.sessions, list } }])
  expect(home.hosts[0]!.rows.map(({ session: { id } }) => id)).toEqual([4])
  expect(home.needsYou.map(({ session: { id } }) => id)).toEqual([2])
})

it('puts whole sessions in a group: no child session, no command, and none of a host that does not say what stays the same', () => {
  const list = [...now.sessions.list, { ...session(4, null, 'working', 'd'), command: 'pnpm dev' }, { ...session(5, null, 'idle', 'e'), thread: undefined }]
  expect(joinable(list).map(({ thread }) => thread)).toEqual(['a', 'c'])
  expect([isInGroup(now.panels, 'm', 'a'), isInGroup(now.panels, 'm', 'c'), isInGroup(now.panels, 'none', 'a')]).toEqual([true, false, false])
})

it('a host that keeps no groups has none', () => {
  expect(groupsOf([{ ...now, panels: { groups: null, owners: new Map() } }])).toEqual([])
})
