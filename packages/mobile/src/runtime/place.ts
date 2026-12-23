import type { Host, HostAddress, HostDoor } from './types'

export function sameAddress(one: HostAddress, other: HostAddress): boolean {
  return one.user === other.user && one.port === other.port && one.host.toLowerCase() === other.host.toLowerCase()
}

export function sameDoor(one: HostDoor, other: HostDoor): boolean {
  return one.endpoint === other.endpoint && one.relays.join() === other.relays.join()
}

/** Whether two hosts are at one place: over SSH at one address, or behind one door, whichever relays lead to it. */
export function samePlace(one: Host, other: Host): boolean {
  if (one.address && other.address) return sameAddress(one.address, other.address)
  return one.door !== undefined && one.door.endpoint === other.door?.endpoint
}
