import { expect, it } from 'vitest'
import { FakeConnection, fakeReach } from '../../../../../test/fake-connection'
import type * as P from '../../../../shared/host/protocol'
import { createPanelsAdapter } from './panels'

it('tells the groups a host keeps, a later listener too, and nothing once the host stops saying', async () => {
  const connection = new FakeConnection()
  const adapter = createPanelsAdapter(fakeReach(connection, 'No host.'))
  const told: (P.KeptGroups | null)[] = []
  adapter.events?.['groups:list']?.((groups) => told.push(groups))
  await Promise.resolve()

  const groups = { groups: [{ id: 'g1', name: 'Morning', createdAt: '2026-12-27T00:00:00Z' }] }
  connection.snapshot('groups:list', { groups: [] })
  connection.push('groups:list', groups)
  expect(told).toEqual([null, { groups: [] }, groups])
  adapter.events?.['groups:list']?.((late) => expect(late).toEqual(groups))()

  connection.subscriptions.get('groups:list')?.error?.(new Error('not served'))
  expect(told.at(-1)).toBeNull()
})
