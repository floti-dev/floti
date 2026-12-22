import type { HostId, HostSession } from '../runtime/types'

/**
 * The sessions that started one another, by the desktop's rule
 * (`packages/core/src/layout/family.ts`): a session stands under the one that
 * started it only while that one runs. A host's list has parents before their
 * children, so one pass over it finds them.
 */

/**
 * Everyone running in `sessionId`'s family, the top parent first and then in
 * the host's order. Empty when there is nobody but itself. `known` is the last
 * list the session was in: one that has ended belongs with the nearest session
 * over it that still runs.
 */
export function familyOf(
  list: readonly HostSession[],
  sessionId: number,
  known: readonly HostSession[] = list
): readonly HostSession[] {
  const tops = new Map<number, number>()
  for (const { id, parentId } of list) {
    tops.set(id, (parentId === null ? undefined : tops.get(parentId)) ?? id)
  }
  const nearest = [sessionId, ...ancestorsOf(known, sessionId)].find((id) => tops.has(id))
  if (nearest === undefined) return []
  const family = list.filter(({ id }) => tops.get(id) === tops.get(nearest))
  return family.some(({ id }) => id !== sessionId) ? family : []
}

/** The running sessions over `sessionId`, the nearest first. */
export function ancestorsOf(list: readonly HostSession[], sessionId: number): readonly number[] {
  const line: number[] = []
  let next: number | null = sessionId
  for (const { id, parentId } of [...list].reverse()) {
    if (id !== next) continue
    line.push(id)
    next = parentId
  }
  return line.slice(1)
}

interface Page {
  readonly name: string
  readonly params?: object | undefined
}

/**
 * The stack of pages with `sessionId`'s on top. Under it stay only the pages
 * of its ancestors that were opened: a child is put over its parent, takes a
 * sibling's place, and its parent's page is gone back to where there is one.
 */
export function pagesTo<P extends Page>(
  pages: readonly P[],
  hostId: HostId,
  sessionId: number,
  list: readonly HostSession[]
): readonly (P | { name: 'Session'; params: { hostId: HostId; sessionId: number } })[] {
  const stay = new Set([sessionId, ...ancestorsOf(list, sessionId)])
  const kept = pages.filter(({ name, params }) => {
    if (name !== 'Session') return true
    const page = params as { hostId: HostId; sessionId: number }
    return page.hostId === hostId && stay.has(page.sessionId)
  })
  const top = kept.at(-1)
  const there = top?.name === 'Session' && (top.params as { sessionId: number }).sessionId === sessionId
  return there ? kept : [...kept, { name: 'Session', params: { hostId, sessionId } }]
}
