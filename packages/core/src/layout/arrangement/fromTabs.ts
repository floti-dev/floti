import { hostOf, paneId, savedGroups, savedTree, type PaneRef, type SavedPaneLayout, type SessionRef } from '../panes'
import { placeRects, placesIn, prune, survivor, type PaneEdge, type PaneRect } from '../tree'
import { arrangementOf, isPage, isPanel, PLAIN_MARKS, settled, type Arrangement, type PanelRef, type TabsBehind } from './model'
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
const OF_WINDOW: ReadonlySet<PanelRef['kind']> = new Set(['browser', 'plugin', 'settings'])

/** A tab on its way into an arrangement. */
interface Joined {
  ref: PanelRef
  maker: SessionRef | null
  /** How long ago it was seen, the least first: the one with the keyboard, a session, those in front of their pane, then by the way from that in the strip. */
  far: number
  /** For a session that stood beside this one, the side it stood on. */
  edge?: PaneEdge
}

/** A pane of a window of tabs: its strip, and where it stood. */
interface Strip {
  tabs: readonly PaneRef[]
  /** The tab in front. */
  front: PaneRef
  at: PaneRect
}

/** The pages of each plugin that kept them in one tab, behind the one in front, by the `paneId` of that. They are tabs of one panel. */
type PluginPages = ReadonlyMap<string, TabsBehind>

/** The panes of a saved window of tabs, in reading order, and the one with the keyboard. A tab that is in two is in the first. */
function stripsOf(saved: SavedPaneLayout | null): { strips: Strip[]; focused: Strip | undefined; pages: PluginPages } {
  if (saved === null) return { strips: [], focused: undefined, pages: new Map() }
  const seen = new Set<string>()
  const groups = savedGroups(saved)
  const panes = groups.map(({ panes: tabs, activeId }) => ({
    activeId,
    tabs: tabs.filter((ref) => {
      const id = paneId(ref)
      return !seen.has(id) && seen.add(id)
    })
  }))
  const tree = savedTree(saved)
  const keep = new Set(panes.flatMap(({ tabs }, place) => (tabs.length === 0 ? [] : [place])))
  const rects = placeRects(prune(tree, keep))
  const strips = new Map(
    [...rects].map(([place, at]) => {
      const { tabs, activeId } = panes[place]!
      return [place, { tabs, front: tabs.find((ref) => paneId(ref) === activeId) ?? tabs.at(-1)!, at }] as const
    })
  )
  const focused = survivor(placesIn(tree), keep, saved.focused)
  const pages = groups.flatMap((group) => group.pages ?? []).map(({ front, before, after }) => {
    const behind = (refs: readonly PaneRef[]): PanelRef[] => refs.filter(isPanel)
    return [paneId(front), { before: behind(before), after: behind(after) }] as const
  })
  return { strips: [...strips.values()], focused: focused === null ? undefined : strips.get(focused), pages: new Map(pages) }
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
  const { strips, focused, pages: pluginPages } = stripsOf(saved)
  const tabs = strips.flatMap((strip) => strip.tabs)
  const owners = new Map<string, string>()
  for (const ref of tabs) {
    const owner = ref.kind === 'session' ? ownerOf(ref) : null
    if (owner !== null) owners.set(paneId(ref), owner)
  }
  const owns = (session: SessionRef): boolean => owners.has(paneId(session))
  const owned = tabs.filter((ref): ref is SessionRef => ref.kind === 'session' && owns(ref))

  /** What each owner on each host gets, by both: an owner is only its host's. */
  const taken = new Map<string, { session: SessionRef | null; owner: string; host: string; joined: Joined[] }>()
  const key = (host: string, owner: string): string => JSON.stringify([host, owner])
  const keyOf = (session: SessionRef): string => key(hostOf(session), owners.get(paneId(session))!)
  for (const ref of tabs) {
    if (ref.kind !== 'session' || !owns(ref) || taken.has(keyOf(ref))) continue
    taken.set(keyOf(ref), { session: ref, owner: owners.get(paneId(ref))!, host: hostOf(ref), joined: [] })
  }

  const front = focused?.front ?? null
  const pages: PaneRef[] = []
  let shown: string | null = null
  for (const strip of strips) {
    const active = strip.tabs.indexOf(strip.front)
    for (const [at, ref] of strip.tabs.entries()) {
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
      const session = sessionFor(strips, strip, at, isIts)
      const into = session === null ? key(hostOf(ref), OPEN_BEFORE_OWNER) : keyOf(session)
      if (!taken.has(into)) taken.set(into, { session: null, owner: OPEN_BEFORE_OWNER, host: hostOf(ref), joined: [] })
      const maker = taken.get(into)!.session
      taken.get(into)!.joined.push({ ref, maker, far: ref === front ? -2 : 1 + Math.abs(at - active) })
      if (ref === front) shown = into
    }
  }

  const guests = new Map<string, Joined[]>()
  const first = new Map<string, { key: string; at: PaneRect }>()
  for (const { front: ref, at } of strips) {
    if (ref.kind !== 'session' || !owns(ref)) continue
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
      const arrangement = sideBySide(session, [...(guests.get(keys[at]!) ?? []), ...joined], pluginPages)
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

/** The session the tab at `at` in `strip` joins, or null when no session of the window `owns` anything. */
function sessionFor(strips: readonly Strip[], strip: Strip, at: number, owns: (session: SessionRef) => boolean): SessionRef | null {
  const inStrip = nearestInStrip(strip, at, owns)
  if (inStrip !== null) return inStrip
  const middle = ({ x, y, width, height }: PaneRect): [number, number] => [x + width / 2, y + height / 2]
  const [x, y] = middle(strip.at)
  let nearest: { session: SessionRef; far: number } | null = null
  for (const other of strips) {
    if (other === strip) continue
    const session = nearestInStrip(other, other.tabs.indexOf(other.front), owns)
    if (session === null) continue
    const [otherX, otherY] = middle(other.at)
    const far = Math.hypot(otherX - x, otherY - y)
    if (nearest === null || far < nearest.far - 1e-6) nearest = { session, far }
  }
  return nearest?.session ?? null
}

/** The session in front of the pane, else the one nearest to place `at` in its strip, the one before it on a tie. */
function nearestInStrip({ tabs, front }: Strip, at: number, owns: (session: SessionRef) => boolean): SessionRef | null {
  const sessions = tabs.flatMap((ref, index) => (ref.kind === 'session' && owns(ref) ? [{ ref, index }] : []))
  if (front.kind === 'session' && owns(front)) return front
  return sessions.sort((a, b) => Math.abs(a.index - at) - Math.abs(b.index - at) || a.index - b.index)[0]?.ref ?? null
}

/**
 * The session with those seen last beside it, and the rest set aside. With no
 * session the one seen last is the first. None stands in the reused spot:
 * every one of them was a tab the person had open.
 */
function sideBySide(session: SessionRef | null, joined: readonly Joined[], pages: PluginPages): Arrangement {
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
    joined.flatMap(({ ref, maker, edge }) => {
      const behind = pages.get(paneId(ref))
      const mark = { ...PLAIN_MARKS, maker, placed: edge !== undefined, strip: behind !== undefined }
      return [ref, ...(behind?.before ?? []), ...(behind?.after ?? [])].map((each) => [paneId(each), mark])
    })
  )
  const tabs = Object.fromEntries(pages)
  const aside = last.filter((each) => !placed.has(each)).map(({ ref }) => ref)
  return focusPanel(settled({ ...arrangement, aside, tabs, marks }), paneId(start))
}
