import { useEffect, useState } from 'react'
import type { InstalledBackend } from '@floti/core/types'
import { bridgeFor } from './bridge'
import { useAgentsChanged } from './useAgentsChanged'

/**
 * The agent backends `host` has installed, in its order, read when `asking`
 * turns true and, while it is, again when the host says they changed: what
 * the profile editor's Backend, Model, Effort and Permission mode pickers
 * offer. Null while they are read and when the host cannot say,
 * where the editor offers Default and the five modes only.
 */
export function useInstalledBackends(host: string, asking: boolean): readonly InstalledBackend[] | null {
  const [answer, setAnswer] = useState<{ host: string; backends: readonly InstalledBackend[] } | null>(null)
  const [changes, setChanges] = useState(0)
  useAgentsChanged(asking ? [host] : [], () => setChanges((count) => count + 1))
  useEffect(() => {
    if (!asking) return
    let live = true
    bridgeFor(host)
      .invoke('agents:list')
      .then(
        (listing) => {
          if (live) setAnswer({ host, backends: listing.backends })
        },
        () => {
          if (live) setAnswer(null)
        }
      )
    return () => {
      live = false
    }
  }, [host, asking, changes])
  return answer !== null && answer.host === host ? answer.backends : null
}
