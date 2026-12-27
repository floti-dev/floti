import {
  commandState,
  isCommandChild,
  isReportedState,
  reportedWord,
  sessionFamilies,
  type FamilyMember,
  type FamilyRow,
  PLAIN_BACKEND
} from '@floti/core/types'
import type { TreeSession } from '@floti/ui'

/**
 * What a command child's row says of itself, or null for a session that is not
 * one: the state its program reports (`state`, with how far it is), or that it
 * runs, and once it ended its exit code alone. Its word is `commandWord`'s.
 */
export function commandRow(
  session: {
    status: string
    exitCode?: number | null
    stopped?: boolean
    command?: string | null
  },
  state: TreeSession['state'],
  progress?: number | null
): Pick<TreeSession, 'state' | 'command' | 'note'> | null {
  if (!isCommandChild(session)) return null
  return { state: commandState(session, state), command: true, note: commandWord(session, state, progress) }
}

/**
 * What a session's row in the Sessions tree adds for the backend that runs
 * it, given the state its row paints. A plain tab, a command line run as a
 * session of its own on the plain backend, has no status of an agent's:
 * while its program reports nothing (OSC 7501) it wears the terminal glyph
 * and says it is a plain tab, and while it reports, it is named as one beside
 * what it reports, with the generic agent mark. Any other backend's brand
 * mark leads the row, by its id.
 */
export function backendRow(
  session: {
    status: string
    exitCode?: number | null
    stopped?: boolean
    command?: string | null
    backend?: string
  },
  state: TreeSession['state']
): Partial<Pick<TreeSession, 'plain' | 'note' | 'backend'>> | null {
  const backend = session.backend
  if (backend === undefined || isCommandChild(session)) return null
  if (backend === PLAIN_BACKEND) {
    if (state !== null && state !== 'running' && state !== 'ended' && state !== 'failed') {
      return { backend }
    }
    return { plain: true, note: state === 'running' ? 'plain tab' : commandWord(session) }
  }
  return { backend }
}

/**
 * The word for a command child's state: what its program reports (`working
 * 40%`) or `running`, then `exited <code>`, `stopped` where the host ended it, or `ended` where its code was never seen.
 * The row's note, the row's accessible label and the glyph's hover text in the
 * family view all say this.
 */
export function commandWord(
  session: {
    status: string
    exitCode?: number | null | undefined
    stopped?: boolean | undefined
  },
  said?: string | null,
  progress?: number | null
): string {
  const state = commandState(session, said)
  if (isReportedState(state)) return reportedWord(state, progress)
  if (state === 'running') return 'running'
  if (session.stopped === true) return 'stopped'
  const code = session.exitCode ?? null
  return code === null ? 'ended' : `exited ${String(code)}`
}

/** A session the Sessions tree lists in a folder's own list, and the row it draws. */
export interface TreeEntry<T> {
  session: T
  /** Its row, with the rows of the sessions it started nested under it. */
  row: TreeSession
}

/**
 * The Sessions tree's rows for `sessions`: each child's row nested under its
 * parent's, in whatever folder either runs, and one entry for every other
 * session - the ones the caller lists under the folder each runs in. A session
 * that has exited has a row only while its tab is in front on screen here
 * (`onScreen`, by row id; `inSessionTree`).
 *
 * A child whose parent has ended (or is not listed) is such an entry too, and
 * its row names the parent, because the row that held it is no longer there.
 * `rowOf` draws one session's own row; the nesting is added here, so the
 * folder a child runs in decides nothing about where it is drawn.
 */
export function treeEntries<T extends FamilyMember>(
  sessions: readonly T[],
  rowOf: (session: T) => TreeSession,
  onScreen: ReadonlySet<number> = new Set()
): TreeEntry<T>[] {
  const build = (family: FamilyRow<T>): TreeSession => {
    const nested = family.children.map(build)
    return {
      ...rowOf(family.session),
      ...(nested.length > 0 ? { nested } : {}),
      ...(family.parentName !== null ? { parentName: family.parentName } : {})
    }
  }
  return sessionFamilies(sessions, onScreen).map((family) => ({ session: family.session, row: build(family) }))
}

