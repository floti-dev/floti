import { commandState, isChild, isCommandChild, type FamilyMember, type UrgentState } from './family'

/**
 * What these rules read of a session, on top of what the family rules read. A
 * command child (`command` is its line) has a glyph, not a dot.
 */
export interface ChildMember extends FamilyMember {
  /** Whether it was started to keep running when its parent ends. Absent reads as false. */
  outlive?: boolean | undefined
}

/** The mark a child wears: a state dot, or a terminal glyph for a command. */
export interface ChildMark {
  glyph: 'dot' | 'command'
  /** The state the dot or glyph is toned by, or null when it has none. */
  state: UrgentState | null
}

/**
 * A command's glyph is toned by `commandState`: what its program reports, which
 * `state` has, or that it runs, and once it ended its exit alone.
 */
export function childMark(child: ChildMember, state: UrgentState | null): ChildMark {
  if (!isCommandChild(child)) return { glyph: 'dot', state }
  return {
    glyph: 'command',
    state: commandState(child, state)
  }
}

/**
 * What ending a parent does to the sessions it started.
 *
 * `ends` is every running descendant that ends with it: its children that were
 * not started to outlive it, and their children by the same rule. `outlives`
 * is each running descendant started to outlive its parent, reached through the
 * sessions that end; what such a child started goes on with it.
 */
export interface CloseParentPlan<T> {
  ends: Array<{ child: T; mark: ChildMark }>
  outlives: Array<{ child: T; mark: ChildMark }>
}

/**
 * What ending running parent `parent` ends and leaves running, in
 * the order the sessions are listed.
 */
export function closeParentPlan<T extends ChildMember>(
  sessions: readonly T[],
  parent: number,
  stateOf: (session: T) => UrgentState | null
): CloseParentPlan<T> {
  const byParent = new Map<number, T[]>()
  for (const session of sessions) {
    if (!isChild(session) || session.status !== 'running') continue
    const siblings = byParent.get(session.parentId as number)
    if (siblings === undefined) byParent.set(session.parentId as number, [session])
    else siblings.push(session)
  }

  const ends: T[] = []
  const outlives: T[] = []
  const seen = new Set<number>([parent])
  const walk = (id: number): void => {
    for (const child of byParent.get(id) ?? []) {
      if (seen.has(child.id)) continue
      seen.add(child.id)
      if (child.outlive === true) {
        outlives.push(child)
        continue
      }
      ends.push(child)
      walk(child.id)
    }
  }
  walk(parent)

  const listed = new Map(sessions.map((session, index) => [session.id, index]))
  const inOrder = (items: readonly T[]): Array<{ child: T; mark: ChildMark }> =>
    [...items]
      .sort((a, b) => (listed.get(a.id) ?? 0) - (listed.get(b.id) ?? 0))
      .map((child) => ({ child, mark: childMark(child, stateOf(child)) }))
  return { ends: inOrder(ends), outlives: inOrder(outlives) }
}

/**
 * The question's button: `End session` when only the session itself
 * ends, and `End 4 sessions` when it and three others do. `ending` is how many
 * sessions end with it.
 */
export function closeParentButton(ending: number): string {
  const total = 1 + Math.max(0, Math.floor(ending))
  return total === 1 ? 'End session' : `End ${total} sessions`
}
