import type { NetworkInterfaceInfo } from 'node:os'
import { describe, expect, it } from 'vitest'
import { NETWORK_LOOK_MS, networkAddresses, watchNetwork } from './network-watch'

const address = (cidr: string, internal = false): NetworkInterfaceInfo => ({
  address: cidr.split('/')[0]!,
  netmask: '255.255.255.0',
  family: 'IPv4',
  mac: '00:00:00:00:00:00',
  internal,
  cidr
})

describe('hearing this computer’s network change', () => {
  it('tells each change of address once, and nothing while they stay the same or cannot be read', () => {
    let now: string | null = 'wifi 192.0.2.5/24'
    let look: (() => void) | null = null
    let every = 0
    let changes = 0
    const stop = watchNetwork({
      addresses: () => {
        if (now === null) throw new Error('not now')
        return now
      },
      changed: () => (changes += 1),
      setInterval: (run, ms) => {
        look = run
        every = ms
        return 1
      },
      clearInterval: () => (look = null)
    })
    const step = (): void => look?.()
    expect(every).toBe(NETWORK_LOOK_MS)
    step()
    expect(changes).toBe(0)
    now = ''
    step()
    step()
    expect(changes).toBe(1)
    now = null
    step()
    now = ''
    step()
    expect(changes).toBe(1)
    now = 'wifi 198.51.100.7/24'
    step()
    expect(changes).toBe(2)
    stop()
    expect(look).toBeNull()
  })

  it('reads the same addresses the same in any order, leaving out this computer’s own', () => {
    const wifi = [address('192.0.2.5/24')]
    const vpn = [address('198.51.100.7/32')]
    const both = networkAddresses({ wifi, vpn, lo: [address('127.0.0.1/8', true)] })
    expect(both).toBe(networkAddresses({ vpn, wifi }))
    expect(both).not.toContain('127.0.0.1')
    expect(both).not.toBe(networkAddresses({ wifi }))
  })
})
