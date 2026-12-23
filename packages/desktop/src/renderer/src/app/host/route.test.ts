import { describe, expect, it } from 'vitest'
import { FakeConnection, fakeReach } from '../../../../../test/fake-connection'
import type * as P from '../../../../shared/host/protocol'
import type { RouteStatus } from '../../../../shared/ipc'
import { createRouteAdapter } from './route'

const ADDRESS: P.RouteAddress = { key: 'aa'.repeat(32), secret: 'bb'.repeat(32), relays: ['https://relay.example/'] }

describe('how a host is reached from anywhere, over the window’s own connection', () => {
  it('says whether it is on and joined, never the address, and nothing once the host stops saying', async () => {
    const connection = new FakeConnection().answer('route:newAddress', () => ({ address: ADDRESS, joined: false, problem: null }))
    const adapter = createRouteAdapter(fakeReach(connection, 'No host.'))
    const told: (RouteStatus | null)[] = []
    const stop = adapter.events?.['route:state']?.((status) => told.push(status))
    await Promise.resolve()

    connection.snapshot('route:state', { address: null, joined: false, problem: null })
    connection.push('route:state', { address: ADDRESS, joined: true, problem: null })
    connection.push('route:state', { address: null, joined: false, problem: 'The key could not be read.' })
    expect(told).toEqual([
      null,
      { on: false, joined: false, problem: null },
      { on: true, joined: true, problem: null },
      { on: true, joined: false, problem: 'The key could not be read.' }
    ])
    expect(JSON.stringify(told)).not.toContain('bbbb')

    // One that opens the page later is told what stands.
    const later: (RouteStatus | null)[] = []
    adapter.events?.['route:state']?.((status) => later.push(status))
    expect(later).toEqual([{ on: true, joined: false, problem: 'The key could not be read.' }])

    await expect(adapter.requests?.['route:newAddress']?.()).resolves.toBeUndefined()
    connection.subscriptions.get('route:state')?.error?.(new Error('the host restarted'))
    expect(told.at(-1)).toBeNull()
    stop?.()
  })
})
