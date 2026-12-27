import type { ServerShare, SessionRecord, SharesStatus } from '@floti/core/types'
import type { DesktopBridge } from '../../../shared/ipc'
import { useHostStates } from './useHostStates'

/** What each of `hosts` shares: its sessions' servers and its artifacts. One that does not say has no entry. */
export function useShares(
  hosts: readonly string[],
  bridges?: (host: string) => DesktopBridge
): ReadonlyMap<string, SharesStatus> {
  return useHostStates('shares:state', hosts, bridges)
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
