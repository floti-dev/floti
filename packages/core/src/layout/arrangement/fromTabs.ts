import {
  activeRef,
  EMPTY_LAYOUT,
  focusedGroup,
  fromSaved,
  hostOf,
  paneId,
  paneRects,
  reconcile,
  type PaneGroup,
  type PaneLayout,
  type PaneNode,
  type PaneRef,
  type SavedPaneLayout,
  type SessionRef
} from '../panes'
import { EMPTY_ARRANGEMENT, isPage, PLAIN_MARKS, settled, type Arrangement, type PanelRef } from './model'
import { focusPanel } from './rules'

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

/** Who owns the group of tabs that had no session, on each host, until the host has a group for it. */
export const OPEN_BEFORE_OWNER = 'open-before'

/** What the owner of a group's arrangement begins with, before the group's id. */
export const GROUP_OWNER_PREFIX = 'group:'

/** Past this many in a column, the next column begins. */
const COLUMN_MAX = 3

/**
 * A saved window of tabs as arrangements.
 *
 * Each session's tab becomes its arrangement. Every other tab that is a panel
 * joins the session in front of its pane, else the nearest one: in its own
 * strip first, then in the nearest pane. With no session in the window they
 * become a group for each host, as a group belongs to one computer.
 *
 * `ownerOf` names a session's owner, or answers null for a session that is not
 * to have an arrangement: its tab goes, and what stood beside it joins another.
 * Two tabs with one owner are one arrangement.
 */
export function arrangementsFromTabs(
  saved: SavedPaneLayout | null,
  ownerOf: (session: SessionRef) => string | null
): TabsBroughtOver {
  const layout = fromSaved(saved)
  const owners = new Map<string, string>()
  for (const ref of layout.groups.flatMap((group) => group.tabs)) {
    const owner = ref.kind === 'session' ? ownerOf(ref) : null
    if (owner !== null) owners.set(paneId(ref), owner)
  }

  /** What each owner on each host gets, by both: an owner is only its host's. */
  const taken = new Map<string, { session: SessionRef | null; owner: string; host: string; joined: PanelRef[] }>()
  const key = (host: string, owner: string): string => JSON.stringify([host, owner])
  const keyOf = (session: SessionRef): string => key(hostOf(session), owners.get(paneId(session))!)
  for (const ref of layout.groups.flatMap((group) => group.tabs)) {
    if (ref.kind !== 'session' || !owners.has(paneId(ref)) || taken.has(keyOf(ref))) continue
    taken.set(keyOf(ref), { session: ref, owner: owners.get(paneId(ref))!, host: hostOf(ref), joined: [] })
  }

  const front = activeRef(focusedGroup(layout))
  const pages: PaneRef[] = []
  let shown: string | null = null
  for (const group of layout.groups) {
    for (const [at, ref] of group.tabs.entries()) {
      if (ref.kind === 'session') {
        if (ref === front && owners.has(paneId(ref))) shown = keyOf(ref)
        continue
      }
      if (isPage(ref)) {
        pages.push(ref)
        continue
      }
      const session = sessionFor(layout, group, at, (tab) => owners.has(paneId(tab)))
      const into = session === null ? key(hostOf(ref), OPEN_BEFORE_OWNER) : keyOf(session)
      if (!taken.has(into)) taken.set(into, { session: null, owner: OPEN_BEFORE_OWNER, host: hostOf(ref), joined: [] })
      taken.get(into)!.joined.push(ref)
      if (ref === front) shown = into
    }
  }

  const keys = [...taken.keys()]
  return {
    arrangements: [...taken.values()].map(({ session, owner, host, joined }, at) => {
      const arrangement = sideBySide(session, joined)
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
 * The session on the left with what joined it on the right, in columns so that
 * none is a sliver. None stands in the reused spot: every one of them was a tab
 * the person had open.
 */
function sideBySide(session: SessionRef | null, joined: readonly PanelRef[]): Arrangement {
  const refs: PanelRef[] = session === null ? [...joined] : [session, ...joined]
  const groups = refs.map((ref, at): PaneGroup => ({ id: at + 1, tabs: [ref], activeId: paneId(ref) }))
  const leaves = groups.map((group): PaneNode => ({ group: group.id }))
  const first = session === null ? [] : leaves.splice(0, 1)
  const columns: PaneNode[] = []
  for (let at = 0; at < leaves.length; at += COLUMN_MAX) {
    const children = leaves.slice(at, at + COLUMN_MAX)
    columns.push({ axis: 'column', children, sizes: children.map(() => 1 / children.length) })
  }
  const children = [...first, ...columns]
  const share = first.length === 0 || columns.length === 0 ? 1 : 0.5
  const sizes = [...first.map(() => share), ...columns.map(() => share / columns.length)]
  const tiled = reconcile(
    { ...EMPTY_LAYOUT, root: { axis: 'row', children, sizes }, groups, focused: 1, nextId: groups.length + 1 },
    () => true,
    []
  )
  const marks = Object.fromEntries(joined.map((ref) => [paneId(ref), { ...PLAIN_MARKS, maker: session }]))
  return settled({ ...EMPTY_ARRANGEMENT, tiled, marks })
}
