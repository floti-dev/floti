import type { NetworkInterfaceInfo } from 'node:os'

/**
 * Hears this computer's network change: Wi-Fi joined or left, a cable, a VPN
 * up or down. Neither Node nor Electron's main process has an event for it, so
 * the computer's own addresses are read every `NETWORK_LOOK_MS`, which asks
 * the OS and nothing on the network, and a different set is a change.
 */

/** How often the addresses are read. */
export const NETWORK_LOOK_MS = 2_000

export interface NetworkWatchDeps {
  /** This computer's addresses now (`networkAddresses`). */
  addresses: () => string
  changed: () => void
  setInterval: (run: () => void, ms: number) => unknown
  clearInterval: (timer: unknown) => void
}

/** The addresses other computers may reach, or be reached from, as one string that is the same whatever order the OS lists them in. */
export function networkAddresses(interfaces: NodeJS.Dict<NetworkInterfaceInfo[]>): string {
  return Object.entries(interfaces)
    .flatMap(([name, addresses]) =>
      (addresses ?? []).filter((address) => !address.internal).map((address) => `${name} ${address.cidr ?? address.address}`)
    )
    .sort()
    .join('\n')
}

/** Calls `changed` each time the addresses are others than at the last look. Returns the stop. */
export function watchNetwork(deps: NetworkWatchDeps): () => void {
  const look = (): string | null => {
    try {
      return deps.addresses()
    } catch {
      // Could not look: neither a change nor a new state to compare with.
      return null
    }
  }
  let last = look()
  const timer = deps.setInterval(() => {
    const now = look()
    if (now === null || now === last) return
    const known = last !== null
    last = now
    if (known) deps.changed()
  }, NETWORK_LOOK_MS)
  return () => deps.clearInterval(timer)
}
