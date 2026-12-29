import { useEffect, useState } from 'react'
import type { ChangedFiles } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { withChanges } from '../../../core/src/chat/changed'
import type { HostRuntime } from '../runtime/types'

/** What a session and those below it changed, followed while its page is there: null until its host has said, and from one that does not. */
export function useChangedFiles(host: HostRuntime, sessionId: number): ChangedFiles | null {
  const [changed, setChanged] = useState<ChangedFiles | null>(null)
  useEffect(() => {
    const following = host.subscribe(
      'session:changes',
      { hostSessionId: sessionId },
      {
        snapshot: setChanged,
        event: (event) => setChanged((held) => held && withChanges(held, event)),
        refused: () => setChanged(null)
      }
    )
    return () => {
      following.unsubscribe()
      setChanged(null)
    }
  }, [host, sessionId])
  return changed
}
