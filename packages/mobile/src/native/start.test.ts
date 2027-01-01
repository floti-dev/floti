import { expect, test, vi } from 'vitest'
import type { Phone } from '../runtime/connection'
import { HOST, KNOWN, settle, UNREACHABLE, World } from '../runtime/testkit'

const given = vi.hoisted(() => ({ changed: (_: unknown) => {}, dial: vi.fn(), after: vi.fn((_ms: number, _ring: () => void) => () => {}), load: vi.fn(), networkChanged: vi.fn() }))

vi.mock('./core', () => ({
  addKey: vi.fn(),
  after: given.after,
  dial: given.dial,
  letGoTerminals: vi.fn(),
  letGoDoor: vi.fn(),
  networkChanged: given.networkChanged
}))
vi.mock('./notifying', () => ({ notifying: { hostsChanged: async () => {} }, pushSide: null }))
vi.mock('./storage', () => ({
  hostBook: { load: given.load },
  sessionsCache: { load: async () => null }
}))
vi.mock('./phone', () => ({
  followPhone: async (changed: (phone: Phone) => void): Promise<Phone> => {
    given.changed = changed as (phone: unknown) => void
    return { inFront: true, network: { connected: false, via: '', kind: 'unknown' } }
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

test('hosts that could not be read are read again, with the phone as it is by then', async () => {
  const world = new World()
  given.dial.mockImplementation(world.dial)
  given.load.mockRejectedValueOnce(new Error('locked'))
  vi.resetModules()
  const { startHosts } = await import('./start')
  await expect(startHosts()).rejects.toThrow('locked')
  given.changed(world.phone)
  given.load.mockResolvedValue([{ host: HOST, known: KNOWN }])
  await startHosts()
  expect(world.links).toHaveLength(1)
})

test('the way through a relay is told when the phone is on another network, and of nothing else', async () => {
  given.load.mockResolvedValue([])
  const { startHosts } = await import('./start')
  await startHosts()
  given.networkChanged.mockClear()
  const wifi = { connected: true, via: 'wifi', kind: 'wifi' } as const
  given.changed({ inFront: true, network: wifi })
  given.changed({ inFront: false, network: wifi })
  expect(given.networkChanged).toHaveBeenCalledTimes(1)
  given.changed({ inFront: false, network: { connected: false, via: '', kind: 'unknown' } })
  expect(given.networkChanged).toHaveBeenCalledTimes(1)
  given.changed({ inFront: false, network: { connected: true, via: 'cellular', kind: 'mobile' } })
  expect(given.networkChanged).toHaveBeenCalledTimes(2)
})

test('a connection that failed is made again when the core says the wait is over', async () => {
  const world = new World()
  given.dial.mockImplementation(world.dial)
  given.load.mockResolvedValue([{ host: HOST, known: KNOWN }])
  const { startHosts } = await import('./start')
  await startHosts()
  given.changed(world.phone)
  given.after.mockClear()
  await world.link.fail(UNREACHABLE)
  const [ms, ring] = given.after.mock.lastCall ?? []
  expect(ms).toBe(1_000)
  const made = world.links.length
  ring?.()
  expect(world.links).toHaveLength(made + 1)
})
