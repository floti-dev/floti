import type { HostId } from '../runtime/types'

/** A page of the stack, as the navigation keeps it. */
interface Open {
  name: string
  params?: object
}

/**
 * How many pages go when a session ends from its menu, the last of `open`: the
 * menu, and the session's own page where that is what is under it.
 */
export function pagesOfEnded(open: readonly Open[], hostId: HostId, sessionId: number): number {
  const under = open.at(-2)
  if (under?.name !== 'Session') return 1
  const page = under.params as { hostId?: HostId; sessionId?: number } | undefined
  return page?.hostId === hostId && page.sessionId === sessionId ? 2 : 1
}
