import { expect, test, vi } from 'vitest'
import type { Phone } from '../runtime/connection'
import { HOST, KNOWN, settle, World } from '../runtime/testkit'

const given = vi.hoisted(() => ({ changed: (_: unknown) => {}, dial: vi.fn(), load: vi.fn() }))

vi.mock('./core', () => ({ addKey: vi.fn(), dial: given.dial, held: () => null }))
vi.mock('./notifying', () => ({ notifying: { hostsChanged: async () => {} } }))
vi.mock('./storage', () => ({
  hostBook: { load: given.load },
  sessionsCache: { load: async () => null }
}))
vi.mock('./phone', () => ({
  followPhone: async (changed: (phone: Phone) => void): Promise<Phone> => {
    given.changed = changed as (phone: unknown) => void
    return { inFront: true, network: { connected: false, via: '' } }
  }
}))

test('a network that comes while the hosts are being read is not missed', async () => {
  const world = new World()
  given.dial.mockImplementation(world.dial)
  const read = Promise.withResolvers<unknown>()
  given.load.mockReturnValue(read.promise)
  const { startHosts } = await import('./start')
  const starting = startHosts()
  await settle()
  given.changed(world.phone)
  read.resolve([{ host: HOST, known: KNOWN }])
  await starting
  expect(world.links).toHaveLength(1)
})
