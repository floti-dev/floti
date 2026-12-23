import { networkChanged } from '../../modules/mobile-core/src'
import type { Phone } from '../runtime/connection'
import { Hosts } from '../runtime/hosts'
import type { Network, Ports } from '../runtime/ports'
import type { HostsRuntime } from '../runtime/types'
import { addKey, dial, held } from './core'
import { notifying } from './notifying'
import { followPhone } from './phone'
import { hostBook, lastStarts, sessionsCache } from './storage'

const ports: Ports = {
  clock: {
    now: () => Date.now(),
    after: (ms, ring) => {
      const timer = setTimeout(ring, ms)
      return () => clearTimeout(timer)
    }
  },
  dial,
  held,
  addKey,
  book: {
    load: hostBook.load,
    async save(saved) {
      await hostBook.save(saved)
      await notifying.hostsChanged()
    },
    async remove(id) {
      await hostBook.remove(id)
      await notifying.hostsChanged()
    }
  },
  cache: {
    ...sessionsCache,
    async remove(id) {
      await sessionsCache.remove(id)
      await lastStarts.remove(id)
    }
  },
  log: (what, error) => console.warn(`Failed ${what}:`, error),
  // eslint-disable-next-line no-console -- this is the app’s log, and nothing went wrong
  note: (line) => console.info(line),
  newId: () => `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`
}

/** Opens the user's hosts, and keeps them told of the phone. Called once. */
export async function startHosts(): Promise<HostsRuntime> {
  let hosts: Hosts | null = null
  let missed: Phone | null = null
  let on: Network | null = null
  const phone = await followPhone((now) => {
    // Before the hosts are asked over what they have: that finds its way anew.
    if (on && now.network.connected && on !== now.network) networkChanged()
    on = now.network
    if (hosts) hosts.phoneChanged(now)
    else missed = now
  })
  hosts = await Hosts.open(ports, phone)
  if (missed) hosts.phoneChanged(missed)
  // What notifies keeps a copy, which an earlier version of the app may have written.
  void notifying.hostsChanged()
  return hosts
}
