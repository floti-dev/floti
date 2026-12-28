import { paneId, type SessionRef } from '../panes'
import { isSameSession, marksOf, panelIdOf, panelsOf, settled, standingPanels, tabsOf, type Arrangement, type PanelMarks, type PanelRef, type TabsBehind } from './model'
import { closePanel } from './rules'

/** The session that started another, null for one that stands for itself, and undefined where the window does not have it. */
export type ParentOf = (session: SessionRef) => SessionRef | null | undefined

/**
 * The session a panel is of: a session that stands for itself is its own, and
 * a child, or what it opened, is of the one at the top of its line. Null for a
 * panel of no session.
 *
 * Who opened a session says nothing of one the window has: a person may open
 * any session from any panel. Of one a crash took, only its panel says it.
 */
export function whoseIs(arrangement: Arrangement, ref: PanelRef, parentOf: ParentOf): SessionRef | null {
  const seen = new Set<string>()
  let at = ref
  for (;;) {
    const id = paneId(at)
    const parent = at.kind === 'session' ? parentOf(at) : undefined
    const above = parent === undefined ? marksOf(arrangement, id).maker : parent
    if (above === null || seen.has(id)) return at.kind === 'session' ? at : null
    seen.add(id)
    at = above
  }
}

/** The sessions of an arrangement that stand for themselves, and not as another's child. */
export const sessionsOf = (arrangement: Arrangement, parentOf: ParentOf): SessionRef[] =>
  panelsOf(arrangement).filter((ref): ref is SessionRef => ref.kind === 'session' && isSameSession(whoseIs(arrangement, ref, parentOf), ref))

export interface Theirs {
  parentOf: ParentOf
  /** Whether what is of no session comes too: `from` is the session's own arrangement. */
  isOwn?: boolean
}

/**
 * `arrangement` with what `session` has in `from`, minimized, each with its
 * tabs. What is in a window of its own stays in that, and what is there
 * already stays where it stands. `from` is not changed: `withoutSession` is
 * what takes them out.
 */
export function withTheirs(arrangement: Arrangement, from: Arrangement, session: SessionRef, { parentOf, isOwn = false }: Theirs): Arrangement {
  const comes = (ref: PanelRef): boolean => {
    if (paneId(ref) === paneId(session) || panelIdOf(arrangement, ref) !== null) return false
    const whose = whoseIs(from, ref, parentOf)
    return whose === null ? isOwn : isSameSession(whose, session)
  }
  const tabs: Record<string, TabsBehind> = {}
  const marks: Record<string, PanelMarks> = {}
  /** What comes of a panel and its tabs: the one that is in front, or the first where that stays. */
  const taken = (front: PanelRef): PanelRef[] => {
    const all = tabsOf(from, paneId(front)).filter(comes)
    const now = all.find((ref) => paneId(ref) === paneId(front)) ?? all[0]
    if (now === undefined) return []
    const at = all.indexOf(now)
    if (all.length > 1) tabs[paneId(now)] = { before: all.slice(0, at), after: all.slice(at + 1) }
    for (const ref of all) {
      const mark = marksOf(from, paneId(ref))
      marks[paneId(ref)] = { ...mark, maker: mark.maker ?? (ref.kind === 'session' ? null : session), spot: false, placed: false, listed: false }
    }
    return [now]
  }
  const out = new Set(from.floating.map(({ ref }) => ref))
  const aside = [...standingPanels(from).filter((ref) => !out.has(ref)), ...from.aside].flatMap(taken)
  const floating = from.floating.flatMap(({ ref, window }) => taken(ref).map((now) => ({ ref: now, window, home: null })))
  if (aside.length + floating.length === 0) return arrangement
  return settled({
    ...arrangement,
    aside: [...aside, ...arrangement.aside],
    floating: [...arrangement.floating, ...floating],
    tabs: { ...arrangement.tabs, ...tabs },
    marks: { ...arrangement.marks, ...marks }
  })
}

/** The arrangement without a session and what is of it. */
export const withoutSession = (arrangement: Arrangement, session: SessionRef, parentOf: ParentOf): Arrangement =>
  panelsOf(arrangement)
    .filter((ref) => isSameSession(whoseIs(arrangement, ref, parentOf), session))
    .map(paneId)
    .reduce(closePanel, arrangement)
