import { useEffect, useMemo, useState } from 'react'
import type { ServerShare, SessionRecord, SharesStatus } from '@floti/core/types'
import type { DesktopBridge } from '../../../shared/ipc'
import { bridgeFor } from './bridge'

/** What each of `hosts` shares of its sessions' servers. One that does not say has no entry. */
export function useShares(
  hosts: readonly string[],
  bridges: (host: string) => DesktopBridge = bridgeFor
): ReadonlyMap<string, SharesStatus> {
  const [told, setTold] = useState<ReadonlyMap<string, SharesStatus>>(new Map())
  // Followed again only when the set of hosts changes, not on every render.
  const key = hosts.join('\u0000')
  const followed = useMemo(() => (key === '' ? [] : key.split('\u0000')), [key])
  useEffect(() => {
    const tell = (host: string, status: SharesStatus | null): void =>
      setTold((before) => {
        const next = new Map(before)
        if (status === null) next.delete(host)
        else next.set(host, status)
        return next
      })
    const stops = followed.map((host) => bridges(host).on('shares:state', (status) => tell(host, status)))
    return () => {
      for (const stop of stops) stop()
      setTold(new Map())
    }
  }, [followed, bridges])
  return told
}

/**
 * The servers of session `id` and of every session under it, in the order of
 * their ports, without a debugger's, which is never shared.
 */
export function serversOf(
  status: SharesStatus | undefined,
  sessions: readonly SessionRecord[],
  id: number
): readonly ServerShare[] {
  if (status === undefined || status.servers.length === 0) return []
  const family = new Set([id])
  // Each pass takes one more generation, so it ends whatever order they come in.
  for (let size = 0; size !== family.size; ) {
    size = family.size
    for (const { id: each, parentId } of sessions) {
      if (parentId !== undefined && parentId !== null && family.has(parentId)) family.add(each)
    }
  }
  return status.servers
    .filter(({ session, phase }) => family.has(session) && phase !== 'debugger')
    .toSorted((a, b) => a.port - b.port || a.session - b.session)
}
