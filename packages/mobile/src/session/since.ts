import { useState } from 'react'
import type { HostState } from '../runtime/types'
import { clock } from './clock'
import type { Held } from './terminal/size'

/** What was last known of a session or a terminal, which its host stops listing when it ends. */
export function useLatest<T extends object>(now: T | null): T | null {
  const [latest, setLatest] = useState(now)
  if (now !== null && now !== latest) setLatest(now)
  return now ?? latest
}

/** When the host went away, epoch ms, or null while it is here. */
export function useAwaySince(state: HostState): number | null {
  const online = state.state === 'online'
  const [since, setSince] = useState<number | null>(null)
  if (online && since !== null) setSince(null)
  if (!online && since === null) setSince(clock.now())
  return since
}

/** From when the terminal's screen is while its host is away: it may have been left before that. */
export function screenSince(screen: Held | null, awaySince: number | null): number | null {
  if (screen === null || awaySince === null) return null
  return Math.min(screen.until ?? awaySince, awaySince)
}
