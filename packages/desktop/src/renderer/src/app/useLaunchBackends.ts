import { useEffect, useMemo, useState } from 'react'
import { bridgeFor } from './bridge'
import type { LaunchBackends } from './launchBackends'
import { useAgentsChanged } from './useAgentsChanged'

/**
 * The agent CLIs each of `hosts` has installed, in its order, and the one a
 * start that names none runs on, read through each host's own bridge: what
 * the tree's `+` and a project page's Start offer. Read again whenever
 * `hosts` or `refresh` changes, or a host says its agents did; what was read
 * before stays until the new answer arrives. A host not read yet, or whose
 * agents cannot be read, is absent: its starts name no agent CLI and offer no choice.
 */
export function useLaunchBackends(hosts: readonly string[], refresh: string): ReadonlyMap<string, LaunchBackends> {
  const [byHost, setByHost] = useState<ReadonlyMap<string, LaunchBackends>>(new Map())
  const key = hosts.join('\n')
  const [changes, setChanges] = useState(0)
  useAgentsChanged(hosts, () => setChanges((count) => count + 1))
  useEffect(() => {
    let live = true
    const wanted = key === '' ? [] : key.split('\n')
    for (const host of wanted) {
      bridgeFor(host)
        .invoke('agents:list')
        .then(
          (listing) => {
            if (!live) return
            const read: LaunchBackends =
              listing.startsOn === undefined
                ? { backends: listing.backends }
                : { backends: listing.backends, startsOn: listing.startsOn }
            setByHost((current) => new Map(current).set(host, read))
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
  }, [key, refresh, changes])
  // A host no longer listed is dropped at once, not when another answers.
  return useMemo(() => {
    const wanted = key === '' ? [] : key.split('\n')
    return new Map([...byHost].filter(([host]) => wanted.includes(host)))
  }, [byHost, key])
}
