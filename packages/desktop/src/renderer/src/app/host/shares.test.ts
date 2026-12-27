import type { SharesStatus } from '@floti/core/types'
import { expect, it } from 'vitest'
import { FakeConnection, fakeReach } from '../../../../../test/fake-connection'
import type * as P from '../../../../shared/host/protocol'
import { createSharesAdapter } from './shares'

const share = (source: object, over: Partial<P.Share> = {}): P.Share => ({
  source: source as P.ShareSource,
  scope: 'tailnet',
  phase: 'shared',
  address: 'https://computer.example.ts.net:5173',
  askedBy: null,
  ...over
})

const link: P.ArtifactShareLink = {
  phase: 'shared',
  address: 'https://computer.example.ts.net/k7mx/',
  askedBy: 'agent',
  problem: null,
  allowAt: null,
  settling: false
}

it('tells what a host shares of its sessions’ servers and its artifacts, asks for one, and says nothing once the host stops saying', async () => {
  const asked: unknown[] = []
  const connection = new FakeConnection().answer('shares:ask', (request) => {
    asked.push(request)
    return null
  })
  const adapter = createSharesAdapter(fakeReach(connection, 'No host.'))
  const told: (SharesStatus | null)[] = []
  adapter.events?.['shares:state']?.((status) => told.push(status))
  await Promise.resolve()

  connection.snapshot('shares:state', { on: false, problem: null, shares: [] })
  connection.push('shares:state', {
    on: true,
    problem: null,
    // The first is as a host before public links tells it, and the last of a kind a later host may have.
    shares: [
      share({ kind: 'sessionPort', session: 3, port: 5173 }),
      share({ kind: 'sessionPort', session: 3, port: 5174 }, { public: null }),
      share({ kind: 'storedPage', page: 1 })
    ],
    artifacts: [{ artifact: 'ab12', tailnet: null, public: link }]
  })
  expect(told).toEqual([
    null,
    { on: false, problem: null, servers: [], artifacts: [] },
    {
      on: true,
      problem: null,
      servers: [
        { session: 3, port: 5173, phase: 'shared', address: 'https://computer.example.ts.net:5173' },
        { session: 3, port: 5174, phase: 'shared', address: 'https://computer.example.ts.net:5173', public: null }
      ],
      artifacts: [{ artifact: 'ab12', tailnet: null, public: link }]
    }
  ])

  await adapter.requests?.['shares:ask']?.({ session: 3, port: 9000, share: true, public: true })
  expect(asked).toEqual([{ session: 3, port: 9000, share: true, public: true }])
  connection.subscriptions.get('shares:state')?.error?.(new Error('the host restarted'))
  expect(told.at(-1)).toBeNull()
})
