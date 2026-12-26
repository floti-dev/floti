/**
 * Which sessions wait on work of their own. Their turn is over, and something
 * they started still runs, so they go on by themselves; an idle one is done.
 * In code such a session is `pending`, because `waiting` is one that needs the
 * user; on screen it says Waiting. The phone takes this file by its path, so
 * it imports nothing.
 */

/** What the rule reads of a session, as the host lists it. */
export interface PendingMember {
  id: number
  status: string
  /** The session that started it, or absent / null for one a person started. */
  parentId?: number | null | undefined
  /** The command line of a command a session started; absent / null for an agent. */
  command?: string | null | undefined
}

/**
 * The ids of the `sessions` of one host that are pending: they have handed
 * back, and their agent says a background task runs, or a command or session
 * they started, at any depth, runs, works, is pending itself or needs the
 * user. `activityOf` is what a session's agent last said it is doing.
 *
 * Only running sessions count, and a line of parents ends at one that ended.
 * Each session is climbed through once, which also ends a line that loops.
 */
export function pendingSessions(
  sessions: readonly PendingMember[],
  activityOf: (id: number) => string | null | undefined
): ReadonlySet<number> {
  const running = new Map<number, PendingMember>()
  for (const session of sessions) if (session.status === 'running') running.set(session.id, session)

  const pending = new Set<number>()
  /** Those with something under them that still goes on. */
  const over = new Set<number>()
  for (const session of running.values()) {
    const activity = session.command ? null : activityOf(session.id)
    if (activity === 'shell') pending.add(session.id)
    const goesOn = Boolean(session.command) || activity === 'busy' || activity === 'shell' || activity === 'waiting'
    let parent = goesOn ? running.get(session.parentId ?? NaN) : undefined
    while (parent !== undefined && !over.has(parent.id)) {
      over.add(parent.id)
      parent = running.get(parent.parentId ?? NaN)
    }
  }
  for (const id of over) if (!running.get(id)?.command && activityOf(id) === 'idle') pending.add(id)
  return pending
}
