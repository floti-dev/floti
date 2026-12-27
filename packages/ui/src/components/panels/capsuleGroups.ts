import { foldedState, SESSION_URGENCY, type FamilyMember, type FamilyRow, type UrgentState } from '@floti/core/types'
import type { Capsule, PageCapsule, PanelCapsule } from './types'

/** The capsules of the session at `row` in the session tree: its children, each with the state of what it started. */
export function capsulesOf<T extends FamilyMember>(
  row: FamilyRow<T>,
  describe: (child: T) => Omit<Capsule, 'id' | 'below'>,
  stateOf: (session: T) => UrgentState | null
): Capsule[] {
  return row.children.map((child) => ({ ...describe(child.session), id: child.session.id, below: foldedState(child, stateOf) }))
}

export interface CapsuleGroups {
  /** Each on a row of its own, the most pressing first. */
  rows: Capsule[]
  /** Those with a panel on show, which the heading names. One that needs the user is among `rows` too. */
  open: Capsule[]
  /** Those that are done, folded into one row. */
  finished: Capsule[]
}

export const needsYou = (capsule: Capsule): boolean => capsule.state === 'waiting' || capsule.below === 'waiting'

/** The place in the order of urgency. A lost one stands with those in error, and one the window cannot tell comes last. */
function urgency(capsule: Capsule): number {
  if (needsYou(capsule)) return SESSION_URGENCY.indexOf('waiting')
  if (capsule.state === null) return SESSION_URGENCY.length
  return SESSION_URGENCY.indexOf(capsule.state === 'lost' ? 'error' : capsule.state)
}

const isFinished = (capsule: Capsule): boolean => (capsule.state === 'idle' || capsule.state === 'ended') && !needsYou(capsule)

/** Where each capsule stands. One that is done has its own row while it is the only one: folding it would save nothing. */
export function groupCapsules(capsules: readonly Capsule[]): CapsuleGroups {
  const open = capsules.filter((each) => each.open)
  const closed = capsules.filter((each) => !each.open || needsYou(each))
  const done = closed.filter(isFinished)
  const finished = done.length > 1 ? done : []
  return {
    rows: closed.filter((each) => !finished.includes(each)).sort((a, b) => urgency(a) - urgency(b)),
    open,
    finished
  }
}

export const counted = (count: number, what: string): string => `${String(count)} ${what}${count === 1 ? '' : 's'}`

/** How many there are: "3 child sessions, 1 command, 1 web page, 2 panels". */
export function capsuleCount(capsules: readonly Capsule[], pages: readonly PageCapsule[] = [], panels: readonly PanelCapsule[] = []): string {
  const sessions = capsules.filter((each) => each.backend !== null).length
  const commands = capsules.length - sessions
  return [
    sessions > 0 && counted(sessions, 'child session'),
    commands > 0 && counted(commands, 'command'),
    pages.length > 0 && counted(pages.length, 'web page'),
    panels.length > 0 && counted(panels.length, 'panel')
  ]
    .filter(Boolean)
    .join(', ')
}
