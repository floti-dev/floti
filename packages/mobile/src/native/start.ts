import type { Phone } from '../runtime/connection'
import { Hosts } from '../runtime/hosts'
import type { Ports } from '../runtime/ports'
import type { HostsRuntime } from '../runtime/types'
import { addKey, after, dial, letGoDoor, letGoTerminals, networkChanged } from './core'
import { notifying, pushSide } from './notifying'
import { followPhone } from './phone'
import { hostBook, lastStarts, sessionsCache } from './storage'

const ports: Ports = {
  clock: {
    now: () => Date.now(),
    // A connection is also made again behind a session's page, where setTimeout stands still.
    after
  },
  dial,
  addKey,
  letGoTerminals,
  letGoDoor,
  push: pushSide,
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

let hosts: Hosts | null = null
/** The phone as it was last told of. It is followed once. */
let phone: Phone | null = null
let following: Promise<Phone> | null = null

function phoneChanged(now: Phone): void {
  // Before the hosts are asked over what they have: that finds its way anew.
  if (phone && now.network.connected && phone.network !== now.network) networkChanged()
  phone = now
  hosts?.phoneChanged(now)
}

/**
 * Opens the user's hosts, and keeps them told of the phone. It throws where they
 * cannot be read, as before the phone's first unlock, and may then be called again.
 */
export async function startHosts(): Promise<HostsRuntime> {
  following ??= followPhone(phoneChanged)
  const first = await following
  phone ??= first
  const then = phone
  hosts = await Hosts.open(ports, then)
  if (phone !== then) hosts.phoneChanged(phone)
  // What notifies keeps a copy, which an earlier version of the app may have written.
  void notifying.hostsChanged()
  return hosts
}
