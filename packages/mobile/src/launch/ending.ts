import type { HostSession } from '../runtime/types'

/** What ending a session does to the sessions it started, and to those they did. */
export interface Ending {
  /** They end with it. */
  readonly ends: readonly HostSession[]
  /** Started to outlive it, they go on, with what they started. */
  readonly outlives: readonly HostSession[]
}

/** By the desktop's rule (`closeParentPlan` in `packages/core/src/layout/childPlace.ts`), in the list's order. */
export function endingOf(sessions: readonly HostSession[], id: number): Ending {
  const reached = new Set([id])
  const outlives = new Set<HostSession>()
  const walk = (parent: number) => {
    for (const session of sessions) {
      if (session.parentId !== parent || reached.has(session.id)) continue
      reached.add(session.id)
      if (session.outlives) outlives.add(session)
      else walk(session.id)
    }
  }
  walk(id)
  const ends = sessions.filter((session) => session.id !== id && reached.has(session.id) && !outlives.has(session))
  return { ends, outlives: sessions.filter((session) => outlives.has(session)) }
}

/** `a`, `a and b`, `a, b and c`. */
export function listed(names: readonly string[]): string {
  const last = names.at(-1) ?? ''
  return names.length < 2 ? last : `${names.slice(0, -1).join(', ')} and ${last}`
}
