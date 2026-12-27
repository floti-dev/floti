import { paneId, type PaneRef, type SessionRef } from '../panes'
import { isSplit, type PaneEdge, type PaneNode } from '../tree'
import { NOTHING_TILED, tiledPlace, tileAt, type Tiled } from './tiles'

/**
 * An arrangement: the panels of one session or group, and where each stands.
 *
 * It is a tree of places with a panel in each (`tiles.ts`), and the panels
 * that are out in windows of their own. A panel is one thing on show - a
 * session, a file, a web page, an artifact, a command or a terminal - and
 * stands in an arrangement once: opening it again focuses it.
 *
 * Who an arrangement belongs to is its **owner**, a string its caller gives
 * and nothing here reads. The rules are pure: each takes an arrangement and
 * returns one, the same one when nothing changes, and every one returned is
 * `settled`.
 */
export interface Arrangement {
  /** The panels side by side. */
  readonly tiled: Tiled
  /** The panels out in a window each, the one that went last at the end. Which window has the keyboard is the system's to say. */
  readonly floating: readonly FloatingPanel[]
  /**
   * The panels set aside while there is no room for them, the one that was on
   * show last first. They belong here as the others do, and stand as capsules.
   */
  readonly aside: readonly PanelRef[]
  /** The panels that had the keyboard, by their `paneId`, the one that has it first. It is not written down. */
  readonly used: readonly string[]
  /** The panel filling the whole arrangement, by its `paneId`, or null. */
  readonly zoomed: string | null
  /** What is known of each panel, by its `paneId`. */
  readonly marks: Readonly<Record<string, PanelMarks>>
}

/** What belongs to no session. Opened by a person, it is a page over the arrangement. */
export type PageKind = 'artifacts' | 'project' | 'settings' | 'agent' | 'agent-draft' | 'conversation' | 'restore'
/** The pages that stand as a panel beside a session when its agent opens them. */
export type PagePanelKind = 'project' | 'settings'
export type PageRef = Extract<PaneRef, { kind: PageKind }>

/** What a panel may show. */
export type PanelRef = Exclude<PaneRef, { kind: Exclude<PageKind, PagePanelKind> }>

const PAGE_KINDS: ReadonlySet<string> = new Set<PageKind>([
  'artifacts',
  'project',
  'settings',
  'agent',
  'agent-draft',
  'conversation',
  'restore'
])

/** Whether a person who opens this gets a page over the arrangement. */
export const isPage = (ref: PaneRef): ref is PageRef => PAGE_KINDS.has(ref.kind)
/** Whether a panel can show this. */
export const isPanel = (ref: PaneRef): ref is PanelRef => !isPage(ref) || ref.kind === 'project' || ref.kind === 'settings'

export interface PanelMarks {
  /** The session it was opened by or for, which its header names, or null for none. */
  readonly maker: SessionRef | null
  /** Whether it stands in its maker's reused spot, where the next thing opened takes its place. */
  readonly spot: boolean
  /** Whether a person put it where it is: no panel that opens takes room from it but its own. */
  readonly placed: boolean
  /** Whether the host has listed it, so its going from the list means it was closed (`settleListed`). */
  readonly listed: boolean
  /** What stood in its place before it, and what Back took out of it. */
  readonly trail: Trail
}

/**
 * What a place showed before what it shows now, and what is ahead again after
 * Back, the nearest first in each. It belongs to what stands there now, so it
 * goes with that wherever it is put, and several things in one place would each
 * have their own. Nothing in it is kept open. A page of a plugin's strip is in
 * it as a strip with that page alone.
 */
export interface Trail {
  readonly behind: readonly PanelRef[]
  readonly ahead: readonly PanelRef[]
}

export const NO_TRAIL: Trail = { behind: [], ahead: [] }

/** The most a trail holds, both ways together. */
export const TRAIL_MAX = 30

export const PLAIN_MARKS: PanelMarks = { maker: null, spot: false, placed: false, listed: false, trail: NO_TRAIL }

/** Whether a panel's contents are replaced as somebody reads on, so that it has a way back. A session and a terminal run something. */
export const hasTrail = (ref: PanelRef): boolean => ref.kind !== 'session' && ref.kind !== 'terminal'

export interface FloatingPanel {
  readonly ref: PanelRef
  /** Where its window is, or null until it has been somewhere. */
  readonly window: FloatingWindow | null
  /** The panel it stood on an edge of, where it goes back to. */
  readonly home: { readonly beside: string; readonly edge: PaneEdge } | null
}

/** Where a panel's window is on the screens, in the system's scaled points: its place while it fills no screen, and whether it does. */
export interface FloatingWindow {
  readonly x: number
  readonly y: number
  readonly width: number
  readonly height: number
  readonly state: 'normal' | 'maximized' | 'fullscreen'
}

export const EMPTY_ARRANGEMENT: Arrangement = {
  tiled: NOTHING_TILED,
  floating: [],
  aside: [],
  used: [],
  zoomed: null,
  marks: {}
}

/** The arrangement a session has before anything is opened beside it. */
export const arrangementOf = (ref: PanelRef): Arrangement =>
  settled({ ...EMPTY_ARRANGEMENT, tiled: tileAt(NOTHING_TILED, ref, null, 'right') })

// ---------------------------------------------------------------------------
// Reading one
// ---------------------------------------------------------------------------

/** The tiled panels, in reading order. */
export const tiledPanels = ({ tiled }: Arrangement): PanelRef[] => tiled.places.map(({ ref }) => ref)

/** The panels with a place: the tiled ones in reading order, then those in windows of their own. */
export const standingPanels = (arrangement: Arrangement): PanelRef[] => [
  ...tiledPanels(arrangement),
  ...arrangement.floating.map((panel) => panel.ref)
]

/** Every panel, those set aside last. What is held is read from this. */
export const panelsOf = (arrangement: Arrangement): PanelRef[] => [...standingPanels(arrangement), ...arrangement.aside]

/** The panels drawn in the arrangement: the tiled ones, or the zoomed one alone. */
export function drawnPanels(arrangement: Arrangement): PanelRef[] {
  const panels = tiledPanels(arrangement)
  return arrangement.zoomed === null ? panels : panels.filter((ref) => paneId(ref) === arrangement.zoomed)
}

/** The tiled panel with the keyboard, or null while nothing is tiled. */
export const focusedPanel = ({ tiled }: Arrangement): PanelRef | null =>
  tiled.places.find(({ id }) => id === tiled.focused)?.ref ?? null

export const marksOf = (arrangement: Arrangement, id: string): PanelMarks => arrangement.marks[id] ?? PLAIN_MARKS

/**
 * Whether two refs are the same thing. A terminal is named by its host's id
 * for it and when it started, once both are known: a window's own number for
 * it says nothing in another window.
 */
export function isSamePanel(a: PaneRef, b: PaneRef): boolean {
  if (paneId(a) === paneId(b)) return true
  return (
    a.kind === 'terminal' &&
    b.kind === 'terminal' &&
    a.pterm !== undefined &&
    a.startedAtMs !== undefined &&
    a.pterm === b.pterm &&
    a.startedAtMs === b.startedAtMs &&
    a.host === b.host
  )
}

/** The `paneId` `ref` has in this arrangement, or null when it is not in it. */
export function panelIdOf(arrangement: Arrangement, ref: PaneRef): string | null {
  const found = panelsOf(arrangement).find((panel) => isSamePanel(panel, ref))
  return found === undefined ? null : paneId(found)
}

/** Whether the panel has a place here. One set aside has none (`isAside`). */
export const hasPanel = (arrangement: Arrangement, id: string): boolean => isTiled(arrangement, id) || isFloating(arrangement, id)

export const isAside = (arrangement: Arrangement, id: string): boolean => arrangement.aside.some((ref) => paneId(ref) === id)

/** Whether the panel belongs here, with a place or set aside. */
export const holdsPanel = (arrangement: Arrangement, id: string): boolean => hasPanel(arrangement, id) || isAside(arrangement, id)

export const isTiled = ({ tiled }: Arrangement, id: string): boolean => tiledPlace(tiled, id) !== undefined

export const isFloating = (arrangement: Arrangement, id: string): boolean =>
  arrangement.floating.some((panel) => paneId(panel.ref) === id)

/**
 * The session a person's next panel is opened for: the one in focus, else the
 * maker of the panel in focus, else the first session here.
 */
export function sessionInFocus(arrangement: Arrangement): SessionRef | null {
  const focused = focusedPanel(arrangement)
  if (focused?.kind === 'session') return focused
  const maker = focused === null ? null : marksOf(arrangement, paneId(focused)).maker
  return maker ?? panelsOf(arrangement).find((ref) => ref.kind === 'session') ?? null
}

export const isSameSession = (a: SessionRef | null, b: SessionRef | null): boolean =>
  a === null || b === null ? a === b : paneId(a) === paneId(b)

// ---------------------------------------------------------------------------
// Keeping one whole
// ---------------------------------------------------------------------------

/**
 * The one shape every rule returns: marks for the panels there are and no
 * others, a panel in one place only, and nothing set aside from an empty
 * arrangement: the one set aside last fills it.
 */
export function settled(arrangement: Arrangement): Arrangement {
  let { tiled } = arrangement
  const seen = new Set(tiled.places.map(({ ref }) => paneId(ref)))
  const floating = arrangement.floating.filter((panel) => {
    const id = paneId(panel.ref)
    if (seen.has(id)) return false
    seen.add(id)
    return true
  })
  let aside = arrangement.aside.filter((ref) => {
    const id = paneId(ref)
    if (seen.has(id)) return false
    seen.add(id)
    return true
  })
  const [last] = aside
  if (last !== undefined && tiled.root === null) {
    tiled = tileAt(tiled, last, null, 'right')
    aside = aside.slice(1)
  }
  const { zoomed } = arrangement
  return {
    tiled,
    floating,
    aside,
    used: arrangement.used.filter((id) => seen.has(id)),
    zoomed: zoomed !== null && tiledPlace(tiled, zoomed) !== undefined ? zoomed : null,
    marks: Object.fromEntries([...seen].map((id) => [id, marksOf(arrangement, id)]))
  }
}

export const withMarks = (arrangement: Arrangement, id: string, marks: Partial<PanelMarks>): Arrangement => ({
  ...arrangement,
  marks: { ...arrangement.marks, [id]: { ...marksOf(arrangement, id), ...marks } }
})

/**
 * The arrangement with its panels numbered from `first`: a panel is drawn and
 * measured by its number, so no two arrangements a window holds may share one.
 */
export function renumbered(arrangement: Arrangement, first: number): Arrangement {
  const { tiled } = arrangement
  const ids = new Map(tiled.places.map(({ id }, at) => [id, first + at]))
  const node = (at: PaneNode): PaneNode =>
    isSplit(at) ? { ...at, children: at.children.map(node) } : { place: ids.get(at.place)! }
  return {
    ...arrangement,
    tiled: {
      root: tiled.root === null ? null : node(tiled.root),
      places: tiled.places.map((place) => ({ ...place, id: ids.get(place.id)! })),
      focused: tiled.focused === null ? null : ids.get(tiled.focused)!,
      nextId: first + tiled.places.length
    }
  }
}

/**
 * What `from` owned, owned by `to`: a session resumed or restored under
 * another id keeps its arrangement, in place of any made for the new id
 * meanwhile. Nothing changes when `from` owns nothing.
 */
export function renameOwner<T>(all: ReadonlyMap<string, T>, from: string, to: string): ReadonlyMap<string, T> {
  if (from === to || !all.has(from)) return all
  return new Map([...all].flatMap(([owner, value]) => (owner === to ? [] : [[owner === from ? to : owner, value] as const])))
}
