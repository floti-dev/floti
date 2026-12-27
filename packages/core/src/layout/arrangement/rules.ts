import { hostOf, isSessionOn, paneId, sessionRef, type SessionRef } from '../panes'
import { isSplit, neighbourAt, type PaneEdge, type PaneNode, type PaneSplit } from '../tree'
import { LOCAL_HOST_KEY } from '../../hosts'
import {
  focusedPanel,
  hasPanel,
  holdsPanel,
  isAside,
  isFloating,
  isSameSession,
  isTiled,
  marksOf,
  panelIdOf,
  panelsOf,
  PLAIN_MARKS,
  settled,
  standingPanels,
  tiledPanels,
  withMarks,
  type Arrangement,
  type FloatingPanel,
  type FloatingWindow,
  type PanelMarks,
  type PanelRef
} from './model'
import { changePlaces, tiledPlace, resizeTiled, tileAt, whole, withoutPlace, type Tiled } from './tiles'

// ---------------------------------------------------------------------------
// Opening
// ---------------------------------------------------------------------------

export interface OpenPanel {
  /** The session it is opened by or for (`sessionInFocus` for a person's click). It opens next to that session. */
  maker?: SessionRef | null
  /** Whether it takes the keyboard. False for what an agent opens. */
  focus?: boolean
  /** Whether it is kept from the start, and so never put in the reused spot. */
  keep?: boolean
  /** The side of a panel that the person asked for it on. It goes there, wherever it would open or is. */
  at?: { beside: string; edge: PaneEdge } | null
}

/**
 * Whether a panel of this kind goes in the reused spot: what is read, one
 * after another. A session and a terminal run something, and a plugin's page
 * strip holds several pages, so each has a panel of its own.
 */
export const opensInSpot = (ref: PanelRef): boolean =>
  ref.kind !== 'session' && ref.kind !== 'terminal' && ref.kind !== 'plugin-pages'

/**
 * Opens a panel next to the session that made it.
 *
 * One on show already is focused where it is, and one set aside gets a place
 * again when it is to take the keyboard. What is read goes in its maker's
 * reused spot, in place of what was there, until that is kept (`keepPanel`) or
 * moved by hand; each maker has a spot of its own. A panel the person is in is
 * never taken from under them by one that does not take the keyboard: it is
 * kept, and the new one opens as any other.
 *
 * Anything else takes room from its maker's panels that no person placed, in
 * a stack below the last of them, or from the maker itself when it has none:
 * on its right when it has the full width, below it otherwise. So no panel
 * a person placed is moved or made smaller, unless it is the maker.
 */
export function openPanel(
  arrangement: Arrangement,
  ref: PanelRef,
  { maker = null, focus = true, keep = false, at = null }: OpenPanel = {}
): Arrangement {
  if (at !== null && isTiled(arrangement, at.beside)) return placePanel(arrangement, ref, at.beside, at.edge, maker)
  const there = panelIdOf(arrangement, ref)
  if (there !== null) {
    const kept = keep ? keepPanel(arrangement, there) : arrangement
    return focus ? focusPanel(kept, there) : kept
  }

  const id = paneId(ref)
  const spot = !keep && opensInSpot(ref)
  let base = arrangement
  if (spot) {
    const old = spotOf(arrangement, maker)
    if (old !== null) {
      const focused = focusedPanel(arrangement)
      if (focus || focused === null || paneId(focused) !== old) {
        const replaced = replacePanel(arrangement, old, ref, { ...PLAIN_MARKS, maker, spot })
        return focus ? focusPanel(replaced, id) : replaced
      }
      base = keepPanel(arrangement, old)
    }
  }
  const opened = settled(withMarks({ ...base, tiled: tileNextTo(base, ref, maker) }, id, { ...PLAIN_MARKS, maker, spot }))
  return focus ? focusPanel(opened, id) : opened
}

/** The panel in `maker`'s reused spot, or null. */
export function spotOf(arrangement: Arrangement, maker: SessionRef | null): string | null {
  const found = standingPanels(arrangement).find((ref) => {
    const marks = marksOf(arrangement, paneId(ref))
    return marks.spot && isSameSession(marks.maker, maker)
  })
  return found === undefined ? null : paneId(found)
}

/** `ref` where panel `id` stands. */
function replacePanel(arrangement: Arrangement, id: string, ref: PanelRef, marks: PanelMarks): Arrangement {
  const next = paneId(ref)
  const renamed = (panel: string | null): string | null => (panel === id ? next : panel)
  return settled({
    ...arrangement,
    tiled: changePlaces(arrangement.tiled, (each) => (paneId(each) === id ? ref : each)),
    floating: arrangement.floating.map((panel) => (paneId(panel.ref) === id ? { ...panel, ref } : panel)),
    zoomed: renamed(arrangement.zoomed),
    marks: { ...arrangement.marks, [next]: marks }
  })
}

/** The tiled panels with `ref` among them, next to its maker, the focus where it was. */
function tileNextTo(arrangement: Arrangement, ref: PanelRef, maker: SessionRef | null): Tiled {
  const { tiled } = arrangement
  const home = (maker === null ? undefined : tiledPlace(tiled, paneId(maker))?.id) ?? tiled.focused
  if (home === null) return tileAt(tiled, ref, null, 'right')
  const stack = stackOf(arrangement, maker, home)
  const last = [...stack].at(-1)
  if (last !== undefined) return shareStack(tileAt(tiled, ref, last, 'bottom'), stack)

  const fullWidth = neighbourAt(tiled.root, home, 'left') === null && neighbourAt(tiled.root, home, 'right') === null
  return tileAt(tiled, ref, home, fullWidth ? 'right' : 'bottom')
}

/** The places of what `maker` opened and nobody moved, but for `home`, where it stands itself. */
function stackOf({ tiled, marks }: Arrangement, maker: SessionRef | null, home: number | undefined): ReadonlySet<number> {
  if (maker === null) return new Set()
  return new Set(
    tiled.places.flatMap(({ id, ref }) => {
      const mark = marks[paneId(ref)]
      return id !== home && mark !== undefined && !mark.placed && isSameSession(mark.maker, maker) ? [id] : []
    })
  )
}

/**
 * The panel tiled last given an even share of the stack it joined, rather than
 * half of one panel in it. The others keep their sizes in proportion, and only
 * those right above it change: past another panel, a change would move that.
 */
function shareStack(tiled: Tiled, stack: ReadonlySet<number>): Tiled {
  const parent = parentOf(tiled.root, tiled.nextId - 1)
  if (parent === null) return tiled
  const { split, path, at } = parent
  let first = at
  while (first > 0) {
    const above = split.children[first - 1]!
    if (isSplit(above) || !stack.has(above.place)) break
    first -= 1
  }
  // The one right above gave half of its room, so its size before is both.
  const before = split.sizes.map((size, index) => (index === at - 1 ? size + split.sizes[at]! : size))
  const room = before.slice(first, at).reduce((sum, size) => sum + size, 0)
  const share = room / (at - first + 1)
  return resizeTiled(
    tiled,
    path,
    before.map((size, index) =>
      index === at ? share : index >= first && index < at ? (size * (room - share)) / room : size
    )
  )
}

/**
 * The tiled panels without panel `id`. One that stood in a stack gives its room
 * back to the panels it stood with, in proportion, as `shareStack` took it: the
 * one beside it would otherwise grow, and the others shrink, with every panel
 * opened and closed.
 */
function untile(arrangement: Arrangement, id: string): Tiled {
  const { tiled } = arrangement
  const place = tiledPlace(tiled, id)?.id
  if (place === undefined) return tiled
  const without = withoutPlace(tiled, place)
  const { maker } = marksOf(arrangement, id)
  const stack = stackOf(arrangement, maker, maker === null ? undefined : tiledPlace(tiled, paneId(maker))?.id)
  const parent = stack.has(place) ? parentOf(tiled.root, place) : null
  // Of two panels, the one left takes it all.
  if (parent === null || parent.split.children.length < 3) return without

  const { split, path, at } = parent
  const isStacked = (node: PaneNode | undefined): boolean => node !== undefined && !isSplit(node) && stack.has(node.place)
  let first = at
  while (isStacked(split.children[first - 1])) first -= 1
  let last = at
  while (isStacked(split.children[last + 1])) last += 1
  if (first === last) return without

  const room = split.sizes.slice(first, last + 1).reduce((sum, size) => sum + size, 0)
  const grown = room / (room - split.sizes[at]!)
  const sizes = split.sizes.map((size, index) => (index >= first && index <= last ? size * grown : size))
  return resizeTiled(
    without,
    path,
    sizes.filter((_, index) => index !== at)
  )
}

/** The split place `id` stands in, with the way to it and its place there; null when it stands alone. */
function parentOf(
  node: PaneNode | null,
  id: number,
  path: readonly number[] = []
): { split: PaneSplit; path: readonly number[]; at: number } | null {
  if (node === null || !isSplit(node)) return null
  const at = node.children.findIndex((child) => !isSplit(child) && child.place === id)
  if (at >= 0) return { split: node, path, at }
  for (const [index, child] of node.children.entries()) {
    const found = parentOf(child, id, [...path, index])
    if (found !== null) return found
  }
  return null
}

/**
 * Sets a panel aside: its place goes to the others, or to `instead`, one that
 * stands here already or none. It is kept, so nothing takes its place among
 * those set aside either. The focus stays where it was, and that of the panel
 * set aside goes to `instead`.
 */
export function setAside(arrangement: Arrangement, id: string, instead: string | null = null): Arrangement {
  const ref = tiledPanels(arrangement).find((each) => paneId(each) === id)
  if (ref === undefined || tiledPanels(arrangement).length < 2) return arrangement
  const next = tiledPanels(arrangement).find((each) => paneId(each) === instead)
  const without =
    next === undefined || instead === null
      ? { ...arrangement, tiled: untile(arrangement, id) }
      : replacePanel({ ...arrangement, tiled: untile(arrangement, instead) }, id, next, marksOf(arrangement, instead))
  const aside = settled({
    ...without,
    aside: [ref, ...without.aside],
    marks: { ...without.marks, [id]: { ...marksOf(arrangement, id), spot: false } }
  })
  const focused = focusedPanel(arrangement)
  const stays = focused !== null && paneId(focused) !== id ? paneId(focused) : instead
  const now = focusedPanel(aside)
  return stays === null || (now !== null && paneId(now) === stays) ? aside : focusPanel(aside, stays)
}

/** Takes a panel out of its maker's reused spot, so nothing takes its place. */
export function keepPanel(arrangement: Arrangement, id: string): Arrangement {
  return hasPanel(arrangement, id) && marksOf(arrangement, id).spot
    ? withMarks(arrangement, id, { spot: false })
    : arrangement
}

/**
 * The arrangement of `ref`, with `ref` in it: a session whose own panel was
 * closed is shown again on the left when it is asked for.
 */
export function withOwnPanel(arrangement: Arrangement, ref: PanelRef): Arrangement {
  if (standingPanels(arrangement).some((each) => paneId(each) === paneId(ref))) return arrangement
  return focusPanel(settled({ ...arrangement, tiled: tileAt(arrangement.tiled, ref, null, 'left') }), paneId(ref))
}

// ---------------------------------------------------------------------------
// By hand
// ---------------------------------------------------------------------------

/**
 * Puts a panel on `edge` of panel `target`, or along that side of the whole
 * arrangement when `target` is null: a panel dragged by its header, or a
 * session dragged in from the sidebar. It stays where a person put it, so it
 * leaves the reused spot and nothing that opens takes room from it.
 */
export function placePanel(
  arrangement: Arrangement,
  ref: PanelRef,
  target: string | null,
  edge: PaneEdge,
  maker: SessionRef | null = null
): Arrangement {
  const there = panelIdOf(arrangement, ref)
  if (there !== null && there === target) return arrangement
  if (target !== null && !isTiled(arrangement, target)) return arrangement
  const panel = there === null ? ref : panelsOf(arrangement).find((each) => paneId(each) === there)!
  const id = paneId(panel)
  // Out of its old place first, so what it lands beside shares the room that frees.
  const rest = untile(arrangement, id)
  const tiled = tileAt(rest, panel, target === null ? null : tiledPlace(rest, target)!.id, edge)
  const marks = there === null ? { ...PLAIN_MARKS, maker } : marksOf(arrangement, id)
  const placed = withMarks(
    { ...arrangement, tiled, floating: arrangement.floating.filter((each) => paneId(each.ref) !== id), zoomed: null },
    id,
    { ...marks, spot: false, placed: true }
  )
  return focusPanel(settled(placed), id)
}

/** The split at `path` given new shares: a divider let go. */
export function resizePanels(arrangement: Arrangement, path: readonly number[], sizes: readonly number[]): Arrangement {
  const tiled = resizeTiled(arrangement.tiled, path, sizes)
  return tiled === arrangement.tiled ? arrangement : { ...arrangement, tiled }
}

/** Gives a tiled panel the keyboard, and a place again when it was set aside. Another panel's zoom ends. One in a window of its own has no part in it. */
export function focusPanel(arrangement: Arrangement, id: string): Arrangement {
  const focused = withFocus(arrangement, id)
  return focused.used[0] === id || !isTiled(focused, id)
    ? focused
    : { ...focused, used: [id, ...focused.used.filter((each) => each !== id)] }
}

function withFocus(arrangement: Arrangement, id: string): Arrangement {
  const away = arrangement.aside.find((ref) => paneId(ref) === id)
  if (away !== undefined) {
    const rest = { ...arrangement, aside: arrangement.aside.filter((ref) => ref !== away) }
    return withFocus(settled({ ...rest, tiled: tileNextTo(rest, away, marksOf(arrangement, id).maker) }), id)
  }
  if (!isTiled(arrangement, id)) return arrangement
  const zoomed = arrangement.zoomed === id ? id : null
  const focused = tiledPlace(arrangement.tiled, id)!.id
  return focused === arrangement.tiled.focused && zoomed === arrangement.zoomed
    ? arrangement
    : { ...arrangement, tiled: { ...arrangement.tiled, focused }, zoomed }
}

/** The panel an arrow goes to from panel `id`: the tiled one beside it on that side, or null for nowhere. */
export function panelToward({ tiled }: Arrangement, id: string, edge: PaneEdge): string | null {
  const place = tiledPlace(tiled, id)?.id
  const beside = place === undefined ? null : neighbourAt(tiled.root, place, edge)
  const there = tiled.places.find((each) => each.id === beside)
  return there === undefined ? null : paneId(there.ref)
}

/** The panel a tiled one stands beside, and the edge of that one it is on. Null for one that stands alone. */
export function standsBeside(arrangement: Arrangement, id: string): FloatingPanel['home'] {
  for (const edge of ['left', 'top', 'right', 'bottom'] as const) {
    const beside = panelToward(arrangement, id, edge)
    if (beside !== null) return { beside, edge: OPPOSITE[edge] }
  }
  return null
}

/** `after` with the keyboard in the panel that had it in `before`, while that has a place there. */
export function focusStays(before: Arrangement, after: Arrangement): Arrangement {
  const focused = focusedPanel(before)
  const id = focused === null ? null : paneId(focused)
  const place = id === null ? undefined : tiledPlace(after.tiled, id)
  return id === null || place === undefined || place.id === after.tiled.focused
    ? after
    : { ...after, tiled: { ...after.tiled, focused: place.id }, used: [id, ...after.used.filter((each) => each !== id)] }
}

/** Takes a panel out of the arrangement. What it showed goes on: a closed panel ends nothing. */
export function closePanel(arrangement: Arrangement, id: string): Arrangement {
  if (!holdsPanel(arrangement, id)) return arrangement
  return settled({
    ...arrangement,
    aside: arrangement.aside.filter((ref) => paneId(ref) !== id),
    tiled: isAside(arrangement, id) ? arrangement.tiled : untile(arrangement, id),
    floating: arrangement.floating.filter((panel) => paneId(panel.ref) !== id)
  })
}

/** Fills the arrangement with one panel, or puts them all back when it does already. */
export function zoomPanel(arrangement: Arrangement, id: string): Arrangement {
  if (arrangement.zoomed === id) return { ...arrangement, zoomed: null }
  return isTiled(arrangement, id) ? { ...focusPanel(arrangement, id), zoomed: id } : arrangement
}

/** Every panel in its place again. */
export const unzoomed = (arrangement: Arrangement): Arrangement =>
  arrangement.zoomed === null ? arrangement : { ...arrangement, zoomed: null }

const OPPOSITE: Record<PaneEdge, PaneEdge> = { left: 'right', right: 'left', top: 'bottom', bottom: 'top' }

/**
 * Takes a panel out into a window of its own, at `window` or wherever that
 * opens, or says where the window of one that is out has got to. What stood
 * beside it closes up, and says where it goes back to.
 */
export function floatPanel(arrangement: Arrangement, id: string, window: FloatingWindow | null = null): Arrangement {
  if (isFloating(arrangement, id)) {
    if (window === null) return arrangement
    const floating = arrangement.floating.map((panel) => (paneId(panel.ref) === id ? { ...panel, window } : panel))
    return { ...arrangement, floating }
  }
  const ref = tiledPlace(arrangement.tiled, id)?.ref
  if (ref === undefined) return arrangement

  const home = standsBeside(arrangement, id)
  return settled(
    withMarks(
      { ...arrangement, tiled: untile(arrangement, id), floating: [...arrangement.floating, { ref, window, home }], zoomed: null },
      id,
      { spot: false, placed: true }
    )
  )
}

/**
 * Puts a panel that is out in a window back among the tiled ones: where it
 * stood, or next to its maker when what it stood beside has gone. One that
 * left the arrangement empty was all of it, and stands on the left of what was
 * opened since.
 */
export function dockPanel(arrangement: Arrangement, id: string): Arrangement {
  const panel = arrangement.floating.find((each) => paneId(each.ref) === id)
  if (panel === undefined) return arrangement
  const { home, ref } = panel
  const beside = home === null ? undefined : tiledPlace(arrangement.tiled, home.beside)
  const tiled =
    home !== null && beside !== undefined
      ? tileAt(arrangement.tiled, ref, beside.id, home.edge)
      : home === null
        ? tileAt(arrangement.tiled, ref, null, 'left')
        : tileNextTo(arrangement, ref, marksOf(arrangement, id).maker)
  return focusPanel(
    settled({ ...arrangement, tiled, floating: arrangement.floating.filter((each) => each !== panel) }),
    id
  )
}

// ---------------------------------------------------------------------------
// As the things on show change
// ---------------------------------------------------------------------------

/** The arrangement without the panels whose thing is gone, as `exists` says. */
export function dropGone(arrangement: Arrangement, exists: (ref: PanelRef) => boolean): Arrangement {
  return panelsOf(arrangement)
    .filter((ref) => !exists(ref))
    .reduce((left, ref) => closePanel(left, paneId(ref)), arrangement)
}

/**
 * Each panel's ref as `change` gives it: a plugin's title, or the host's id of
 * a terminal. One that would become another panel is left as it was.
 */
export function refreshPanels(arrangement: Arrangement, change: (ref: PanelRef) => PanelRef): Arrangement {
  let changed = false
  const refreshed = (ref: PanelRef): PanelRef => {
    const next = change(ref)
    if (next === ref || paneId(next) !== paneId(ref)) return ref
    changed = true
    return next
  }
  const tiled = changePlaces(arrangement.tiled, refreshed)
  const floating = arrangement.floating.map((panel) => ({ ...panel, ref: refreshed(panel.ref) }))
  const aside = arrangement.aside.map(refreshed)
  return changed ? { ...arrangement, tiled, floating, aside } : arrangement
}

/**
 * Each session in `pairs` (row ids on `host`, from the one that ended to the
 * one that took it up) standing where the ended one stood, and the maker of
 * what that one made. It is on show once: where it stood already goes.
 */
export function replaceSessions(
  arrangement: Arrangement,
  pairs: ReadonlyMap<number, number>,
  host: string = LOCAL_HOST_KEY
): Arrangement {
  const swapped = (ref: SessionRef): SessionRef => {
    const to = hostOf(ref) === host ? pairs.get(ref.id) : undefined
    return to === undefined ? ref : sessionRef(to, host)
  }
  const here = panelsOf(arrangement).filter((ref) => isSessionOn(ref, host) && pairs.has(ref.id)) as SessionRef[]
  const names = new Map(here.map((ref) => [paneId(ref), paneId(swapped(ref))]))
  const named = <T extends string | null>(id: T): string | T => (id === null ? id : (names.get(id) ?? id))
  const makes = Object.values(arrangement.marks).some(({ maker }) => maker !== null && swapped(maker) !== maker)
  if (names.size === 0 && !makes) return arrangement

  const taken = new Set(names.values())
  const marks = Object.entries(arrangement.marks).map(([id, mark]) => {
    const maker = mark.maker === null ? null : swapped(mark.maker)
    return [id, maker === mark.maker ? mark : { ...mark, maker }] as const
  })
  const stays = (ref: PanelRef): boolean => names.has(paneId(ref)) || !taken.has(paneId(ref))
  const renewed = (ref: PanelRef): PanelRef => (ref.kind === 'session' ? swapped(ref) : ref)
  const { tiled } = arrangement
  return settled({
    tiled: whole(changePlaces({ ...tiled, places: tiled.places.filter(({ ref }) => stays(ref)) }, renewed)),
    floating: arrangement.floating
      .filter(({ ref }) => stays(ref))
      .map((panel) => ({
        ...panel,
        ref: renewed(panel.ref),
        home: panel.home === null ? null : { ...panel.home, beside: named(panel.home.beside) }
      })),
    aside: arrangement.aside.filter(stays).map(renewed),
    used: arrangement.used.filter((id) => !taken.has(id)).map(named),
    zoomed: named(arrangement.zoomed),
    marks: Object.fromEntries([
      ...marks.filter(([id]) => !taken.has(id)),
      ...marks.filter(([id]) => names.has(id)).map(([id, mark]) => [names.get(id)!, mark] as const)
    ])
  })
}
