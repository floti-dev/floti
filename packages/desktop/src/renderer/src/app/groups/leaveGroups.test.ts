import { beforeEach, expect, it, vi } from 'vitest'
import type { KeptPanels, PanelOwner, PanelShows } from '../../../../shared/host/protocol'
import { bridge } from '../bridge.testkit'
import { leaveGroups, type GroupLists } from './useGroups'

vi.mock('../bridge', () => import('../bridge.testkit'))

const holds = (owner: PanelOwner, ...panels: [number, PanelShows][]): KeptPanels['owners'][number] => ({
  owner,
  panels: panels.map(([id, shows]) => ({ id, shows, maker: null, kept: true, openedAt: '', session: null }))
})
const session = (thread: string): PanelShows => ({ kind: 'session', session: thread })
const lists: GroupLists = {
  of: new Map(),
  known: new Map(),
  has: () => true,
  panels: new Map([
    [
      'local',
      {
        owners: [
          holds({ kind: 'group', group: 'g1' }, [1, session('a')], [2, session('b')]),
          holds({ kind: 'group', group: 'g2' }, [3, session('a')]),
          holds({ kind: 'session', session: 'b' }, [4, session('a')])
        ]
      }
    ]
  ])
}

beforeEach(() => {
  bridge.reset()
  bridge.answer('panels:remove', () => undefined)
})

it('takes a closed session out of every group that has it, and leaves what a session borrowed', () => {
  leaveGroups(lists, 'local', 'a')
  expect(bridge.invoked('panels:remove')).toEqual([{ panel: 1 }, { panel: 3 }])
})

it('asks nothing for a session with no lasting id, or a host that keeps no groups', () => {
  leaveGroups(lists, 'local', undefined)
  leaveGroups(lists, 'box', 'a')
  expect(bridge.invoked('panels:remove')).toEqual([])
})
