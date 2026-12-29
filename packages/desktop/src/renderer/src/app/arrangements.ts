import {
  arrangementOf,
  bringTab,
  closePanel,
  dropGone,
  EMPTY_ARRANGEMENT,
  frontOf,
  focusPanel,
  focusStays,
  hasPanel,
  isAside,
  holdsPanel,
  focusedPanel,
  keepPanel,
  marksOf,
  hostOf,
  openPanel,
  paneId,
  panelIdOf,
  panelsOf,
  renumbered,
  replaceSessions,
  sessionInFocus,
  sessionRef,
  tabsOf,
  tiledPanels,
  withOwnPanel,
  type Arrangement,
  type FloatingWindow,
  type OpenPanel,
  type PageRef,
  type PanelRef,
  type PaneRef,
  type SessionRef
} from '@floti/core/types'

export type { PageRef }

/**
 * The arrangements this window holds, which of them is on show, and the page
 * over it.
 *
 * Each belongs to a session, to a group, or to neither: what was opened with
 * nothing on show, one for each host. One is held from the first time it is shown. Held and on show
 * are two things: what is held is open, so its plugin pages keep their frames
 * and its web pages stay, and what is on show is drawn, focused and measured.
 */
export interface Arrangements {
  /** By key: the `paneId` of the session it belongs to, its `groupKey`, or its host's `looseKey`. */
  readonly all: ReadonlyMap<string, HeldArrangement>
  /** The key of the one on show, or null when there is none. */
  readonly shown: string | null
  /** The page over it, or null. */
  readonly page: PageRef | null
  /** The keys of those held, the one shown last first. */
  readonly recent: readonly string[]
}

export interface HeldArrangement {
  /** The session it belongs to, or null for none. */
  readonly session: SessionRef | null
  /** The group it belongs to, by its host's id of it. */
  readonly group?: string | undefined
  readonly host: string
  readonly arrangement: Arrangement
  /** A session was put beside its own, and the host has not made their group yet (`groups/together.ts`). */
  readonly coming?: Coming | undefined
}

export interface Coming {
  /** The panels that came with it, by `paneId`: they go again if the host makes no group. */
  readonly came: readonly string[]
  /** Whether the person did it here, and is asked for the group's name. */
  readonly names: boolean
}

/** The groups a session is in, as this window knows them. */
export interface GroupsKnown {
  /** Those its host lists it in, in the person's order. `usedAt` is when each was last on show before this run. */
  of: (session: SessionRef) => ReadonlyArray<{ group: string; usedAt: number | null }>
  /** A group's arrangement while the window does not hold it, brought to what its host lists. */
  leftOf: (host: string, group: string) => Arrangement
}

export const NO_GROUPS: GroupsKnown = { of: () => [], leftOf: () => EMPTY_ARRANGEMENT }

export const NO_ARRANGEMENTS: Arrangements = { all: new Map(), shown: null, page: null, recent: [] }

/** How many arrangements keep their terminals and streams beside the one on show: those used last. */
export const KEPT_LIVE = 8

export const looseKey = (host: string): string => `loose:${host}`

export const groupKey = (host: string, group: string): string => `group:${host}:${group}`

/** Every panel of these arrangements once. */
function panelsIn(held: Iterable<HeldArrangement>): PanelRef[] {
  const panels = new Map<string, PanelRef>()
  for (const { arrangement } of held) {
    for (const ref of panelsOf(arrangement)) if (!panels.has(paneId(ref))) panels.set(paneId(ref), ref)
  }
  return [...panels.values()]
}

export const arrangementOnShow = ({ all, shown }: Arrangements): Arrangement =>
  (shown === null ? undefined : all.get(shown)?.arrangement) ?? EMPTY_ARRANGEMENT

/** Every panel held, on show or not. */
export const heldPanels = ({ all }: Arrangements): PanelRef[] => panelsIn(all.values())

/** A panel out in a window of its own. */
export interface OutPanel {
  /** Its `paneId`. */
  readonly id: string
  readonly ref: PanelRef
  /** Where the window is, or null while it has not said. */
  readonly window: FloatingWindow | null
  /** The arrangement it belongs to. */
  readonly key: string
}

/** Every panel that is out in a window, whichever arrangement is on show. One that is out of two has one window: that of the one shown last. */
export function panelsOut({ all, recent }: Arrangements): OutPanel[] {
  const out = new Map<string, OutPanel>()
  for (const key of recent) {
    for (const { ref, window } of all.get(key)?.arrangement.floating ?? []) {
      const id = paneId(ref)
      if (!out.has(id)) out.set(id, { id, ref, window, key })
    }
  }
  return [...out.values()]
}

/** The panel out in a window that `id` is a tab of, if there is one. */
const outWith = (window: Arrangements, id: string): OutPanel | undefined =>
  panelsOut(window).find((panel) => frontOf(window.all.get(panel.key)!.arrangement, id) === panel.id)

export const panelIsOut = (window: Arrangements, id: string): boolean => outWith(window, id) !== undefined

/** Tab `id` in front in the window of its own that it is in. */
function bringOut(window: Arrangements, id: string): Arrangements {
  const out = outWith(window, id)
  return out === undefined || out.id === id ? window : changeAt(window, out.key, (now) => bringTab(now, id))
}

/**
 * The panel out in a window that `ref` opens in, wherever it is asked for: it
 * is there already, or it is the page of a plugin that keeps its pages there.
 */
export function opensOut(window: Arrangements, ref: PanelRef, strip = false): OutPanel | undefined {
  const there = outWith(window, paneId(ref))
  if (there !== undefined || !strip || ref.kind !== 'plugin') return there
  return panelsOut(window).find(({ id, key }) => {
    const { arrangement } = window.all.get(key)!
    return tabsOf(arrangement, id).some((tab) => tab.kind === 'plugin' && tab.plugin === ref.plugin && marksOf(arrangement, paneId(tab)).strip)
  })
}

/** Whether a panel is seen in its window alone: what else `arrangement` has stands in windows too, and this one stays on what it shows. */
function isSeenApart(window: Arrangements, id: string, arrangement: Arrangement | undefined): boolean {
  const out = new Set(panelsOut(window).map((panel) => panel.id))
  return window.shown !== null && panelIsOut(window, id) && tiledPanels(arrangement ?? EMPTY_ARRANGEMENT).every((ref) => out.has(paneId(ref)))
}

/** Holds an arrangement that is not on show, as the last run left it. */
export function hold(window: Arrangements, key: string, held: HeldArrangement): Arrangements {
  if (window.all.has(key)) return window
  const arrangement = renumbered(held.arrangement, freeId(window.all))
  return { ...window, all: new Map(window.all).set(key, { ...held, arrangement }), recent: [...window.recent, key] }
}

/** The panels whose terminals and streams are kept: those of the arrangement on show, of the ones used last, and in windows. */
export const livePanels = (window: Arrangements): PanelRef[] => {
  const panels = panelsIn(window.recent.slice(0, KEPT_LIVE + 1).flatMap((key) => window.all.get(key) ?? []))
  return [...panels, ...panelsOut(window).flatMap(({ id, ref }) => (isHeld(panels, id) ? [] : [ref]))]
}

const focusedId = (arrangement: Arrangement): string | null => {
  const ref = focusedPanel(arrangement)
  return ref === null ? null : paneId(ref)
}

export const isHeld = (panels: readonly PaneRef[], id: string): boolean => panels.some((ref) => paneId(ref) === id)

/** The number no panel of any arrangement has had. */
export const freeId = (all: Arrangements['all']): number =>
  Math.max(1, ...[...all.values()].map(({ arrangement }) => arrangement.tiled.nextId))

/** The arrangement, with the next panel it opens numbered past every other's: a panel is drawn and measured by its number. */
export const numbering = (arrangement: Arrangement, next: number): Arrangement =>
  arrangement.tiled.nextId >= next ? arrangement : { ...arrangement, tiled: { ...arrangement.tiled, nextId: next } }

/** Puts an arrangement on show, as `change` leaves it; `made` is what it is when it is not held yet. */
function show(
  window: Arrangements,
  key: string,
  made: () => HeldArrangement,
  change: (arrangement: Arrangement) => Arrangement
): Arrangements {
  const next = freeId(window.all)
  const held = window.all.get(key)
  const { arrangement, ...whose } = held ?? made()
  const now = change(held === undefined ? renumbered(arrangement, next) : numbering(arrangement, next))
  return {
    all: new Map(window.all).set(key, { ...whose, arrangement: now }),
    shown: key,
    page: null,
    recent: [key, ...window.recent.filter((each) => each !== key)]
  }
}

/**
 * The arrangement `kept` for `session`, with the session in it. One it had
 * under another number, before a restart, is the first session in it that
 * nobody opened and that is not there any more: this one takes its place.
 */
export function takenUp(kept: Arrangement, session: SessionRef, exists: (ref: PanelRef) => boolean): Arrangement {
  if (panelIdOf(kept, session) !== null) return kept
  const host = hostOf(session)
  const before = panelsOf(kept).find(
    (ref): ref is SessionRef =>
      ref.kind === 'session' && hostOf(ref) === host && kept.marks[paneId(ref)]?.maker === null && !exists(ref)
  )
  return before === undefined ? kept : replaceSessions(kept, new Map([[before.id, session.id]]), host)
}

/** Whether a session stands in this arrangement or is minimized in it. */
const hasSession = (arrangement: Arrangement, id: string): boolean => hasPanel(arrangement, id) || isAside(arrangement, id)

/**
 * The group a session is gone to in: of those it is in, the one used last. Null
 * where it is in none. What the window holds of a group comes before what the
 * host lists, which says a change later.
 */
export function groupFor(window: Arrangements, session: SessionRef, groups: GroupsKnown): { host: string; group: string } | null {
  const [host, id] = [hostOf(session), paneId(session)]
  const key = window.recent.find((each) => {
    const held = window.all.get(each)
    return held?.group !== undefined && holdsPanel(held.arrangement, id)
  })
  const group = key === undefined ? undefined : window.all.get(key)!.group
  if (group !== undefined) return { host, group }
  const [last] = groups
    .of(session)
    .filter((each) => !window.all.has(groupKey(host, each.group)))
    .sort((a, b) => (b.usedAt ?? 0) - (a.usedAt ?? 0))
  return last === undefined ? null : { host, group: last.group }
}

/** Shows a group with the keyboard in panel `id` of it, brought back if it was minimized. */
export function showInGroup(window: Arrangements, host: string, group: string, ref: PanelRef, { leftOf }: Pick<GroupsKnown, 'leftOf'>): Arrangements {
  const id = paneId(ref)
  const key = groupKey(host, group)
  const kept = window.all.get(key)?.arrangement ?? leftOf(host, group)
  if (isSeenApart(window, id, kept)) return bringOut(window, id)
  return showGroup(window, host, group, kept, (now) => (holdsPanel(now, id) ? focusPanel(now, id) : openPanel(now, ref, { keep: true })))
}

/**
 * Shows a session: where it is, when what is on show has it already, brought
 * back if it was minimized there, else in the group of it used last
 * (`groupFor`), else in its own arrangement as it was left. `kept` is what the
 * last run left of that. One in a window of its own, with nothing else to show
 * here, changes nothing.
 */
export function showSession(window: Arrangements, session: SessionRef, kept?: Arrangement, groups: GroupsKnown = NO_GROUPS): Arrangements {
  const id = paneId(session)
  if (hasSession(arrangementOnShow(window), id)) return changeOnShow(closePage(window), (now) => focusPanel(now, id))
  const at = groupFor(window, session, groups)
  if (at !== null) return showInGroup(window, at.host, at.group, session, groups)
  if (isSeenApart(window, id, window.all.get(id)?.arrangement ?? kept)) return window
  return show(
    window,
    id,
    () => ({ session, host: hostOf(session), arrangement: kept ?? arrangementOf(session) }),
    (now) => focusPanel(withOwnPanel(now, session), id)
  )
}

/** Shows a session's arrangement as the last run left it: with its own panel minimized, if it was. */
export const showAsLeft = (window: Arrangements, session: SessionRef, kept?: Arrangement): Arrangements =>
  kept !== undefined && isAside(kept, paneId(session))
    ? show(window, paneId(session), () => ({ session, host: hostOf(session), arrangement: kept }), (now) => now)
    : showSession(window, session, kept)

/**
 * What is open beside `session` in `own`, its own arrangement, wherever that
 * stands: docked, in a window of its own or set aside. Without what is gone.
 */
export function besideSession(
  own: Arrangement,
  session: SessionRef,
  exists: (ref: PanelRef) => boolean,
  mayReturn: (ref: PanelRef) => boolean = () => false
): PanelRef[] {
  const id = paneId(session)
  return panelsOf(takenUp(own, session, exists)).filter((ref) => paneId(ref) !== id && (exists(ref) || mayReturn(ref)))
}

/**
 * Shows a session's own arrangement with panel `id` of it in front, though
 * the session is on show in another. One in a window of its own, with nothing
 * else to show here, changes nothing.
 */
export function showPanelOf(window: Arrangements, session: SessionRef, id: string, kept?: Arrangement): Arrangements {
  const key = paneId(session)
  if (isSeenApart(window, id, window.all.get(key)?.arrangement ?? kept)) return bringOut(window, id)
  return show(
    window,
    key,
    () => ({ session, host: hostOf(session), arrangement: kept ?? arrangementOf(session) }),
    (now) => focusPanel(withOwnPanel(now, session), id)
  )
}

/** Shows the arrangement that holds panel `id`, the one on show before any other and then the one used last. */
export function showHolding(window: Arrangements, id: string): Arrangements {
  const key = window.recent.find((each) => holdsPanel(window.all.get(each)?.arrangement ?? EMPTY_ARRANGEMENT, id))
  if (key === undefined) return window
  if (isSeenApart(window, id, window.all.get(key)?.arrangement)) return bringOut(window, id)
  return show(window, key, () => window.all.get(key)!, (now) => focusPanel(now, id))
}

/** Shows an arrangement that is held, with the keyboard in panel `id` where one is given. */
export function showHeld(window: Arrangements, key: string, id?: string): Arrangements {
  const held = window.all.get(key)
  return held === undefined ? window : show(window, key, () => held, (now) => (id === undefined ? now : focusPanel(now, id)))
}

/**
 * An arrangement put back as `held` has it, with the keyboard where it is. A
 * panel its host was told is closed counts as a new one, or it would close again.
 */
export function putBack(window: Arrangements, key: string, held: HeldArrangement): Arrangements {
  const now = window.all.get(key)?.arrangement
  const marks = Object.fromEntries(
    Object.entries(held.arrangement.marks).map(([id, mark]) => [id, { ...mark, listed: now?.marks[id]?.listed ?? false }])
  )
  const before = { ...held.arrangement, marks }
  if (now === undefined) return hold(window, key, { ...held, arrangement: before })
  const back = focusStays(now, numbering(before, freeId(window.all)))
  const arrangement = back.zoomed === focusedId(back) ? back : { ...back, zoomed: null }
  return { ...window, all: new Map(window.all).set(key, { ...held, arrangement }) }
}

/** Shows what is open on `host` with no session, as `kept` has it, with the keyboard in panel `id` where one is given. */
export const showLoose = (window: Arrangements, host: string, kept: Arrangement, id?: string): Arrangements =>
  id !== undefined && isSeenApart(window, id, window.all.get(looseKey(host))?.arrangement ?? kept)
    ? bringOut(window, id)
    : show(window, looseKey(host), () => ({ session: null, host, arrangement: kept }), (now) => (id === undefined ? now : focusPanel(now, id)))

/** Closes a panel that is open on `host` with no session, on show or not. `kept` is what the last run left there. */
export function closeLoose(window: Arrangements, host: string, kept: Arrangement, id: string): Arrangements {
  const key = looseKey(host)
  const held: Arrangements = window.all.has(key)
    ? window
    : {
        ...window,
        all: new Map(window.all).set(key, { session: null, host, arrangement: renumbered(kept, freeId(window.all)) }),
        recent: [...window.recent, key]
      }
  return changeAt(held, key, (now) => closePanel(now, id))
}

/** Lets go of what was open on `host` with no session. */
export const withoutLoose = (window: Arrangements, host: string): Arrangements => without(window, looseKey(host))

/** Lets go of an arrangement. It ends nothing, and the one used last before it comes on show. */
export function without(window: Arrangements, key: string): Arrangements {
  const all = new Map(window.all)
  if (!all.delete(key)) return window
  const recent = window.recent.filter((each) => each !== key)
  return { ...window, all, recent, shown: window.shown === key ? (recent[0] ?? null) : window.shown }
}

/** Shows a group as it was left. `made` is what it is while this window has not held it, and `settle` brings it to what its host lists. */
export const showGroup = (
  window: Arrangements,
  host: string,
  group: string,
  made: Arrangement,
  settle: (arrangement: Arrangement) => Arrangement
): Arrangements => show(window, groupKey(host, group), () => ({ session: null, host, group, arrangement: made }), settle)

/** Changes the arrangement with this key, on show or not. */
export function changeAt(window: Arrangements, key: string, op: (arrangement: Arrangement) => Arrangement): Arrangements {
  const held = window.all.get(key)
  if (held === undefined) return window
  const before = numbering(held.arrangement, freeId(window.all))
  const arrangement = op(before)
  return arrangement === before ? window : { ...window, all: new Map(window.all).set(key, { ...held, arrangement }) }
}

/** Shows a child beside the session that started it: a panel of the arrangement on show when either is there, else of `parent`'s own. */
export function showChild(window: Arrangements, child: SessionRef, parent: SessionRef, kept?: Arrangement, groups: GroupsKnown = NO_GROUPS): Arrangements {
  if (panelIsOut(window, paneId(child))) return window
  const front = arrangementOnShow(window)
  const isHere = [child, parent].some((ref) => hasSession(front, paneId(ref)))
  // Its own place, though the parent is in a window: the child stands here.
  const apart = isHere ? undefined : panelsOut(window).find(({ id }) => id === paneId(parent))
  const at = isHere
    ? window
    : apart === undefined
      ? showSession(window, parent, kept, groups)
      : show(window, apart.key, () => window.all.get(apart.key)!, (same) => same)
  return changeOnShow(closePage(at), (now) => openPanel(now, child, { maker: parent }))
}

export interface OpenHere extends OpenPanel {
  /** The host whose arrangement without a session it opens in when none is on show. */
  host: string
  /** What the last run left of that one. */
  loose?: Arrangement | undefined
  /** The panel in a window of its own that asked: it opens beside the others of that one's arrangement, for its session. */
  from?: OutPanel | undefined
}

/**
 * Opens a panel in the arrangement on show, for the session in focus unless
 * `maker` says whose it is. One in a window of its own stays there, in front
 * of the other tabs when it is to take the keyboard.
 */
export function openHere(window: Arrangements, ref: PanelRef, { host, loose, from, ...how }: OpenHere): Arrangements {
  const out = opensOut(window, ref, how.strip)
  if (out !== undefined) {
    if (how.focus === false && out.id !== paneId(ref) && panelIsOut(window, paneId(ref))) return window
    return changeAt(window, out.key, (now) => openPanel(now, ref, { maker: marksOf(now, out.id).maker, ...how, at: null }))
  }
  const makerIn = (now: Arrangement): SessionRef | null =>
    from === undefined ? sessionInFocus(now) : from.ref.kind === 'session' ? from.ref : marksOf(now, from.id).maker
  const open = (now: Arrangement): Arrangement => openPanel(now, ref, { maker: makerIn(now), ...how })
  const next = show(
    window,
    from?.key ?? window.shown ?? looseKey(host),
    () => ({ session: null, host, arrangement: loose ?? EMPTY_ARRANGEMENT }),
    open
  )
  // What does not take the keyboard does not close the page someone is on either.
  return how.focus === false ? { ...next, page: window.page } : next
}

/** Where a session is: the key of its arrangement, and its group while the window does not hold that yet. */
export interface PlaceOf {
  key: string
  group?: string
}

/**
 * The arrangement a session is in, on show or not: the one on show, else the
 * group of it used last, else its own or another it was opened in, or that of
 * the nearest it was started by. `line` is the session and those, nearest first.
 */
export function placeOf(window: Arrangements, line: readonly SessionRef[], groups: GroupsKnown = NO_GROUPS): PlaceOf | undefined {
  for (const session of line) {
    const id = paneId(session)
    if (window.shown !== null && holdsPanel(arrangementOnShow(window), id)) return { key: window.shown }
    const at = groupFor(window, session, groups)
    if (at !== null) return { key: groupKey(at.host, at.group), group: at.group }
    const key = window.recent.find((each) => holdsPanel(window.all.get(each)?.arrangement ?? EMPTY_ARRANGEMENT, id))
    if (key !== undefined) return { key }
  }
  return undefined
}

/** Whether what opens for a session (`openFor`) is seen at once: its arrangement is on show, with no page over it. */
export const isOnShowFor = (window: Arrangements, line: readonly SessionRef[], groups?: GroupsKnown): boolean =>
  window.page === null && window.shown !== null && placeOf(window, line, groups)?.key === window.shown

/**
 * Opens a panel for the session that asked, in the arrangement it is in, on
 * show or not, with the keyboard left where it is. `line` is that session and
 * those it was started by, nearest first; where none of them is in an
 * arrangement yet, the last one's is held from now on, as `kept` has it. With
 * `strip`, a plugin's page goes in the one panel its plugin has for its pages.
 */
export function openFor(
  window: Arrangements,
  ref: PanelRef,
  line: readonly SessionRef[],
  kept?: Arrangement,
  groups: GroupsKnown = NO_GROUPS,
  strip = false
): Arrangements {
  const [maker] = line
  const root = line.at(-1)
  if (maker === undefined || root === undefined || panelIsOut(window, paneId(ref))) return window
  const { key, group } = placeOf(window, line, groups) ?? { key: paneId(root) }
  const host = hostOf(root)
  const held = hold(
    window,
    key,
    group === undefined
      ? { session: root, host, arrangement: kept ?? arrangementOf(root) }
      : { session: null, host, group, arrangement: window.all.has(key) ? EMPTY_ARRANGEMENT : groups.leftOf(host, group) }
  )
  return changeAt(held, key, (now) => openPanel(now, ref, { maker, focus: false, strip }))
}

/** Opens a web page beside page `from`, which opened it and stays, wherever that is. */
export function openFromPage(window: Arrangements, ref: PanelRef, from: string, focus: boolean): Arrangements {
  const key = window.recent.find((each) => holdsPanel(window.all.get(each)?.arrangement ?? EMPTY_ARRANGEMENT, from))
  const held = key === undefined ? undefined : window.all.get(key)
  if (key === undefined || held === undefined) return window
  const now = keepPanel(numbering(held.arrangement, freeId(window.all)), from)
  const arrangement = openPanel(now, ref, { maker: marksOf(now, from).maker, focus: focus && focusedId(now) === from })
  return { ...window, all: new Map(window.all).set(key, { ...held, arrangement }) }
}

export const openPage = (window: Arrangements, page: PageRef): Arrangements => ({ ...window, page })
export const closePage = (window: Arrangements): Arrangements => (window.page === null ? window : { ...window, page: null })

/** Changes the arrangement on show, if there is one. */
export function changeOnShow(window: Arrangements, op: (arrangement: Arrangement) => Arrangement): Arrangements {
  return window.shown === null ? window : changeAt(window, window.shown, op)
}

/** Changes every arrangement held, for what is true of a panel wherever it is. */
export function changeHeld(window: Arrangements, op: (arrangement: Arrangement) => Arrangement): Arrangements {
  let next = freeId(window.all)
  let isSame = true
  const all = new Map<string, HeldArrangement>()
  for (const [key, held] of window.all) {
    const now = numbering(held.arrangement, next)
    const arrangement = op(now)
    next = Math.max(next, arrangement.tiled.nextId)
    all.set(key, arrangement === now ? held : { ...held, arrangement })
    if (arrangement !== now) isSame = false
  }
  return isSame ? window : { ...window, all }
}

/** Closes a panel wherever it is: what it showed is gone. */
export const closeEverywhere = (window: Arrangements, id: string): Arrangements =>
  changeHeld(window, (arrangement) => closePanel(arrangement, id))

/**
 * Each session in `pairs` (row ids on `host`, from the one that ended to the
 * one that took it up) in the place of the ended one, its arrangement with it.
 */
export function sessionsReplaced(window: Arrangements, pairs: ReadonlyMap<number, number>, host: string): Arrangements {
  if (pairs.size === 0) return window
  const swaps = new Map([...pairs].map(([from, to]) => [paneId(sessionRef(from, host)), sessionRef(to, host)]))
  const renamed = (key: string): string => {
    const to = window.all.has(key) ? swaps.get(key) : undefined
    return to === undefined ? key : paneId(to)
  }
  const { all, shown, recent } = changeHeld(window, (arrangement) => replaceSessions(arrangement, pairs, host))
  // The arrangement of the one that ended is the one that stays, over any made for the new one meanwhile.
  const [moving, staying] = [[...all].filter(([key]) => swaps.has(key)), [...all].filter(([key]) => !swaps.has(key))]
  return {
    ...window,
    all: new Map([...staying, ...moving.map(([key, held]) => [renamed(key), { ...held, session: swaps.get(key)! }] as const)]),
    shown: shown === null ? null : renamed(shown),
    recent: [...new Set(recent.map(renamed))]
  }
}

/**
 * The window as it can be drawn: without the panels and the page whose thing
 * is gone, and without the arrangements that leaves empty. One whose session
 * is gone stays only while it is on show, for what else is in it. In place of
 * the one on show comes the one used last before it. A group's stays for as
 * long as there is the group, with panels or without.
 */
export function settledWindow(
  window: Arrangements,
  exists: (ref: PaneRef) => boolean,
  hasGroup: (host: string, group: string) => boolean = () => true
): Arrangements {
  let isSame = true
  const all = new Map<string, HeldArrangement>()
  for (const [key, held] of window.all) {
    const arrangement = dropGone(held.arrangement, exists)
    const isKept =
      held.group !== undefined
        ? hasGroup(held.host, held.group)
        : panelsOf(arrangement).length > 0 && (key === window.shown || held.session === null || exists(held.session))
    if (isKept) all.set(key, arrangement === held.arrangement ? held : { ...held, arrangement })
    if (!isKept || arrangement !== held.arrangement) isSame = false
  }
  const page = window.page !== null && exists(window.page) ? window.page : null
  if (isSame && page === window.page) return window
  const recent = window.recent.filter((key) => all.has(key))
  const shown = window.shown !== null && all.has(window.shown) ? window.shown : (recent[0] ?? null)
  return { all, shown, page, recent }
}
