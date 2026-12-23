import { useEffect, useState } from 'react'
import type { HostRuntime } from '../runtime/types'
import { type HostLevels, hostLevels } from './levels'

/** What a host tells phones by default, followed while it is shown. Null until it says, and for one that has no levels. */
export function useHostLevels(host: HostRuntime | null): HostLevels | null {
  const [levels, setLevels] = useState<HostLevels | null>(null)
  useEffect(() => {
    if (!host) return
    const following = host.subscribe('settings:changed', null, {
      snapshot: (settings) => setLevels(hostLevels(settings)),
      event: (settings) => setLevels(hostLevels(settings)),
      refused: () => setLevels(null)
    })
    return () => following.unsubscribe()
  }, [host])
  return levels
}
