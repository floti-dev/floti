import { useEffect, useState } from 'react'
import type { HostRuntime } from '../runtime/types'
import type { LocalModelsState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/**
 * What a host says of its local models, while it is shown. Null until it has,
 * and from a host that cannot: one of an earlier version refuses the channel.
 */
export function useLocalModels(runtime: HostRuntime | null): LocalModelsState | null {
  const [told, setTold] = useState<{ host: HostRuntime; state: LocalModelsState } | null>(null)
  useEffect(() => {
    if (!runtime) return
    const take = (state: LocalModelsState) => setTold({ host: runtime, state })
    const following = runtime.subscribe('localModels:status', null, { snapshot: take, event: take, refused: () => setTold(null) })
    return () => following.unsubscribe()
  }, [runtime])
  return told !== null && told.host === runtime ? told.state : null
}

/** Has the host look again, as models and the servers that have them come and go. What it finds is told as any change is. */
export function lookAtModels(runtime: HostRuntime | null): void {
  runtime?.request('localModels:look', null).catch(() => undefined)
}
