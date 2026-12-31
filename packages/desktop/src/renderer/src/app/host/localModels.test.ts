import { expect, it } from 'vitest'
import { FakeConnection, fakeReach } from '../../../../../test/fake-connection'
import type * as P from '../../../../shared/host/protocol'
import { createLocalModelsAdapter } from './localModels'

const STATE = { models: [], looking: true } as unknown as P.LocalModelsState

it('asks a host only once something listens, tells what it says, and nothing from a host without the channel', async () => {
  const connection = new FakeConnection()
  const reach = fakeReach(connection, 'No host.')
  const adapter = createLocalModelsAdapter(reach)
  await reach.connect()
  expect(connection.subscriptions.size).toBe(0)

  const told: (P.LocalModelsState | null)[] = []
  const stop = adapter.events!['localModels:status']!((state) => told.push(state))
  await Promise.resolve()
  connection.snapshot('localModels:status', STATE)
  connection.subscriptions.get('localModels:status')!.error!(new Error('no such channel'))
  expect(told).toEqual([null, STATE, null])

  await adapter.requests!['localModels:unload']!({ id: 'finch' })
  expect(connection.payloads('localModels:unload')).toEqual([{ id: 'finch' }])
  stop()
})
