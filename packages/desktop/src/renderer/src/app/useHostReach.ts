import { useEffect, useMemo, useState } from 'react'
import type { AppSettings } from '@floti/core'
import type { HostReach } from '@floti/ui'
import type { DesktopBridge, RouteStatus } from '../../../shared/ipc'
import { bridgeFor } from './bridge'
import { readable } from './errors'

/**
 * Settings > Computers & phones' switch for reaching a host's computer from anywhere, for
 * each host: what its settings hold, how it stands, and where a change goes,
 * which is that host alone. A host whose settings are not read, or that does
 * not say how it stands (it is not connected, or its floti cannot do it), has
 * no entry.
 *
 * @param hosts the hosts that may be shown, by id; none while the page is not on screen.
 * @param settingsOf each host's settings with this device's own laid under; null while unread.
 */
export function useHostReach(
  hosts: readonly string[],
  settingsOf: (host: string) => AppSettings | null,
  bridges: (host: string) => DesktopBridge = bridgeFor
): ReadonlyMap<string, HostReach> {
  const [standing, setStanding] = useState<Readonly<Record<string, RouteStatus | null>>>({})
  // Followed again only when the set of hosts changes, not on every render.
  const key = hosts.join('\u0000')
  const followed = useMemo(() => (key === '' ? [] : key.split('\u0000')), [key])
  useEffect(() => {
    const stops = followed.map((host) =>
      bridges(host).on('route:state', (status) => setStanding((before) => ({ ...before, [host]: status })))
    )
    return () => {
      for (const stop of stops) stop()
    }
  }, [followed, bridges])

  const reach = new Map<string, HostReach>()
  for (const host of followed) {
    const settings = settingsOf(host)
    const status = standing[host] ?? null
    if (settings === null || status === null) continue
    const done = (change: Promise<unknown>): Promise<string | null> => change.then(() => null, readable)
    reach.set(host, {
      anywhere: settings.reachAnywhere,
      sshPort: settings.reachSshPort,
      relay: settings.reachRelay,
      joined: status.joined,
      problem: status.problem,
      onChange: (patch) => done(bridges(host).invoke('settings:write', patch)),
      onNewAddress: () => done(bridges(host).invoke('route:newAddress'))
    })
  }
  return reach
}
