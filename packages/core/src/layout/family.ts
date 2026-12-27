import type { EndedBy, SessionActivity } from '../types'
import { isCrash } from './crash'
import { isReportedState, type ReportedState } from './reported'

/**
 * Sessions that started other sessions, as the Sessions tree and the
 * capsules draw them. Pure and browser-safe, like `panes.ts`, so every rule
 * about where a child is drawn is tested here and not found in a window.
 *
 * A child is a full session the host started for a parent. It is drawn under
 * its parent whatever folder it runs in, it is a capsule of its
 * parent's session, and it never opens a panel by being started.
 */

/** What the family rules read of a session: its row id, whether it runs, and the parent it names. */
export interface FamilyMember {
  id: number
  status: string
  /** The session that started this one, by row id, or absent / null for one a person started. */
  parentId?: number | null
  /** What the parent is called on screen. It outlasts the parent's row. */
  parentName?: string | null
  /** The command line a command child runs; absent for every session that is not one. */
  command?: string | null
  /** The exit code of a session that ended, or absent / null where none was observed. */
  exitCode?: number | null
  /** Whether the host ended it, which a command's state reads (its exit code then says how it was killed). Absent reads false. */
  stopped?: boolean | undefined
  /** Who ended it, where its host says. */
  endedBy?: EndedBy | undefined
  /** Whether the host keeps this stopped child for its parent to resume by name (`kept`). No view reads it. Absent reads false. */
  kept?: boolean
}

/**
 * Whether `session` has a row in the Sessions tree. A session that runs has
 * one, and so does one that was lost (its host died or restarted under it),
 * which stays as the restore offer. One a person started that has exited keeps
 * its row, on screen or not, until the user closes it: its row is the way to
 * what it last showed and to its Resume. One a person ended, from any device,
 * is closed by that. That one, and a child that has exited, a kept child and a
 * command child included, has a row only while its own panel is on screen here
 * (`onScreen`), so an end the user is looking at is seen; once they move away
 * from it, its row goes. It is still in History, and a kept child is still its
 * parent's to resume by name, when it has a row again.
 */
export function inSessionTree(session: FamilyMember, onScreen: ReadonlySet<number>): boolean {
  return session.status !== 'exited' || onScreen.has(session.id) || (!isChild(session) && session.endedBy !== 'person')
}

/** One row of the tree: a session, the children nested under it, and the mark a child shown on its own carries. */
export interface FamilyRow<T extends FamilyMember> {
  session: T
  /** Its children in the order they were given, each with its own. */
  children: FamilyRow<T>[]
  /**
   * The parent's name, for a child drawn at the top level because its parent is
   * not running (it outlived it, or its parent is not listed). Null for every
   * other row.
   */
  parentName: string | null
}

/** Whether a session is one an agent started: it names a parent. */
export function isChild(session: { parentId?: number | null }): boolean {
  return session.parentId !== undefined && session.parentId !== null
}

/** Whether a session is a command a session ran as a child, not an agent: it carries its command line. */
export function isCommandChild(session: { command?: string | null }): boolean {
  return typeof session.command === 'string' && session.command !== ''
}

/** What a command child's glyph says: what its program reports, that it runs, that it exited 0 (or its code was never observed), or that it exited with another code. */
export type CommandState = ReportedState | 'running' | 'ended' | 'failed'

/**
 * The state a command child's glyph is drawn in. While it runs that is what
 * its program reports of itself (`said`, the session's activity or its state),
 * or only that it runs. Once it ended its exit code is all there is, whatever
 * it reported last. A code never observed reads as an agent's would, as ended. A
 * command the host ended (`stopped`) is ended whatever number the system gave
 * its termination: that number says how it was killed, not how it exited.
 */
export function commandState(
  session: {
    status: string
    exitCode?: number | null | undefined
    stopped?: boolean | undefined
  },
  said?: string | null
): CommandState {
  if (session.status === 'running') return isReportedState(said) ? said : 'running'
  return isCrash(session) ? 'failed' : 'ended'
}

/**
 * The commands that failed and are the last their session started: each keeps
 * its capsule after its end. A later command of the same session takes the
 * place, so failed ones never pile up.
 */
export function lastFailedCommands(sessions: readonly FamilyMember[]): Set<number> {
  const latest = new Map<number, FamilyMember>()
  for (const session of sessions) {
    if (!isChild(session) || !isCommandChild(session)) continue
    const before = latest.get(session.parentId as number)
    if (before === undefined || before.id < session.id) latest.set(session.parentId as number, session)
  }
  return new Set(
    [...latest.values()]
      .filter((command) => command.status === 'exited' && commandState(command) === 'failed')
      .map(({ id }) => id)
  )
}

/**
 * What a session the host ended says of who ended it: "Stopped by <parent>"
 * when the session that started it stopped it, "Stopped by Floti" when its
 * parent ended or the host was stopped, and "Stopped" when a person stopped it
 * from any device, or when a host before protocol 2.2 said only that it was
 * stopped. Null for a session whose program exited by itself, and for one
 * nothing says was stopped.
 */
export function stoppedText(session: {
  stopped?: boolean | undefined
  endedBy?: EndedBy | undefined
  parentName?: string | null | undefined
}): string | null {
  switch (session.endedBy) {
    case 'exited':
      return null
    case 'parent':
      return typeof session.parentName === 'string' && session.parentName !== ''
        ? `Stopped by ${session.parentName}`
        : 'Stopped by the session that started it'
    case 'floti':
      return 'Stopped by Floti'
    case 'person':
      return 'Stopped'
    case undefined:
      return session.stopped === true ? 'Stopped' : null
  }
}

/**
 * The tree's rows: each session that has one (`inSessionTree`, with the ids
 * of the sessions whose panels are in front on screen as `onScreen`) nested
 * under its parent by `parentId`, in whatever folder either runs, with the
 * rest at the top level in the order given.
 *
 * A child nests only under a parent that is running and listed. One whose
 * parent has ended is a top-level row marked with the parent's name, because a
 * child ends with its parent unless it was started to outlive it, and the
 * parent's row is no longer there to hold it. A parent link that loops back on
 * itself cannot be drawn as nesting, so each session on the loop is top level.
 */
export function sessionFamilies<T extends FamilyMember>(
  given: readonly T[],
  onScreen: ReadonlySet<number> = new Set()
): FamilyRow<T>[] {
  const sessions = given.filter((session) => inSessionTree(session, onScreen))
  const byId = new Map<number, T>()
  for (const session of sessions) byId.set(session.id, session)

  /** The listed, running session `session` nests under, or null. */
  const holder = (session: T): T | null => {
    if (!isChild(session)) return null
    const parent = byId.get(session.parentId as number)
    return parent !== undefined && parent !== session && parent.status === 'running' ? parent : null
  }

  /** Whether following holders from `session` comes back to it. */
  const loops = (session: T): boolean => {
    const seen = new Set<number>([session.id])
    for (let up = holder(session); up !== null; up = holder(up)) {
      if (up === session) return true
      if (seen.has(up.id)) return false
      seen.add(up.id)
    }
    return false
  }

  const rows = new Map<number, FamilyRow<T>>()
  for (const session of sessions) rows.set(session.id, { session, children: [], parentName: null })

  const top: FamilyRow<T>[] = []
  for (const session of sessions) {
    const row = rows.get(session.id) as FamilyRow<T>
    const parent = loops(session) ? null : holder(session)
    if (parent === null) {
      if (isChild(session)) row.parentName = session.parentName ?? null
      top.push(row)
    } else {
      ;(rows.get(parent.id) as FamilyRow<T>).children.push(row)
    }
  }
  return top
}

/**
 * Which state a dot shows when it stands for several sessions: the one that
 * most wants you. Waiting first, then a reported error, then working, then a
 * failure, then the rest. A folded project and a folded parent both read it.
 */
export const SESSION_URGENCY: readonly UrgentState[] = [
  'waiting',
  'error',
  'busy',
  'failed',
  'running',
  'pending',
  'idle',
  'ended'
]

/**
 * Everything a session's dot can say: what Floti knows of the process, then
 * what the session says of itself. `waiting` needs the user; `pending` has
 * handed back and waits on work of its own (`pendingSessions`).
 */
export type UrgentState = 'running' | 'ended' | 'failed' | 'pending' | Exclude<SessionActivity, 'shell'>

/**
 * The state of a running agent session: what it said last, or `running` for
 * one that says nothing. `pending` is whether `pendingSessions` has it; a
 * session that says a background task of its own runs is so by itself.
 */
export function agentState(activity: SessionActivity | null | undefined, pending = false): UrgentState {
  if (pending || activity === 'shell') return 'pending'
  return activity ?? 'running'
}

/** The most pressing of `states`, or null when none has one. */
export function mostPressingState<S extends UrgentState>(states: Iterable<S | null>): S | null {
  let best: S | null = null
  for (const state of states) {
    if (state === null) continue
    if (best === null || SESSION_URGENCY.indexOf(state) < SESSION_URGENCY.indexOf(best)) best = state
  }
  return best
}

/**
 * The state a folded parent shows beside its own: its most pressing
 * descendant's, so a child that needs you is seen with the family folded.
 * Null when it has no children or none of them has a state.
 */
export function foldedState<T extends FamilyMember, S extends UrgentState>(
  row: FamilyRow<T>,
  stateOf: (session: T) => S | null
): S | null {
  const states: Array<S | null> = []
  const collect = (rows: readonly FamilyRow<T>[]): void => {
    for (const child of rows) {
      states.push(stateOf(child.session))
      collect(child.children)
    }
  }
  collect(row.children)
  return mostPressingState(states)
}

/** Whether a child has ended: it is anything but running. */
export function hasEnded(child: Pick<FamilyMember, 'status'>): boolean {
  return child.status !== 'running'
}

/**
 * Whether session `id` is a child of a session that is running and listed: the
 * Sessions tree nests it under that parent, and it is a child of a family
 * whether or not any panel here holds it.
 */
export function hasRunningParent<T extends FamilyMember>(byId: ReadonlyMap<number, T>, id: number): boolean {
  const session = byId.get(id)
  if (session === undefined || !isChild(session)) return false
  const parent = byId.get(session.parentId as number)
  return parent !== undefined && parent.id !== id && parent.status === 'running'
}
