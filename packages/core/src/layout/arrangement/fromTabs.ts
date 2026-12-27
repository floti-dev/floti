import {
  activeRef,
  focusedGroup,
  fromSaved,
  hostOf,
  paneId,
  paneRects,
  type PaneEdge,
  type PaneGroup,
  type PaneLayout,
  type PaneRect,
  type PaneRef,
  type SavedPaneLayout,
  type SessionRef
} from '../panes'
import { arrangementOf, isPage, PLAIN_MARKS, settled, type Arrangement, type PanelRef } from './model'
import { focusPanel, placePanel } from './rules'

/** What the group of tabs that had no session is called. */
export const OPEN_BEFORE = 'Open before'

/** One arrangement a window of tabs became. */
export interface BroughtOver {
  /** The session it belongs to, or null for a group (`OPEN_BEFORE`). */
  session: SessionRef | null
  /** `ownerOf` the session, or `OPEN_BEFORE_OWNER`. */
  owner: string
  host: string
  arrangement: Arrangement
}

export interface TabsBroughtOver {
  arrangements: BroughtOver[]
  /** The place in `arrangements` of the one holding what was in front, or null when that was a page or nothing. */
  shown: number | null
  /** The tabs that belong to no session, which are pages over an arrangement, in reading order. */
  pages: PaneRef[]
  /** The one of `pages` that was in front of the focused pane, or null. */
  pageShown: PaneRef | null
}

/** Who owns the group of tabs that had no session, on each host, until it is opened: from then on `LOOSE_OWNER` does. */
export const OPEN_BEFORE_OWNER = 'open-before'

/** Who owns what is open on a host with no session. */
export const LOOSE_OWNER = 'loose'

/** What the owner of a group's arrangement begins with, before the group's id. */
export const GROUP_OWNER_PREFIX = 'group:'

/** This many stand beside the first of an arrangement, and the rest are set aside. */
const BESIDE = 2

/** What the caller knows of a window of tabs. */
export interface TabFacts {
  /**
   * A session's owner, or null for a session that is not to have an
   * arrangement: its tab goes, and what stood beside it joins another. Two
   * tabs with one owner are one arrangement.
   */
  ownerOf: (session: SessionRef) => string | null
  /**
   * How much `ref` is this session's by itself, the most of all sessions
   * having it: an artifact it made, a file in its folder, the innermost folder
   * before any round it. 0 for not at all.
   */
  claimOf?: ((ref: PanelRef, session: SessionRef) => number) | undefined
}

/** What a window has of its own: it goes to a session on any host. Anything else is on one, and is of no other's session. */
const OF_WINDOW: ReadonlySet<PanelRef['kind']> = new Set(['browser', 'artifacts', 'plugin', 'plugin-pages', 'settings'])

/** A tab on its way into an arrangement. */
interface Joined {
  ref: PanelRef
  maker: SessionRef | null
  /** How long ago it was seen, the least first: the one with the keyboard, a session, those in front of their pane, then by the way from that in the strip. */
  far: number
  /** For a session that stood beside this one, the side it stood on. */
  edge?: PaneEdge
}

/**
 * A saved window of tabs as arrangements.
 *
 * Each session's tab becomes its arrangement. Every other tab that is a panel
 * joins the session it is of, else the one in front of its pane, else the
 * nearest one: in its own strip first, then in the nearest pane. What is on a
 * host goes only to a session there. With no such session in the window they
 * become a group for each host, as a group belongs to one computer. Those seen last get a place, and the rest are set aside.
 *
 * Sessions of one host that were in front of panes side by side stand beside
 * the first of them, as when one is dragged there, each with what is its own.
 */
export function arrangementsFromTabs(saved: SavedPaneLayout | null, { ownerOf, claimOf = () => 0 }: TabFacts): TabsBroughtOver {
  const layout = fromSaved(saved)
  const owners = new Map<string, string>()
  for (const ref of layout.groups.flatMap((group) => group.tabs)) {
    const owner = ref.kind === 'session' ? ownerOf(ref) : null
    if (owner !== null) owners.set(paneId(ref), owner)
  }
  const owns = (session: SessionRef): boolean => owners.has(paneId(session))
  const owned = layout.groups.flatMap((group) => group.tabs).filter((ref): ref is SessionRef => ref.kind === 'session' && owns(ref))

  /** What each owner on each host gets, by both: an owner is only its host's. */
  const taken = new Map<string, { session: SessionRef | null; owner: string; host: string; joined: Joined[] }>()
  const key = (host: string, owner: string): string => JSON.stringify([host, owner])
  const keyOf = (session: SessionRef): string => key(hostOf(session), owners.get(paneId(session))!)
  for (const ref of layout.groups.flatMap((group) => group.tabs)) {
    if (ref.kind !== 'session' || !owns(ref) || taken.has(keyOf(ref))) continue
    taken.set(keyOf(ref), { session: ref, owner: owners.get(paneId(ref))!, host: hostOf(ref), joined: [] })
  }

  const front = activeRef(focusedGroup(layout))
  const pages: PaneRef[] = []
  let shown: string | null = null
  for (const group of layout.groups) {
    const active = group.tabs.findIndex((ref) => paneId(ref) === group.activeId)
    for (const [at, ref] of group.tabs.entries()) {
      if (ref.kind === 'session') {
        if (ref === front && owns(ref)) shown = keyOf(ref)
        continue
      }
      if (isPage(ref)) {
        pages.push(ref)
        continue
      }
      const mayHave = (tab: SessionRef): boolean => owns(tab) && (OF_WINDOW.has(ref.kind) || hostOf(tab) === hostOf(ref))
      const most = Math.max(0, ...owned.filter(mayHave).map((tab) => claimOf(ref, tab)))
      const isIts = (tab: SessionRef): boolean => mayHave(tab) && claimOf(ref, tab) === most
      const session = sessionFor(layout, group, at, isIts)
      const into = session === null ? key(hostOf(ref), OPEN_BEFORE_OWNER) : keyOf(session)
      if (!taken.has(into)) taken.set(into, { session: null, owner: OPEN_BEFORE_OWNER, host: hostOf(ref), joined: [] })
      const maker = taken.get(into)!.session
      taken.get(into)!.joined.push({ ref, maker, far: ref === front ? -2 : 1 + Math.abs(at - active) })
      if (ref === front) shown = into
    }
  }

  const rects = paneRects(layout)
  const guests = new Map<string, Joined[]>()
  const first = new Map<string, { key: string; at: PaneRect }>()
  for (const group of layout.groups) {
    const ref = activeRef(group)
    if (ref?.kind !== 'session' || !owns(ref)) continue
    const at = rects.get(group.id)!
    const beside = first.get(hostOf(ref))
    if (beside === undefined) {
      first.set(hostOf(ref), { key: keyOf(ref), at })
      continue
    }
    const its = taken.get(keyOf(ref))!
    if (beside.key === keyOf(ref) || guests.get(beside.key)?.some((each) => each.maker === null && paneId(each.ref) === paneId(its.session!))) continue
    const edge = at.x >= beside.at.x + beside.at.width - 1e-6 ? 'right' : 'bottom'
    guests.set(beside.key, [
      ...(guests.get(beside.key) ?? []),
      { ref: its.session!, maker: null, far: -1, edge },
      ...its.joined
    ])
    if (shown === keyOf(ref)) shown = beside.key
  }

  const keys = [...taken.keys()]
  return {
    arrangements: [...taken.values()].map(({ session, owner, host, joined }, at) => {
      const arrangement = sideBySide(session, [...(guests.get(keys[at]!) ?? []), ...joined])
      return {
        session,
        owner,
        host,
        arrangement: front !== null && keys[at] === shown ? focusPanel(arrangement, paneId(front)) : arrangement
      }
    }),
    shown: shown === null ? null : keys.indexOf(shown),
    pages,
    pageShown: front !== null && isPage(front) ? front : null
  }
}

/** The session the tab at `at` in `group` joins, or null when no session of the window `owns` anything. */
function sessionFor(
  layout: PaneLayout,
  group: PaneGroup,
  at: number,
  owns: (session: SessionRef) => boolean
): SessionRef | null {
  const inStrip = nearestInStrip(group, at, owns)
  if (inStrip !== null) return inStrip
  const rects = paneRects(layout)
  const mine = rects.get(group.id)!
  const middle = ({ x, y, width, height }: typeof mine): [number, number] => [x + width / 2, y + height / 2]
  const [x, y] = middle(mine)
  let nearest: { session: SessionRef; far: number } | null = null
  for (const other of layout.groups) {
    if (other === group) continue
    const front = other.tabs.findIndex((ref) => paneId(ref) === other.activeId)
    const session = nearestInStrip(other, front, owns)
    if (session === null) continue
    const [otherX, otherY] = middle(rects.get(other.id)!)
    const far = Math.hypot(otherX - x, otherY - y)
    if (nearest === null || far < nearest.far - 1e-6) nearest = { session, far }
  }
  return nearest?.session ?? null
}

/** The session in front of the pane, else the one nearest to place `at` in its strip, the one before it on a tie. */
function nearestInStrip(group: PaneGroup, at: number, owns: (session: SessionRef) => boolean): SessionRef | null {
  const sessions = group.tabs.flatMap((ref, index) => (ref.kind === 'session' && owns(ref) ? [{ ref, index }] : []))
  const front = sessions.find(({ ref }) => paneId(ref) === group.activeId)
  if (front !== undefined) return front.ref
  return sessions.sort((a, b) => Math.abs(a.index - at) - Math.abs(b.index - at) || a.index - b.index)[0]?.ref ?? null
}

/**
 * The session with those seen last beside it, and the rest set aside. With no
 * session the one seen last is the first. None stands in the reused spot:
 * every one of them was a tab the person had open.
 */
function sideBySide(session: SessionRef | null, joined: readonly Joined[]): Arrangement {
  const last = [...joined].sort((a, b) => a.far - b.far)
  const placed = new Set(last.slice(0, BESIDE + (session === null ? 1 : 0)))
  const standing = joined.filter((each) => placed.has(each))
  const start = session ?? standing.shift()!.ref
  let arrangement = arrangementOf(start)
  let beside: string | null = null
  for (const { ref, edge } of standing) {
    const id: string = paneId(ref)
    arrangement =
      edge === undefined && beside !== null
        ? placePanel(arrangement, ref, beside, 'bottom')
        : placePanel(arrangement, ref, edge === undefined ? paneId(start) : null, edge ?? 'right')
    if (edge === undefined) beside = id
  }
  const marks = Object.fromEntries(
    joined.map(({ ref, maker, edge }) => [paneId(ref), { ...PLAIN_MARKS, maker, placed: edge !== undefined }])
  )
  const aside = last.filter((each) => !placed.has(each)).map(({ ref }) => ref)
  return focusPanel(settled({ ...arrangement, aside, marks }), paneId(start))
}
