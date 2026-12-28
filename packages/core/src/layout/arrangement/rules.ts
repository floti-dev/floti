import { hostOf, isSessionOn, paneId, sessionRef, type SessionRef } from '../panes'
import { isSplit, neighbourAt, parentOf, type PaneEdge, type PaneNode } from '../tree'
import { LOCAL_HOST_KEY } from '../../hosts'
import { awayFromHome, backHome, homeOf, renamedHome, type HomeTree } from './home'
import {
  focusedPanel,
  frontOf,
  holdsPanel,
  isAside,
  isFloating,
  isRead,
  isSameSession,
  isTiled,
  marksOf,
  NO_TRAIL,
  panelIdOf,
  panelsOf,
  PLAIN_MARKS,
  settled,
  standingPanels,
  tabsOf,
  tiledPanels,
  TABS_MAX,
  TRAIL_MAX,
  withMarks,
  type Arrangement,
  type FloatingPanel,
  type FloatingWindow,
  type PanelMarks,
  type PanelRef,
  type Trail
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
  /** Whether it is a page of a plugin that keeps its pages in one panel of its own. */
  strip?: boolean
  /** The side of a panel that the person asked for it on. It goes there, wherever it would open or is. */
  at?: { beside: string; edge: PaneEdge } | null
  /** The panel it was asked for as a tab of, by any tab there. */
  into?: string | null
  /** Whether it was asked for as a panel of its own, and not as a tab. */
  apart?: boolean
}

/**
 * Opens a panel next to the session that made it.
 *
 * One on show already is focused where it is, and one set aside gets a place
 * again when it is to take the keyboard. What is read opens in the panel its
 * maker's things are read in: in its reused spot, in place of what was there,
 * until that is kept (`keepPanel`), and from then on as another tab. A panel
 * moved by hand is not that one any more; each maker has one of its own, and so
 * has a plugin that keeps its pages in one (`strip`), wherever that is. A
 * folder's tree that was kept stands by itself, and nothing covers it. What
 * the person is in is never taken from in front of them by one that does not
 * take the keyboard: it is kept, and the new one is a tab behind it.
 *
 * Anything else takes room from its maker's panels that no person placed, in
 * a stack below the last of them, or from the maker itself when it has none:
 * on its right when it has the full width, below it otherwise. So no panel
 * a person placed is moved or made smaller, unless it is the maker.
 */
export function openPanel(
  arrangement: Arrangement,
  ref: PanelRef,
  { maker = null, focus = true, keep = false, strip = false, at = null, into = null, apart = false }: OpenPanel = {}
): Arrangement {
  const there = panelIdOf(arrangement, ref)
  if (at !== null && isTiled(arrangement, at.beside)) return placeTab(arrangement, ref, at.beside, at.edge, maker)
  if (there !== null) {
    const kept = keep ? keepPanel(arrangement, there) : arrangement
    if (into !== null) return joinPanel(kept, there, into, { alone: true })
    return focus ? focusPanel(kept, there) : isInFront(kept, there) ? kept : bringTab(kept, there)
  }

  const id = paneId(ref)
  const spot = !keep && into === null && isRead(ref)
  const marks = { maker, spot, strip }
  const asked = into === null || !isRead(ref) ? null : frontOf(arrangement, into)
  const isAlone = !isRead(ref) || apart || (ref.kind === 'files' && keep)
  const home = asked ?? (isAlone ? null : strip ? stripPanel(arrangement, ref) : readingPanel(arrangement, maker))
  if (home === null || !tabsOf(arrangement, home).every(isRead)) {
    const base = spot && !strip ? outOfOldSpot(arrangement, maker) : arrangement
    const opened = settled(withMarks({ ...base, tiled: tileNextTo(base, ref, maker) }, id, { ...PLAIN_MARKS, ...marks }))
    return focus ? focusPanel(opened, id) : opened
  }

  const isInUse = isInFront(arrangement, home) && !focus
  const old = spot ? spotIn(arrangement, home, maker, strip) : null
  if (old !== null && !(isInUse && old === home)) {
    const replaced = replacePanel(arrangement, old, ref, marks)
    return focus ? focusPanel(replaced, id) : isInUse ? replaced : bringTab(replaced, id)
  }
  const opened = withTabs(old === null ? arrangement : keepPanel(arrangement, old), home, [ref], { [id]: { ...PLAIN_MARKS, ...marks } })
  return focus ? focusPanel(opened, id) : isInUse ? opened : bringTab(opened, id)
}

/** Whether panel `id` is in the panel with the keyboard, where a tab brought in front would take what is read away. */
function isInFront(arrangement: Arrangement, id: string): boolean {
  const focused = focusedPanel(arrangement)
  return focused !== null && paneId(focused) === frontOf(arrangement, id)
}

/** The tab in the panel with `front` that the next thing `maker` opens there takes the place of, or null. */
function spotIn(arrangement: Arrangement, front: string, maker: SessionRef | null, strip: boolean): string | null {
  const found = tabsOf(arrangement, front).find((ref) => {
    const marks = marksOf(arrangement, paneId(ref))
    return marks.spot && marks.strip === strip && (strip || isSameSession(marks.maker, maker))
  })
  return found === undefined ? null : paneId(found)
}

/** The panel in `maker`'s reused spot, or null. */
export function spotOf(arrangement: Arrangement, maker: SessionRef | null): string | null {
  for (const ref of standingPanels(arrangement)) {
    if (isTree(arrangement, ref)) continue
    const spot = spotIn(arrangement, paneId(ref), maker, false)
    if (spot !== null) return spot
  }
  return null
}

/** Whether this is in front of its panel to open things from, which are to stand beside it. */
const isTree = (arrangement: Arrangement, front: PanelRef): boolean => front.kind === 'files' && !marksOf(arrangement, paneId(front)).spot

/** Nothing left in `maker`'s reused spot, which a panel it does not open in may have behind a tree. */
const outOfOldSpot = (arrangement: Arrangement, maker: SessionRef | null): Arrangement =>
  standingPanels(arrangement).reduce((rest, ref) => {
    const spot = spotIn(rest, paneId(ref), maker, false)
    return spot === null ? rest : keepPanel(rest, spot)
  }, arrangement)

/**
 * The panel that what `maker` opens is read in, by its tab in front: the one
 * with its reused spot, else of those it opened something in and nobody moved
 * the one used last. Null for none.
 */
function readingPanel(arrangement: Arrangement, maker: SessionRef | null): string | null {
  const spot = spotOf(arrangement, maker)
  if (spot !== null) return frontOf(arrangement, spot)
  const fronts = tiledPanels(arrangement)
    .filter((ref) => !isTree(arrangement, ref))
    .map(paneId)
  const its = fronts.filter((front) =>
    tabsOf(arrangement, front).some((ref) => {
      const marks = marksOf(arrangement, paneId(ref))
      return isRead(ref) && !marks.strip && !marks.placed && isSameSession(marks.maker, maker)
    })
  )
  return arrangement.used.find((id) => its.includes(id)) ?? its.at(-1) ?? null
}

/** The panel a plugin keeps its pages in, by its tab in front, wherever that is. Null for none. */
function stripPanel(arrangement: Arrangement, page: PanelRef): string | null {
  const its = panelsOf(arrangement).find(
    (ref) =>
      ref.kind === 'plugin' &&
      page.kind === 'plugin' &&
      ref.plugin === page.plugin &&
      hostOf(ref) === hostOf(page) &&
      marksOf(arrangement, paneId(ref)).strip
  )
  return its === undefined ? null : frontOf(arrangement, paneId(its))
}

// ---------------------------------------------------------------------------
// Tabs
// ---------------------------------------------------------------------------

/** Where the panels set aside go back to, with every panel called what `name` says. */
const homesNamed = ({ homes }: Arrangement, name: (id: string) => string): Arrangement['homes'] =>
  Object.fromEntries(Object.entries(homes).map(([id, home]) => [name(id), renamedHome(home, name)]))

/** The panel with `front` holding `panels` as its tabs, `shown` of them in front, where it stands and as it was placed. */
function retabbed(arrangement: Arrangement, front: string, panels: readonly PanelRef[], shown: string): Arrangement {
  const at = panels.findIndex((ref) => paneId(ref) === shown)
  const ref = panels[at]!
  const here = (each: PanelRef): PanelRef => (paneId(each) === front ? ref : each)
  const { [front]: _, ...others } = arrangement.tabs
  return settled({
    ...arrangement,
    tiled: changePlaces(arrangement.tiled, here),
    floating: arrangement.floating.map((panel) => (paneId(panel.ref) === front ? { ...panel, ref } : panel)),
    aside: arrangement.aside.map(here),
    homes: homesNamed(arrangement, (id) => (id === front ? shown : id)),
    tabs: { ...others, [shown]: { before: panels.slice(0, at), after: panels.slice(at + 1) } },
    used: [...new Set(arrangement.used.map((id) => (id === front ? shown : id)))],
    zoomed: arrangement.zoomed === front ? shown : arrangement.zoomed,
    marks: {
      ...arrangement.marks,
      [shown]: { ...marksOf(arrangement, shown), placed: marksOf(arrangement, front).placed }
    }
  })
}

/** Tab `id` in front of its panel, which stays where it is. It takes no keyboard. */
export function bringTab(arrangement: Arrangement, id: string): Arrangement {
  const front = frontOf(arrangement, id)
  return front === null || front === id ? arrangement : retabbed(arrangement, front, tabsOf(arrangement, id), id)
}

/** `more` as tabs at the end of the panel with `front`, behind it, `marks` theirs. The oldest go where there are too many. */
function withTabs(arrangement: Arrangement, front: string, more: readonly PanelRef[], marks: Arrangement['marks']): Arrangement {
  const all = [...tabsOf(arrangement, front), ...more]
  let over = all.length - TABS_MAX
  const kept = all.filter((ref) => over <= 0 || paneId(ref) === front || over-- <= 0)
  return retabbed({ ...arrangement, marks: { ...arrangement.marks, ...marks } }, front, kept, front)
}

/**
 * Puts a panel among the tabs of the one that holds `target`, at their end and
 * in front: a panel dropped on another's header, with every tab it has, or a
 * tab `alone`. Only what is read is ever a tab.
 */
export function joinPanel(arrangement: Arrangement, id: string, target: string, { alone = false }: { alone?: boolean } = {}): Arrangement {
  const [from, front] = [frontOf(arrangement, id), frontOf(arrangement, target)]
  if (from === null || front === null) return arrangement
  if (from === front) return focusPanel(arrangement, id)
  if (![...tabsOf(arrangement, from), ...tabsOf(arrangement, front)].every(isRead)) return arrangement
  const isWhole = from === id && !alone
  const moved = tabsOf(arrangement, id).filter((ref) => isWhole || paneId(ref) === id)
  const marks = Object.fromEntries(
    moved.map((ref) => {
      const mark = marksOf(arrangement, paneId(ref))
      return [paneId(ref), { ...mark, spot: isWhole && mark.strip && mark.spot, strip: isWhole && mark.strip }]
    })
  )
  const rest = isWhole ? settled(withoutPanel(arrangement, id)) : closePanel(arrangement, id)
  return focusPanel(withTabs(unzoomed(rest), front, moved, marks), id)
}

/** `ref` where panel `id` stands, `marks` its own. */
function putInPlace(arrangement: Arrangement, id: string, ref: PanelRef, marks: PanelMarks): Arrangement {
  const front = frontOf(arrangement, id)
  if (front === null) return arrangement
  const tabs = tabsOf(arrangement, id).map((each) => (paneId(each) === id ? ref : each))
  return retabbed(withMarks(arrangement, paneId(ref), marks), front, tabs, front === id ? paneId(ref) : front)
}

// ---------------------------------------------------------------------------
// Back and forward
// ---------------------------------------------------------------------------

export type TrailWay = 'back' | 'forward'

/** What a trail keeps of something that leaves, or null: no web page that says no address. */
function trailed(ref: PanelRef): PanelRef | null {
  return !isRead(ref) || (ref.kind === 'browser' && ref.address === undefined) ? null : ref
}

/** The trail of what takes the place of `left`: nothing is ahead of it any more. */
function trailPast(trail: Trail, left: PanelRef): Trail {
  const entry = trailed(left)
  return { behind: (entry === null ? [...trail.behind] : [entry, ...trail.behind]).slice(0, TRAIL_MAX), ahead: [] }
}

const panelAt = (arrangement: Arrangement, id: string): PanelRef | undefined => panelsOf(arrangement).find((ref) => paneId(ref) === id)

/** `ref` where panel `id` stands, which is behind it from now on. */
function replacePanel(arrangement: Arrangement, id: string, ref: PanelRef, marks: Pick<PanelMarks, 'maker' | 'spot' | 'strip'>): Arrangement {
  const trail = trailPast(marksOf(arrangement, id).trail, panelAt(arrangement, id)!)
  return putInPlace(arrangement, id, ref, { ...PLAIN_MARKS, ...marks, trail })
}

/** Whether something in a trail is on show already, in a panel of its own or as a tab. A trail goes past it. */
const isHere = (arrangement: Arrangement, entry: PanelRef): boolean =>
  !(entry.kind === 'browser' && entry.page === undefined) && holdsPanel(arrangement, paneId(entry))

/** How many things panel `id` can go back and forward to. */
export function trailLengths(arrangement: Arrangement, id: string): Record<TrailWay, number> {
  const { behind, ahead } = marksOf(arrangement, id).trail
  const count = (entries: readonly PanelRef[]): number => entries.filter((entry) => !isHere(arrangement, entry)).length
  return { back: count(behind), forward: count(ahead) }
}

/** What panel `id` goes to on this way, or null when there is nothing. */
export function nextOnTrail(arrangement: Arrangement, id: string, way: TrailWay): PanelRef | null {
  const { behind, ahead } = marksOf(arrangement, id).trail
  return (way === 'back' ? behind : ahead).find((entry) => !isHere(arrangement, entry)) ?? null
}

/**
 * Panel `id` one step along its trail: what was there before stands in its
 * place again, and what stood there is on the other side. `as` is that thing
 * as it was opened again, for a web page, whose number is another each time.
 * It stays kept, placed and in the reused spot as it was.
 */
function stepped(arrangement: Arrangement, id: string, way: TrailWay, as?: PanelRef): Arrangement {
  const here = panelAt(arrangement, id)
  const entry = nextOnTrail(arrangement, id, way)
  if (here === undefined || entry === null) return arrangement
  const marks = marksOf(arrangement, id)
  const [from, to] = way === 'back' ? [marks.trail.behind, marks.trail.ahead] : [marks.trail.ahead, marks.trail.behind]
  const at = from.indexOf(entry)
  const left = trailed(here)
  const passed = [...from.slice(0, at).reverse(), ...(left === null ? [] : [left]), ...to]
  const [near, far] = [from.slice(at + 1), passed.slice(0, TRAIL_MAX - (from.length - at - 1))]
  const trail: Trail = way === 'back' ? { behind: near, ahead: far } : { behind: far, ahead: near }

  const ref = as ?? entry
  const next = putInPlace(arrangement, id, ref, { ...marks, listed: false, trail })
  const focused = focusedPanel(arrangement)
  return focused !== null && paneId(focused) === id ? focusPanel(next, paneId(ref)) : next
}

export const goBack = (arrangement: Arrangement, id: string, as?: PanelRef): Arrangement => stepped(arrangement, id, 'back', as)
export const goForward = (arrangement: Arrangement, id: string, as?: PanelRef): Arrangement => stepped(arrangement, id, 'forward', as)

/** Every trail without the web pages in it: the user cleared the browsing history. */
export function forgetWebPages(arrangement: Arrangement): Arrangement {
  const isOther = ({ kind }: PanelRef): boolean => kind !== 'browser'
  return Object.entries(arrangement.marks).reduce((now, [id, { trail }]) => {
    if ([...trail.behind, ...trail.ahead].every(isOther)) return now
    return withMarks(now, id, { trail: { behind: trail.behind.filter(isOther), ahead: trail.ahead.filter(isOther) } })
  }, arrangement)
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

/** Where every panel in `tiled` stands, and where those set aside would. */
const homeWithAll = ({ aside, homes }: Arrangement, tiled: Tiled): HomeTree | null =>
  homeOf(
    aside.reduce((all, ref) => {
      const home = homes[paneId(ref)]
      return (home === undefined ? null : backHome(all, ref, home)) ?? all
    }, tiled)
  )

/**
 * Sets a panel aside, with what it shows running on: its place goes to the
 * others, or to `instead`, one that stands here already or none. The last one
 * standing stays. It is kept, so nothing takes its place among those set aside
 * either, but the pages of a plugin with a panel of its own still open there.
 * The focus stays where it was, and that of the panel set aside goes to
 * `instead`, or to the panel used before it.
 */
export function setAside(arrangement: Arrangement, id: string, instead: string | null = null): Arrangement {
  const ref = tiledPanels(arrangement).find((each) => paneId(each) === id)
  if (ref === undefined || tiledPanels(arrangement).length < 2) return arrangement
  const next = tiledPanels(arrangement).find((each) => paneId(each) === instead)
  const before = next === undefined || instead === null ? arrangement.tiled : untile(arrangement, instead)
  const home = homeWithAll(arrangement, before)
  const without =
    next === undefined || instead === null
      ? { ...arrangement, tiled: awayFromHome(before, id, home) }
      : {
          ...arrangement,
          tiled: changePlaces(before, (each) => (each === ref ? next : each)),
          zoomed: arrangement.zoomed === id ? instead : arrangement.zoomed
        }
  const aside = settled({
    ...without,
    aside: [ref, ...without.aside],
    homes: home === null ? without.homes : { ...without.homes, [id]: home },
    marks: { ...without.marks, ...outOfSpot(arrangement, id) }
  })
  const focused = focusedPanel(arrangement)
  const usedBefore = aside.used.find((each) => isTiled(aside, each)) ?? null
  const stays = focused !== null && paneId(focused) !== id ? paneId(focused) : (instead ?? usedBefore)
  const now = focusedPanel(aside)
  return stays === null || (now !== null && paneId(now) === stays) ? aside : focusPanel(aside, stays)
}

/** Sets every tiled panel aside but `id`, which has the keyboard. */
export function setOthersAside(arrangement: Arrangement, id: string): Arrangement {
  if (!isTiled(arrangement, id) || tiledPanels(arrangement).length < 2) return arrangement
  const others = tiledPanels(arrangement).map(paneId).filter((each) => each !== id)
  return others.reduce((rest, each) => setAside(rest, each), focusPanel(unzoomed(arrangement), id))
}

/** The marks of the panel that holds `id` with nothing to take the place of its tabs, but where a plugin keeps its pages. */
const outOfSpot = (arrangement: Arrangement, id: string): Arrangement['marks'] =>
  Object.fromEntries(
    tabsOf(arrangement, id).map((ref) => {
      const mark = marksOf(arrangement, paneId(ref))
      return [paneId(ref), { ...mark, spot: mark.strip && mark.spot }]
    })
  )

/** Takes a panel out of its maker's reused spot, so nothing takes its place. */
export function keepPanel(arrangement: Arrangement, id: string): Arrangement {
  return marksOf(arrangement, id).spot
    ? withMarks(arrangement, id, { spot: false })
    : arrangement
}

/**
 * The arrangement of `ref`, with `ref` in it: a session whose own panel was
 * closed is shown again on the left when it is asked for, and one set aside
 * where it stood.
 */
export function withOwnPanel(arrangement: Arrangement, ref: PanelRef): Arrangement {
  if (isAside(arrangement, paneId(ref))) return focusPanel(arrangement, paneId(ref))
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
 * leaves the reused spot and nothing that opens takes room from it. Its tabs
 * come with it, but a tab behind another comes alone.
 */
export function placePanel(
  arrangement: Arrangement,
  ref: PanelRef,
  target: string | null,
  edge: PaneEdge,
  maker: SessionRef | null = null
): Arrangement {
  const there = panelIdOf(arrangement, ref)
  if (there !== null && frontOf(arrangement, there) !== there) return placeTab(arrangement, ref, target, edge, maker)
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
    { ...marks, placed: true }
  )
  return focusPanel(settled({ ...placed, marks: { ...placed.marks, ...outOfSpot(placed, id) } }), id)
}

/** `placePanel` for one tab: it leaves the others where they are, and is a panel of its own. `target` may be the panel it was in. */
export function placeTab(
  arrangement: Arrangement,
  ref: PanelRef,
  target: string | null,
  edge: PaneEdge,
  maker: SessionRef | null = null
): Arrangement {
  const id = panelIdOf(arrangement, ref)
  const others = id === null ? [] : tabsOf(arrangement, id).filter((each) => paneId(each) !== id)
  if (id === null || others.length === 0) return placePanel(arrangement, ref, target, edge, maker)
  const marks = marksOf(arrangement, id)
  const rest = closePanel(arrangement, id)
  const isOwn = target !== null && frontOf(arrangement, target) === frontOf(arrangement, id)
  const beside = isOwn ? frontOf(rest, paneId(others[0]!)) : target
  const placed = placePanel(rest, panelAt(arrangement, id)!, beside, edge)
  return placed === rest ? arrangement : withMarks(placed, id, { ...marks, spot: false, strip: false, placed: true })
}

/** The split at `path` given new shares: a divider let go. */
export function resizePanels(arrangement: Arrangement, path: readonly number[], sizes: readonly number[]): Arrangement {
  const tiled = resizeTiled(arrangement.tiled, path, sizes)
  return tiled === arrangement.tiled ? arrangement : { ...arrangement, tiled }
}

/** Gives a tiled panel the keyboard, in front of its tabs, and its place back when it was set aside. Another panel's zoom ends. One in a window of its own has no part in it. */
export function focusPanel(arrangement: Arrangement, id: string): Arrangement {
  const focused = withFocus(bringTab(arrangement, id), id)
  return focused.used[0] === id || !isTiled(focused, id)
    ? focused
    : { ...focused, used: [id, ...focused.used.filter((each) => each !== id)] }
}

function withFocus(arrangement: Arrangement, id: string): Arrangement {
  const away = arrangement.aside.find((ref) => paneId(ref) === id)
  if (away !== undefined) {
    const rest = { ...arrangement, aside: arrangement.aside.filter((ref) => ref !== away) }
    const home = arrangement.homes[id]
    const back = home === undefined ? null : backHome(rest.tiled, away, home)
    return withFocus(settled({ ...rest, tiled: back ?? tileNextTo(rest, away, marksOf(arrangement, id).maker) }), id)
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
  const shown = id === null ? after : bringTab(after, id)
  const place = id === null ? undefined : tiledPlace(shown.tiled, id)
  return id === null || place === undefined || (shown === after && place.id === after.tiled.focused)
    ? after
    : { ...shown, tiled: { ...shown.tiled, focused: place.id }, used: [id, ...shown.used.filter((each) => each !== id)] }
}

/**
 * Takes a panel out of the arrangement. What it showed goes on: a closed panel
 * ends nothing. A tab in front hands its place to the next one, or to the one
 * before it when it was the last.
 */
export function closePanel(arrangement: Arrangement, id: string): Arrangement {
  const front = frontOf(arrangement, id)
  if (front === null) return arrangement
  const tabs = tabsOf(arrangement, id)
  const at = tabs.findIndex((ref) => paneId(ref) === id)
  const left = tabs.filter((_, index) => index !== at)
  const next = left[at] ?? left[at - 1]
  return next === undefined
    ? settled(withoutPanel(arrangement, id))
    : retabbed(arrangement, front, left, front === id ? paneId(next) : front)
}

/** Without the panel that has `id` in front, its tabs with it. */
const withoutPanel = (arrangement: Arrangement, id: string): Arrangement => ({
  ...arrangement,
  aside: arrangement.aside.filter((ref) => paneId(ref) !== id),
  tiled: isAside(arrangement, id) ? arrangement.tiled : untile(arrangement, id),
  floating: arrangement.floating.filter((panel) => paneId(panel.ref) !== id)
})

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
 * beside it closes up, and says where it goes back to. Its tabs go with it,
 * but a tab behind another goes alone. One set aside goes back to where it
 * stood before that.
 */
export function floatPanel(arrangement: Arrangement, id: string, window: FloatingWindow | null = null): Arrangement {
  const front = frontOf(arrangement, id)
  if (front !== null && front !== id) return floatTab(arrangement, id, window)
  if (isFloating(arrangement, id)) {
    if (window === null) return arrangement
    const floating = arrangement.floating.map((panel) => (paneId(panel.ref) === id ? { ...panel, window } : panel))
    return { ...arrangement, floating }
  }
  const standing = isAside(arrangement, id) ? focusPanel(arrangement, id) : arrangement
  const ref = tiledPlace(standing.tiled, id)?.ref
  if (ref === undefined) return arrangement

  const home = standsBeside(standing, id)
  const out = {
    ...arrangement,
    tiled: untile(arrangement, id),
    floating: [...arrangement.floating, { ref, window, home }],
    zoomed: null,
    marks: { ...arrangement.marks, ...outOfSpot(arrangement, id) }
  }
  return settled(withMarks(out, id, { placed: true }))
}

/** `floatPanel` for one tab, which leaves the others where they are. */
export function floatTab(arrangement: Arrangement, id: string, window: FloatingWindow | null = null): Arrangement {
  const front = frontOf(arrangement, id)
  if (front === null || tabsOf(arrangement, id).length < 2) return floatPanel(arrangement, id, window)
  const alone = placeTab(arrangement, panelAt(arrangement, id)!, isTiled(arrangement, front) ? front : null, 'right')
  return floatPanel(alone, id, window)
}

/**
 * Puts a panel that is out in a window back among the tiled ones: where it
 * stood, or next to its maker when what it stood beside has gone. One that
 * left the arrangement empty was all of it, and stands on the left of what was
 * opened since.
 */
export function dockPanel(arrangement: Arrangement, id: string): Arrangement {
  const front = frontOf(arrangement, id)
  const panel = arrangement.floating.find((each) => paneId(each.ref) === front)
  if (panel === undefined) return arrangement
  const { home, ref } = panel
  const beside = home === null ? undefined : tiledPlace(arrangement.tiled, frontOf(arrangement, home.beside) ?? home.beside)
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

/** The arrangement without the panels whose thing is gone, as `exists` says, on show or in a trail. A web page in a trail can be opened again. */
export function dropGone(arrangement: Arrangement, exists: (ref: PanelRef) => boolean): Arrangement {
  const left = panelsOf(arrangement)
    .filter((ref) => !exists(ref))
    .reduce((rest, ref) => closePanel(rest, paneId(ref)), arrangement)
  const stays = (ref: PanelRef): boolean => ref.kind === 'browser' || exists(ref)
  return Object.entries(left.marks).reduce((rest, [id, { trail }]) => {
    if (trail === NO_TRAIL || (trail.behind.every(stays) && trail.ahead.every(stays))) return rest
    return withMarks(rest, id, { trail: { behind: trail.behind.filter(stays), ahead: trail.ahead.filter(stays) } })
  }, left)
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
  const tabs = Object.fromEntries(
    Object.entries(arrangement.tabs).map(([id, { before, after }]) => [id, { before: before.map(refreshed), after: after.map(refreshed) }])
  )
  return changed ? { ...arrangement, tiled, floating, aside, tabs } : arrangement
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
    homes: homesNamed(arrangement, named),
    tabs: arrangement.tabs,
    used: arrangement.used.filter((id) => !taken.has(id)).map(named),
    zoomed: named(arrangement.zoomed),
    marks: Object.fromEntries([
      ...marks.filter(([id]) => !taken.has(id)),
      ...marks.filter(([id]) => names.has(id)).map(([id, mark]) => [names.get(id)!, mark] as const)
    ])
  })
}
