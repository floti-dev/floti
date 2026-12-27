import {
  activateTab,
  closeTab,
  findTab,
  focusGroup,
  groupById,
  hostOf,
  isSessionOn,
  isSplit,
  neighbourAt,
  openTab,
  paneId,
  paneRects,
  reconcile,
  replaceTab,
  resizeSplit,
  sessionRef,
  splitWith,
  type PaneEdge,
  type PaneLayout,
  type PaneNode,
  type PaneRect,
  type PaneSplit,
  type SessionRef
} from '../panes'
import { LOCAL_HOST_KEY } from '../../hosts'
import {
  FLOATING_AT,
  focusedPanel,
  hasPanel,
  holdsPanel,
  isAside,
  isFloating,
  isPanel,
  isSameSession,
  isTiled,
  marksOf,
  panelIdOf,
  panelsOf,
  PLAIN_MARKS,
  settled,
  standingPanels,
  withMarks,
  type Arrangement,
  type FloatingPanel,
  type PanelMarks,
  type PanelRef
} from './model'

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
    tiled: replaceTab(arrangement.tiled, id, ref),
    floating: arrangement.floating.map((panel) => (paneId(panel.ref) === id ? { ...panel, ref } : panel)),
    floatFocused: renamed(arrangement.floatFocused),
    zoomed: renamed(arrangement.zoomed),
    marks: { ...arrangement.marks, [next]: marks }
  })
}

/** The tiled panels with `ref` among them, next to its maker, the focus where it was. */
function tileNextTo(arrangement: Arrangement, ref: PanelRef, maker: SessionRef | null): PaneLayout {
  const { tiled } = arrangement
  if (tiled.groups.every((group) => group.tabs.length === 0)) return openTab(tiled, ref)

  const home = (maker === null ? undefined : findTab(tiled, paneId(maker))?.group) ?? tiled.focused
  const stack = stackOf(arrangement, maker, home)
  const last = [...stack].at(-1)
  if (last !== undefined) return shareStack(tileAt(tiled, ref, last, 'bottom'), stack)

  const fullWidth = neighbourAt(tiled, home, 'left') === null && neighbourAt(tiled, home, 'right') === null
  return tileAt(tiled, ref, home, fullWidth ? 'right' : 'bottom')
}

/** The groups `maker` opened that nobody moved, but for `home`, where it stands itself. */
function stackOf({ tiled, marks }: Arrangement, maker: SessionRef | null, home: number | undefined): ReadonlySet<number> {
  if (maker === null) return new Set()
  return new Set(
    tiled.groups.flatMap(({ id, activeId }) => {
      const mark = activeId === null ? undefined : marks[activeId]
      return id !== home && mark !== undefined && !mark.placed && isSameSession(mark.maker, maker) ? [id] : []
    })
  )
}

/** `ref` tiled on `edge` of group `target`, sharing its room, the focus where it was. */
function tileAt(tiled: PaneLayout, ref: PanelRef, target: number, edge: PaneEdge): PaneLayout {
  return focusGroup(splitWith(openTab(tiled, ref, target), paneId(ref), target, edge), tiled.focused)
}

/**
 * The group tiled last given an even share of the stack it joined, rather than
 * half of one panel in it. The others keep their sizes in proportion, and only
 * those right above it change: past another panel, a change would move that.
 */
function shareStack(tiled: PaneLayout, stack: ReadonlySet<number>): PaneLayout {
  const parent = parentOf(tiled.root, tiled.nextId - 1)
  if (parent === null) return tiled
  const { split, path, at } = parent
  let first = at
  while (first > 0) {
    const above = split.children[first - 1]!
    if (isSplit(above) || !stack.has(above.group)) break
    first -= 1
  }
  // The one right above gave half of its room, so its size before is both.
  const before = split.sizes.map((size, index) => (index === at - 1 ? size + split.sizes[at]! : size))
  const room = before.slice(first, at).reduce((sum, size) => sum + size, 0)
  const share = room / (at - first + 1)
  return resizeSplit(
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
function untile(arrangement: Arrangement, id: string): PaneLayout {
  const { tiled } = arrangement
  const without = closeTab(tiled, id)
  const group = findTab(tiled, id)?.group
  if (group === undefined) return without
  const { maker } = marksOf(arrangement, id)
  const stack = stackOf(arrangement, maker, maker === null ? undefined : findTab(tiled, paneId(maker))?.group)
  const parent = stack.has(group) ? parentOf(tiled.root, group) : null
  // Of two panels, the one left takes it all.
  if (parent === null || parent.split.children.length < 3) return without

  const { split, path, at } = parent
  const isStacked = (node: PaneNode | undefined): boolean => node !== undefined && !isSplit(node) && stack.has(node.group)
  let first = at
  while (isStacked(split.children[first - 1])) first -= 1
  let last = at
  while (isStacked(split.children[last + 1])) last += 1
  if (first === last) return without

  const room = split.sizes.slice(first, last + 1).reduce((sum, size) => sum + size, 0)
  const grown = room / (room - split.sizes[at]!)
  const sizes = split.sizes.map((size, index) => (index >= first && index <= last ? size * grown : size))
  return resizeSplit(
    without,
    path,
    sizes.filter((_, index) => index !== at)
  )
}

/** The split group `id` stands in, with the way to it and its place there; null when it stands alone. */
function parentOf(
  node: PaneNode,
  id: number,
  path: readonly number[] = []
): { split: PaneSplit; path: readonly number[]; at: number } | null {
  if (!isSplit(node)) return null
  const at = node.children.findIndex((child) => !isSplit(child) && child.group === id)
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
  const ref = standingPanels(arrangement).find((each) => paneId(each) === id)
  if (ref === undefined || standingPanels(arrangement).length < 2) return arrangement
  const next = standingPanels(arrangement).find((each) => paneId(each) === instead)
  const without =
    next === undefined || instead === null
      ? { ...arrangement, tiled: untile(arrangement, id) }
      : replacePanel({ ...arrangement, tiled: untile(arrangement, instead) }, id, next, marksOf(arrangement, instead))
  const aside = settled({
    ...without,
    floating: without.floating.filter((panel) => paneId(panel.ref) !== id),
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
  const { tiled } = arrangement
  if (standingPanels(arrangement).length === 0) return settled({ ...arrangement, tiled: openTab(tiled, ref) })
  return focusPanel(settled({ ...arrangement, tiled: tileAtSide(tiled, ref, 'left') }), paneId(ref))
}

/** `ref` tiled along a whole side of the arrangement, taking half of it, the focus where it was. */
function tileAtSide(tiled: PaneLayout, ref: PanelRef, edge: PaneEdge): PaneLayout {
  const leaf: PaneNode = { group: tiled.nextId }
  const before = edge === 'left' || edge === 'top'
  return reconcile(
    {
      ...tiled,
      root: {
        axis: edge === 'left' || edge === 'right' ? 'row' : 'column',
        children: before ? [leaf, tiled.root] : [tiled.root, leaf],
        sizes: [0.5, 0.5]
      },
      groups: [...tiled.groups, { id: tiled.nextId, tabs: [ref], activeId: paneId(ref) }],
      nextId: tiled.nextId + 1
    },
    () => true,
    []
  )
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
  const group = target === null ? null : findTab(rest, target)!.group
  let tiled: PaneLayout
  if (group !== null) tiled = tileAt(rest, panel, group, edge)
  else if (rest.groups.every((each) => each.tabs.length === 0)) tiled = openTab(rest, panel)
  else tiled = tileAtSide(rest, panel, edge)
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
  const tiled = resizeSplit(arrangement.tiled, path, sizes)
  return tiled === arrangement.tiled ? arrangement : { ...arrangement, tiled }
}

/** Gives a panel the keyboard, on top when it floats and with a place again when it was set aside. Another panel's zoom ends. */
export function focusPanel(arrangement: Arrangement, id: string): Arrangement {
  const focused = withFocus(arrangement, id)
  return focused.used[0] === id || !hasPanel(focused, id)
    ? focused
    : { ...focused, used: [id, ...focused.used.filter((each) => each !== id)] }
}

function withFocus(arrangement: Arrangement, id: string): Arrangement {
  const away = arrangement.aside.find((ref) => paneId(ref) === id)
  if (away !== undefined) {
    const rest = { ...arrangement, aside: arrangement.aside.filter((ref) => ref !== away) }
    return withFocus(settled({ ...rest, tiled: tileNextTo(rest, away, marksOf(arrangement, id).maker) }), id)
  }
  const zoomed = arrangement.zoomed === id ? id : null
  if (isTiled(arrangement, id)) {
    const tiled = activateTab(arrangement.tiled, id)
    if (tiled === arrangement.tiled && arrangement.floatFocused === null && zoomed === arrangement.zoomed) return arrangement
    return { ...arrangement, tiled, floatFocused: null, zoomed }
  }
  const panel = arrangement.floating.find((each) => paneId(each.ref) === id)
  if (panel === undefined) return arrangement
  if (arrangement.floatFocused === id && arrangement.floating.at(-1) === panel && zoomed === arrangement.zoomed) {
    return arrangement
  }
  return {
    ...arrangement,
    floating: [...arrangement.floating.filter((each) => each !== panel), panel],
    floatFocused: id,
    zoomed
  }
}

/** How far off a panel has to stand to be on a side of another, of the arrangement's own size. */
const ASIDE = 0.01
/** Two as near as this are as good as each other. */
const AS_NEAR = 3 * ASIDE

/**
 * The panel an arrow goes to from panel `id`, by where their middles are: the
 * tiled one beside it or one that floats and is nearer, and from one that
 * floats the next floating one, or else the tiled one beside the one it was
 * come to from. Of two as near it is the lower one, which comes to the front by
 * it. Where nothing stands on that side it goes through the floating ones in
 * the order they were made and back to the tiled one, so that one right under
 * another is reached too. Null for nowhere.
 */
export function panelToward(arrangement: Arrangement, id: string, edge: PaneEdge): string | null {
  const { tiled, floating } = arrangement
  const rects = paneRects(tiled)
  const tiles = tiled.groups.flatMap(({ id: group, activeId }) =>
    activeId === null ? [] : [{ id: activeId, group, at: rects.get(group)!, floats: false }]
  )
  const floats = floating.map(({ id: group, ref, at }) => ({ id: paneId(ref), group, at, floats: true }))
  const me = [...tiles, ...floats].find((each) => each.id === id)
  if (me === undefined) return null
  const besideGroup = neighbourAt(tiled, me.floats ? tiled.focused : me.group, edge)
  const beside = tiles.find((each) => each.group === besideGroup)
  const isAcross = edge === 'left' || edge === 'right'
  const way = edge === 'right' || edge === 'bottom' ? 1 : -1
  let nearest: { id: string; far: number } | null = null
  for (const each of me.floats || beside === undefined ? floats : [beside, ...floats]) {
    if (each === me) continue
    const across = each.at.x + each.at.width / 2 - (me.at.x + me.at.width / 2)
    const down = each.at.y + each.at.height / 2 - (me.at.y + me.at.height / 2)
    const ahead = way * (isAcross ? across : down)
    // One off to the side is farther than one straight ahead.
    const far = ahead + 2 * Math.abs(isAcross ? down : across)
    if (ahead > ASIDE && (nearest === null || far < nearest.far - AS_NEAR)) nearest = { id: each.id, far }
  }
  const found = nearest ?? beside
  if (found !== undefined) return found.id
  const made = floats.sort((a, b) => a.group - b.group)
  if (!me.floats) return made[0]?.id ?? null
  return (made.find((each) => each.group > me.group) ?? tiles.find((each) => each.group === tiled.focused))?.id ?? null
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
  return hasPanel(arrangement, id) ? { ...focusPanel(arrangement, id), zoomed: id } : arrangement
}

/** A floating place kept inside the arrangement, whatever a drag asked for. */
function inside({ x, y, width, height }: PaneRect): PaneRect {
  const bounded = (value: number, least: number, most: number): number => Math.min(most, Math.max(least, value))
  const wide = bounded(width, 0.1, 1)
  const high = bounded(height, 0.1, 1)
  return { x: bounded(x, 0, 1 - wide), y: bounded(y, 0, 1 - high), width: wide, height: high }
}

/** How far a panel that floats is set off from one under it: enough for the lower one's name to show. */
const SET_OFF = { x: 0.05, y: 0.08 }

/** Where a panel that begins to float goes: in the middle, or set off from there until it covers none of the others whole. */
function floatingPlace(floating: readonly FloatingPanel[]): PaneRect {
  const { x, y, width, height } = FLOATING_AT
  const place = (step: number): PaneRect => ({
    x: (x + step * SET_OFF.x) % (1 - width),
    y: (y + step * SET_OFF.y) % (1 - height),
    width,
    height
  })
  const covers = (at: PaneRect): boolean =>
    floating.some(
      ({ at: under }) =>
        under.x > at.x - ASIDE &&
        under.y > at.y - ASIDE &&
        under.x + under.width < at.x + at.width + ASIDE &&
        under.y + under.height < at.y + at.height + ASIDE
    )
  // A small one in the middle is covered from everywhere: then only one of the same place is avoided.
  const steps = Array.from({ length: 24 }, (_, step) => step)
  return place(steps.find((step) => !covers(place(step))) ?? floating.length)
}

const OPPOSITE: Record<PaneEdge, PaneEdge> = { left: 'right', right: 'left', top: 'bottom', bottom: 'top' }

/**
 * Lifts a panel over the others, or moves one that floats to `at`. The last
 * tiled panel stays: there is nothing for it to float over.
 */
export function floatPanel(arrangement: Arrangement, id: string, at?: PaneRect): Arrangement {
  if (isFloating(arrangement, id)) {
    const focused = focusPanel(arrangement, id)
    if (at === undefined) return focused
    const floating = focused.floating.map((panel) => (paneId(panel.ref) === id ? { ...panel, at: inside(at) } : panel))
    return { ...focused, floating }
  }
  const { tiled } = arrangement
  const found = findTab(tiled, id)
  if (found === null || tiled.groups.length < 2) return arrangement
  const ref = groupById(tiled, found.group)!.tabs[found.index]!
  if (!isPanel(ref)) return arrangement

  let home: FloatingPanel['home'] = null
  for (const edge of ['left', 'top', 'right', 'bottom'] as const) {
    const beside = neighbourAt(tiled, found.group, edge)
    if (beside === null) continue
    home = { beside: groupById(tiled, beside)!.activeId!, edge: OPPOSITE[edge] }
    break
  }
  return settled(
    withMarks(
      {
        ...arrangement,
        tiled: untile(arrangement, id),
        floating: [...arrangement.floating, { id: found.group, ref, at: inside(at ?? floatingPlace(arrangement.floating)), home }],
        floatFocused: id,
        zoomed: null
      },
      id,
      { spot: false, placed: true }
    )
  )
}

/** Sets a floating panel back among the tiled ones: where it stood, else next to its maker. */
export function dockPanel(arrangement: Arrangement, id: string): Arrangement {
  const panel = arrangement.floating.find((each) => paneId(each.ref) === id)
  if (panel === undefined) return arrangement
  const { home, ref } = panel
  const beside = home === null ? null : findTab(arrangement.tiled, home.beside)
  const tiled =
    home !== null && beside !== null
      ? tileAt(arrangement.tiled, ref, beside.group, home.edge)
      : tileNextTo(arrangement, ref, marksOf(arrangement, id).maker)
  return focusPanel(
    settled({ ...arrangement, tiled, floating: arrangement.floating.filter((each) => each !== panel) }),
    id
  )
}

/** Lifts a panel over the others, or sets it back among them when it floats already. */
export const toggleFloat = (arrangement: Arrangement, id: string): Arrangement =>
  isFloating(arrangement, id) ? dockPanel(arrangement, id) : floatPanel(arrangement, id)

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
  const refreshed = <T extends PaneLayout['groups'][number]['tabs'][number]>(ref: T): T | PanelRef => {
    if (!isPanel(ref)) return ref
    const next = change(ref)
    if (next === ref || paneId(next) !== paneId(ref)) return ref
    changed = true
    return next
  }
  const groups = arrangement.tiled.groups.map((group) => ({ ...group, tabs: group.tabs.map(refreshed) }))
  const floating = arrangement.floating.map((panel) => ({ ...panel, ref: refreshed(panel.ref) }))
  const aside = arrangement.aside.map(refreshed)
  return changed ? { ...arrangement, tiled: { ...arrangement.tiled, groups }, floating, aside } : arrangement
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
  const rest = [...taken].filter((id) => !names.has(id)).reduce(closeTab, arrangement.tiled)
  const groups = rest.groups.map((group) => ({
    ...group,
    tabs: group.tabs.map((ref) => (ref.kind === 'session' ? swapped(ref) : ref)),
    activeId: named(group.activeId)
  }))
  return settled({
    tiled: reconcile({ ...rest, groups }, () => true, []),
    floating: arrangement.floating
      .filter((panel) => names.has(paneId(panel.ref)) || !taken.has(paneId(panel.ref)))
      .map((panel) => ({
        ...panel,
        ref: panel.ref.kind === 'session' ? swapped(panel.ref) : panel.ref,
        home: panel.home === null ? null : { ...panel.home, beside: named(panel.home.beside) }
      })),
    floatFocused: named(arrangement.floatFocused),
    aside: arrangement.aside
      .filter((ref) => names.has(paneId(ref)) || !taken.has(paneId(ref)))
      .map((ref) => (ref.kind === 'session' ? swapped(ref) : ref)),
    used: arrangement.used.filter((id) => !taken.has(id)).map(named),
    zoomed: named(arrangement.zoomed),
    marks: Object.fromEntries([
      ...marks.filter(([id]) => !taken.has(id)),
      ...marks.filter(([id]) => names.has(id)).map(([id, mark]) => [names.get(id)!, mark] as const)
    ])
  })
}
