import {
  arrangementOf,
  closePanel,
  EMPTY_ARRANGEMENT,
  focusedPanel,
  hostOf,
  holdsPanel,
  isSameSession,
  paneId,
  panelIdOf,
  panelsOf,
  renumbered,
  sessionsOf,
  whoseIs,
  withMarks,
  withoutSession,
  withTheirs,
  type Arrangement,
  type PanelRef,
  type ParentOf,
  type SessionRef
} from '@floti/core/types'
import { changeAt, freeId, groupKey, hold, numbering, showHeld, without, type Arrangements, type HeldArrangement } from '../arrangements'

/**
 * What happens as a session comes to stand beside another, and as it leaves.
 * Two that stand for themselves are together only in a group.
 *
 * A session's own arrangement stays as it is while the session is in a group:
 * what it has open comes into each group it is put in, and it is there again
 * once the session is in none (`inStep`).
 */
export interface Kin {
  parentOf: ParentOf
  /** What the last run left of a session's own arrangement. */
  leftOf: (session: SessionRef) => Arrangement | undefined
  /** What the last run left of a group, as it was before its host said what it has now. */
  groupLeftOf?: ((host: string, group: string) => Arrangement | undefined) | undefined
}

const at = (window: Arrangements, key: string): Arrangement => window.all.get(key)?.arrangement ?? EMPTY_ARRANGEMENT

const ownOf = (window: Arrangements, session: SessionRef, { leftOf }: Kin): Arrangement | undefined =>
  window.all.get(paneId(session))?.arrangement ?? leftOf(session)

/** Changes a session's own arrangement, which is held from then on if that changes it. */
function changeOwn(window: Arrangements, session: SessionRef, kin: Kin, op: (own: Arrangement) => Arrangement): Arrangements {
  const own = ownOf(window, session, kin) ?? arrangementOf(session)
  if (op(own) === own) return window
  return changeAt(hold(window, paneId(session), { session, host: hostOf(session), arrangement: own }), paneId(session), op)
}

/** The panels of `was` that are not in `now`, but for those of a session that left with them. */
function closedSince(was: Arrangement, now: Arrangement, { parentOf }: Kin): PanelRef[] {
  const gone = panelsOf(was).filter((ref) => panelIdOf(now, ref) === null)
  return gone.filter((ref) => {
    const whose = whoseIs(was, ref, parentOf)
    return whose === null || (paneId(whose) !== paneId(ref) && holdsPanel(now, paneId(whose)))
  })
}

/** The window with every panel that the sessions of this group have of their own in it: what is missing comes minimized. */
export function withMembersOwn(window: Arrangements, key: string, kin: Kin): Arrangements {
  const held = window.all.get(key)
  if (held?.group === undefined) return window
  const arrangement = sessionsOf(held.arrangement, kin.parentOf).reduce((all, session) => {
    const own = ownOf(window, session, kin)
    return own === undefined ? all : withTheirs(all, own, session, { parentOf: kin.parentOf, isOwn: true })
  }, held.arrangement)
  return arrangement === held.arrangement ? window : { ...window, all: new Map(window.all).set(key, { ...held, arrangement }) }
}

/** What is left of a session coming beside another, once either of them is gone from there. */
function stillComing(held: HeldArrangement, { parentOf }: Kin): HeldArrangement {
  const { coming, arrangement } = held
  if (coming === undefined) return held
  const sessions = sessionsOf(arrangement, parentOf).map(paneId)
  const isThere = sessions.some((id) => coming.came.includes(id))
  if (isThere && sessions.length > 1) return held
  // What came with one goes with it. Where that one stays and the other went, it is all left.
  return { ...held, coming: undefined, arrangement: isThere ? arrangement : coming.came.reduce(closePanel, arrangement) }
}

/**
 * `now`, which one change made of `was`, with its groups in step with what
 * their sessions have of their own, whatever the change was: what is closed in
 * a group, here or on another device, is closed in the session's own too, and
 * what a session has that the group does not comes into it.
 */
export function inStep(was: Arrangements, now: Arrangements, kin: Kin): Arrangements {
  let next = now
  for (const [key, held] of now.all) {
    const before = was.all.get(key)
    if (held === before && (now.shown !== key || was.shown === key)) continue
    if (held.group === undefined) {
      const still = stillComing(held, kin)
      if (still !== held) next = { ...next, all: new Map(next.all).set(key, still) }
      continue
    }
    const had = before?.arrangement ?? kin.groupLeftOf?.(held.host, held.group)
    const closed = had === undefined || had === held.arrangement ? [] : closedSince(had, held.arrangement, kin)
    if (closed.length > 0) {
      for (const session of sessionsOf(held.arrangement, kin.parentOf)) {
        next = changeOwn(next, session, kin, (own) => closed.reduce((rest, ref) => closePanel(rest, panelIdOf(rest, ref) ?? ''), own))
      }
    }
    next = withMembersOwn(next, key, kin)
  }
  return next
}

/** The window with `held` under `to` in the place of what was under `from`, on show if that was. */
function inPlaceOf(window: Arrangements, from: string, to: string, held: HeldArrangement): Arrangements {
  const all = new Map(window.all)
  all.delete(from)
  all.set(to, held)
  const recent = window.recent.filter((key) => key !== to).map((key) => (key === from ? to : key))
  return { ...window, all, recent, shown: window.shown === from ? to : window.shown }
}

/**
 * `now`, in which `session` was put in the arrangement with this key, which it
 * was not in in `was`: what it has open of its own comes too, minimized. Beside
 * another session with no group it notes what came, for the group to be made
 * (`useTogether`). A child comes as a panel like any other.
 */
export function broughtIn(was: Arrangements, now: Arrangements, key: string, session: SessionRef, kin: Kin, names: boolean): Arrangements {
  const id = paneId(session)
  const held = now.all.get(key)
  if (held === undefined || kin.parentOf(session) != null || holdsPanel(at(was, key), id) || !holdsPanel(held.arrangement, id)) return now
  const own = ownOf(now, session, kin)
  const alone = withMarks(held.arrangement, id, { maker: null })
  const arrangement = own === undefined ? alone : withTheirs(alone, own, session, { parentOf: kin.parentOf, isOwn: true })
  const isWithoutGroup = held.group === undefined && sessionsOf(arrangement, kin.parentOf).length > 1
  const came = panelsOf(arrangement).map(paneId).filter((each) => !holdsPanel(at(was, key), each))
  const coming = isWithoutGroup ? { came: [...(held.coming?.came ?? []), ...came], names: names || held.coming?.names === true } : undefined
  return { ...now, all: new Map(now.all).set(key, { ...held, arrangement, coming }) }
}

/** What an arrangement is without the sessions that are not its own, and what is theirs. */
const alone = ({ session, arrangement, coming }: HeldArrangement, { parentOf }: Kin): Arrangement =>
  sessionsOf(arrangement, parentOf)
    .filter((each) => !isSameSession(each, session))
    .reduce((rest, each) => withoutSession(rest, each, parentOf), coming?.came.reduce(closePanel, arrangement) ?? arrangement)

/**
 * The arrangement with this key as that of a group its host has made, and on
 * show if it was. Its panels keep their numbers, so none is drawn anew. The
 * session it was of has its own again. A group this device has an arrangement
 * of already keeps that, with what else was here minimized in it.
 */
export function groupMade(window: Arrangements, key: string, group: string, kin: Kin, kept?: Arrangement): Arrangements {
  const from = window.all.get(key)
  if (from === undefined || from.group !== undefined) return window
  const { session, host, arrangement } = from
  const to = groupKey(host, group)
  const there = window.all.get(to)?.arrangement ?? kept
  const isNew = there === undefined || panelsOf(there).length === 0
  const made = isNew
    ? { ...arrangement, marks: Object.fromEntries(Object.entries(arrangement.marks).map(([id, marks]) => [id, { ...marks, listed: false }])) }
    : sessionsOf(arrangement, kin.parentOf).reduce(
        (all, each) => withTheirs(all, arrangement, each, { parentOf: kin.parentOf, isOwn: true }),
        window.all.has(to) ? there : renumbered(there, freeId(window.all))
      )
  const next = inPlaceOf(window, key, to, { session: null, host, group, arrangement: made })
  const own = alone(from, kin)
  if (panelsOf(own).length === 0) return next
  // It was used as lately as the group, which is what it comes in place of.
  const recent = next.recent.flatMap((each) => (each === to ? [to, key] : [each]))
  return { ...hold(next, key, { session, host, arrangement: own }), recent }
}

/**
 * The arrangement with this key without what came into it with a session, where
 * its host made no group of these sessions. What was done there since stays.
 * Where one of them is gone, the host was not asked about those there now.
 */
export function cameApart(window: Arrangements, key: string, asked: readonly SessionRef[]): Arrangements {
  const held = window.all.get(key)
  if (held?.coming === undefined || !asked.every((each) => holdsPanel(held.arrangement, paneId(each)))) return window
  const arrangement = held.coming.came.reduce(closePanel, held.arrangement)
  return { ...window, all: new Map(window.all).set(key, { ...held, arrangement, coming: undefined }) }
}

export interface Leaving {
  /** The group goes too if one session is left in it, and that one has as its own what stood there. */
  goes: boolean
  /** The session was closed: what was opened for it stays, as there is nothing for it to go back to. */
  closed?: boolean
}

/**
 * A session out of the group with this key. What is of it goes back to its own
 * arrangement, minimized but for what that has already.
 */
export function takenOut(window: Arrangements, key: string, session: SessionRef, kin: Kin, { goes, closed = false }: Leaving): Arrangements {
  const held = window.all.get(key)
  if (held === undefined || (!closed && !holdsPanel(held.arrangement, paneId(session)))) return window
  const { arrangement, host } = held
  const back = closed ? window : changeOwn(window, session, kin, (own) => withTheirs(own, arrangement, session, kin))
  const rest = closed ? closePanel(arrangement, paneId(session)) : withoutSession(arrangement, session, kin.parentOf)
  const left = changeAt(back, key, () => rest)
  const stay = sessionsOf(rest, kin.parentOf)
  const [last] = stay
  if (!goes || stay.length > 1) return left
  if (last === undefined) return without(left, key)
  const own = ownOf(left, last, kin)
  const all = own === undefined ? rest : withTheirs(rest, own, last, { parentOf: kin.parentOf, isOwn: true })
  return inPlaceOf(left, key, paneId(last), { session: last, host, arrangement: all })
}

/** Gives each session of a group that is gone what was opened for it there, or these that another device took out of it. */
export const givenBack = (window: Arrangements, group: Arrangement, kin: Kin, sessions = sessionsOf(group, kin.parentOf)): Arrangements =>
  sessions.reduce((all, session) => changeOwn(all, session, kin, (own) => withTheirs(own, group, session, kin)), window)

/** The window without the group with this key, each session with its own again. In place of one on show comes the session that was in focus. */
export function dissolved(window: Arrangements, key: string, kin: Kin): Arrangements {
  const held = window.all.get(key)
  if (held === undefined) return window
  const { arrangement } = held
  const focused = focusedPanel(arrangement)
  const session = (focused && whoseIs(arrangement, focused, kin.parentOf)) ?? sessionsOf(arrangement, kin.parentOf)[0]
  const next = without(givenBack(window, arrangement, kin), key)
  if (window.shown !== key || session === undefined) return next
  const own = { session, host: hostOf(session), arrangement: ownOf(next, session, kin) ?? arrangementOf(session) }
  return { ...showHeld(hold(next, paneId(session), own), paneId(session)), page: window.page }
}

/** The arrangements with these keys as they were in `was`, where the host refused what changed them. */
export function takenBack(window: Arrangements, was: Arrangements, keys: readonly string[]): Arrangements {
  const all = new Map(window.all)
  for (const key of keys) {
    const held = was.all.get(key)
    if (held === undefined) all.delete(key)
    else all.set(key, { ...held, arrangement: numbering(held.arrangement, freeId(window.all)) })
  }
  const isMoved = window.shown !== null && keys.includes(window.shown) && was.shown !== null
  const shown = isMoved ? was.shown : window.shown
  const recent = [...window.recent, ...keys].filter((key, index, each) => all.has(key) && each.indexOf(key) === index)
  return { ...window, all, shown, recent: shown === null ? recent : [shown, ...recent.filter((key) => key !== shown)] }
}
