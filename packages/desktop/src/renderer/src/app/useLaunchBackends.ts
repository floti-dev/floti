import { useEffect, useMemo, useState } from 'react'
import type { InstalledBackend } from '@floti/core/types'
import { bridgeFor } from './bridge'

/**
 * The agent CLIs each of `hosts` has installed, in its order, read through
 * each host's own bridge: what the tree's `+` and a project page's Start
 * offer. Read again whenever `hosts` or `refresh` changes; what was read
 * before stays until the new answer arrives. A host not read yet, or whose
 * agents cannot be read, is absent: its starts name no agent CLI and offer
 * no choice.
 */
export function useLaunchBackends(
  hosts: readonly string[],
  refresh: string
): ReadonlyMap<string, readonly InstalledBackend[]> {
  const [byHost, setByHost] = useState<ReadonlyMap<string, readonly InstalledBackend[]>>(new Map())
  const key = hosts.join('\n')
  useEffect(() => {
    let live = true
    const wanted = key === '' ? [] : key.split('\n')
    for (const host of wanted) {
      bridgeFor(host)
        .invoke('agents:list')
        .then(
          (listing) => {
            if (live) setByHost((current) => new Map(current).set(host, listing.backends))
          },
          () => {
            if (!live) return
            setByHost((current) => {
              if (!current.has(host)) return current
              const next = new Map(current)
              next.delete(host)
              return next
            })
          }
        )
    }
    return () => {
      live = false
    }
  }, [key, refresh])
  // A host no longer listed is dropped at once, not when another answers.
  return useMemo(() => {
    const wanted = key === '' ? [] : key.split('\n')
    return new Map([...byHost].filter(([host]) => wanted.includes(host)))
  }, [byHost, key])
}
