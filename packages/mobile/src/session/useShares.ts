import { useEffect, useState } from 'react'
import type { SharesState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostRuntime } from '../runtime/types'

/** What a host shares of its sessions' servers, followed while it is shown. Null until it says, and for one that shares none. */
export function useShares(host: HostRuntime): SharesState | null {
  const [state, setState] = useState<SharesState | null>(null)
  useEffect(() => {
    const following = host.subscribe('shares:state', null, {
      snapshot: setState,
      event: setState,
      refused: () => setState(null)
    })
    return () => following.unsubscribe()
  }, [host])
  return state
}
