import { useCallback, useState } from 'react'
import { lastFailedCommands, paneId, sessionRef, type SessionRecord, type SessionRef } from '@floti/core/types'

export interface FailedCommands {
  /** The commands on `host` that failed and that nobody has looked at yet: each keeps its capsule. */
  unseen: (host: string, sessions: readonly SessionRecord[]) => number[]
  /** A child was opened. */
  look: (child: SessionRef) => void
}

/** Which failed commands were looked at, for as long as the window lives. */
export function useFailedCommands(): FailedCommands {
  const [seen, setSeen] = useState<ReadonlySet<string>>(new Set())
  return {
    unseen: useCallback(
      (host, sessions) => [...lastFailedCommands(sessions)].filter((id) => !seen.has(paneId(sessionRef(id, host)))),
      [seen]
    ),
    look: useCallback((child) => setSeen((before) => new Set(before).add(paneId(child))), [])
  }
}
