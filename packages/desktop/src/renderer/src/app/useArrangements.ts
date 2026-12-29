import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import {
  closePanel,
  dropGone,
  EMPTY_ARRANGEMENT,
  holdsPanel,
  hostOf,
  LOOSE_OWNER,
  marksOf,
  OPEN_BEFORE_OWNER,
  paneId,
  panelsOf,
  placePanel,
  sessionRef,
  type Arrangement,
  type PaneEdge,
  type PanelRef,
  type ParentOf,
  type PaneRef,
  type SessionRef,
  type TerminalRef
} from '@floti/core/types'
import {
  arrangementOnShow,
  changeAt,
  changeHeld,
  changeOnShow,
  closeLoose,
  groupKey,
  heldPanels,
  hold,
  isOnShowFor,
  isHeld,
  livePanels,
  looseKey,
  NO_ARRANGEMENTS,
  openFor,
  openHere,
  opensOut,
  panelIsOut,
  panelsOut,
  sessionsReplaced,
  settledWindow,
  showChild,
  showGroup,
  showHolding,
  showInGroup,
  showLoose,
  showPanelOf,
  showAsLeft,
  showSession,
  takenUp,
  withoutLoose,
  type Arrangements,
  type GroupsKnown,
  type HeldArrangement,
  type OpenHere,
  type OutPanel,
  type PageRef
} from './arrangements'
import { desktop } from './bridge'
import { broughtIn, cameApart, dissolved, givenBack, groupMade, inStep, takenBack, takenOut, withMembersOwn, type Kin, type Leaving } from './groups/together'
import { createKeptArrangements, groupOfOwner, groupOwner, keptName, ownerName, type EarlierTabs } from './keptArrangements'
import { fitted, type PanelRoom } from './panels/panelRoom'

export interface ArrangementsDeps {
  /** Whether what a panel or a page shows still exists. */
  exists: (ref: PaneRef) => boolean
  /** Whether what is gone may still come back, as a session the restore offer has: it keeps its place. */
  mayReturn?: ((ref: PaneRef) => boolean) | undefined
  /** Whether the host of an arrangement has told all that says what of it is still there: until then it is not saved. */
  hasTold?: ((held: HeldArrangement) => boolean) | undefined
  /** Whether a host has a group, true while it has not said. */
  hasGroup?: ((host: string, group: string) => boolean) | undefined
  /** The groups a session's host lists it in, in the person's order. */
  groupsOf?: ((session: SessionRef) => readonly string[]) | undefined
  /** A group's arrangement brought to what its host lists. */
  settleGroup?: ((host: string, group: string, arrangement: Arrangement) => Arrangement) | undefined
  /** The session that started another. */
  parentOf?: ParentOf | undefined
  /** What a session's arrangement is kept by (`ownerName`). */
  ownerOf: (session: SessionRef) => string
  /** The session an owner on a host is now, or null while there is none. */
  sessionOf: (host: string, owner: string) => SessionRef | null
  /** The tabs an earlier build left, once it is known which of their sessions are there. Null until then. */
  earlier: EarlierTabs | null
  /** The room there is for panels, or null while it is not laid out. */
  roomOf?: (() => PanelRoom | null) | undefined
  /** Brings the window of a panel that is out in one to the front. */
  raise?: ((id: string) => void) | undefined
  /** The panel in whose own window somebody is, by its `paneId`, or null while they are in none. */
  windowInFront?: (() => string | null) | undefined
}

export interface ArrangementsState {
  /** The arrangement that is drawn, empty when there is none. */
  onShow: Arrangement
  /** What is on show, by its key: it changes when another arrangement comes. Null for none. */
  shown: string | null
  /** The page over it, or null. */
  page: PageRef | null
  /** The host of what is on show, or null when there is none. */
  host: string | null
  /** The session what is on show belongs to, or null for a group's and for what was opened with none. */
  session: SessionRef | null
  /** The group on show, by its host's id of it, or null. */
  group: string | null
  /** The groups held, on show or not, by key. */
  groups: ReadonlyMap<string, { host: string; group: string; arrangement: Arrangement }>
  /** What a group was left as here, by the last run or this one, or undefined. */
  groupLeft: (host: string, group: string) => Arrangement | undefined
  /** When a group's or a session's arrangement was last used before this run, by its owner (`ownerOf`, `groupOwner`), or null where that is not known. */
  usedBefore: (host: string, owner: string) => number | null
  /** The tabs an earlier build left with no session, by their host, until they are opened: a group (`OPEN_BEFORE`). */
  openBefore: ReadonlyMap<string, Arrangement>
  /** What is open with no session, by its host: held by this window, or as the last run left it. */
  loose: ReadonlyMap<string, Arrangement>
  /** The terminals that stand in an arrangement as a session's, held or not, each with the session. */
  terminalsOfSessions: ReadonlyArray<{ ref: TerminalRef; maker: SessionRef }>
  /** Every panel of every arrangement: what plugin frames, web pages and whatever ends one are read from. */
  held: readonly PanelRef[]
  /** The panels in windows of their own, whichever arrangement is on show. */
  out: readonly OutPanel[]
  /** The window as it was drawn last, for what is asked outside a render. */
  now: () => Arrangements
  /** What the last run left of a session's arrangement, or undefined. */
  leftOf: (session: SessionRef) => Arrangement | undefined
  /** A session's own arrangement, held or as the last run left it for `owner` (`ownerOf`). It is only looked at. */
  ownOf: (session: SessionRef, owner: string) => Arrangement | undefined
  /** An arrangement that is held, by its key. */
  at: (key: string) => Arrangement
  /** Those of the arrangements whose terminals and streams are kept (`KEPT_LIVE`). */
  live: readonly PanelRef[]
  /** False until what the last run left is read and the first session is on show, if there is one to show. */
  settled: boolean
  /** Changes the window. Two changes in one event compose. */
  change: (op: (window: Arrangements) => Arrangements) => void
  /** Changes the arrangement on show. */
  commit: (op: (arrangement: Arrangement) => Arrangement) => void
  /** Changes every arrangement held: a panel renamed, replaced or gone wherever it is. */
  commitHeld: (op: (arrangement: Arrangement) => Arrangement) => void
  /** Changes the arrangement with this key, on show or not. */
  commitAt: (key: string, op: (arrangement: Arrangement) => Arrangement) => void
  /** Shows a group as it was left, brought to what its host lists by `settle`, or with the keyboard in panel `ref` of it. */
  showGroup: (host: string, group: string, settle: (arrangement: Arrangement) => Arrangement, ref?: PanelRef) => void
  /** The arrangements held, by key. */
  all: Arrangements['all']
  /** Puts a panel beside another of the arrangement on show. A session brings what it has open (`broughtIn`). */
  place: (ref: PanelRef, beside: string | null, edge: PaneEdge) => void
  /** Makes the arrangement with this key that of a group its host has made (`groupMade`). */
  makeGroup: (key: string, group: string) => void
  /** Takes what came into it out again, where its host makes no group of these sessions (`cameApart`). */
  comeApart: (key: string, asked: readonly SessionRef[]) => void
  /** Has what a group's sessions have of their own in it (`withMembersOwn`), once its host has said who they are. */
  bringOwn: (key: string) => void
  /** Takes a session out of the group with this key (`takenOut`). */
  takeOut: (key: string, session: SessionRef, leaving: Leaving) => void
  /** Lets go of a group, each session with its own again (`dissolved`). */
  dissolve: (key: string) => void
  /** Gives each session, or these, what was opened for it in a group that went elsewhere, or that it left there (`givenBack`). */
  giveBack: (group: Arrangement, sessions?: SessionRef[]) => void
  /** Puts the arrangements with these keys back as they were (`takenBack`). */
  takeBack: (was: Arrangements, keys: readonly string[]) => void
  /** What a session's place is found by (`placeOf`), and what goes with it as it comes and goes. */
  known: GroupsKnown
  kin: Kin
  /** Shows what is open on a host with no session, with the keyboard in panel `id` where one is given. */
  showLoose: (host: string, id?: string) => void
  /** Closes one panel of it, on show or not. True when it stands in no other arrangement. */
  closeLoose: (host: string, id: string) => boolean
  /** Closes a panel of the arrangement with this key, on show or not. True when it stands in no other. */
  closeAt: (key: string, id: string) => boolean
  /** Lets go of it. It ends nothing. */
  removeLoose: (host: string) => void
  /** Shows a session, in its arrangement as it was left. Here and below, one that is out in a window has that come to the front. */
  show: (session: SessionRef) => void
  /** Shows a session's own arrangement with panel `id` of it in front. */
  showPanelOf: (session: SessionRef, id: string) => void
  /** Shows a child beside the session that started it. */
  showBeside: (child: SessionRef, parent: SessionRef) => void
  /** Opens a panel in the arrangement on show. */
  open: (ref: PanelRef, how: Omit<OpenHere, 'loose' | 'from'>) => void
  /** Opens a panel for the first of these sessions, which the others started, wherever that one is (`openFor`). */
  openFor: (ref: PanelRef, line: readonly SessionRef[], strip?: boolean) => void
  /** Whether what opens for these sessions is seen at once (`isOnShowFor`). */
  isOnShowFor: (line: readonly SessionRef[]) => boolean
  /** Puts sessions in the place of the ones they took up, by row id on one host. */
  replace: (pairs: ReadonlyMap<number, number>, host: string) => void
  /** Shows the session used last, if nothing is on show, or `other` where none of those is there. */
  showLast: (other: SessionRef | null) => void
  /** Shows the arrangement that holds panel `id`, with the keyboard in it. False when none does. */
  reveal: (id: string) => boolean
}

/** How long the panels stand still before they are kept: a divider let go is a change, and each write is a round trip. */
export const SAVE_PANES_MS = 500

/** An owner on a host whose arrangement the window has held, and the session it was held for. */
interface Had {
  host: string
  owner: string
  name: string
  session: SessionRef | null
}

/** It with what tells it from the others: a session that took up another has its owner name. */
const hadAs = (host: string, owner: string, session: SessionRef | null): [string, Had] => {
  const name = keptName(host, owner)
  return [`${name}${session === null ? '' : paneId(session)}`, { host, owner, name, session }]
}

const never = (): boolean => false
const always = (): boolean => true

/** Whether a panel stays: what it shows exists, or may come back. */
const staysBy =
  ({ exists, mayReturn = never }: Pick<ArrangementsDeps, 'exists' | 'mayReturn'>) =>
  (ref: PaneRef): boolean =>
    exists(ref) || mayReturn(ref)

/**
 * The window with a place for every panel drawn: what is on show is brought to
 * the room there is when it comes there or its panels change, and not as the
 * window is sized, which would lose what a person arranged.
 */
function roomy(before: Arrangements, after: Arrangements, roomOf: ArrangementsDeps['roomOf']): Arrangements {
  if (after.shown === null) return after
  const was = before.all.get(after.shown)?.arrangement
  const now = after.all.get(after.shown)?.arrangement
  if (now === undefined || (before.shown === after.shown && was?.tiled.root === now.tiled.root)) return after
  const room = roomOf?.() ?? null
  return room === null ? after : changeOnShow(after, () => fitted(now, was ?? now, room, after.all.get(after.shown!)!.session))
}

/**
 * The one place that holds the window's arrangements, which is on show and the
 * page over it, and that keeps them on this device.
 *
 * Every change is a functional update settled against the latest of what
 * exists, read through a ref, because a launch resolves long after the render
 * that started it.
 */
export function useArrangements(deps: ArrangementsDeps): ArrangementsState {
  const { exists, mayReturn, hasTold = always, hasGroup, ownerOf, sessionOf, earlier } = deps
  const stays = useMemo(() => staysBy({ exists, mayReturn }), [exists, mayReturn])
  const [arranged, setArranged] = useState<Arrangements>(NO_ARRANGEMENTS)
  const window = useMemo(() => settledWindow(arranged, stays, hasGroup), [arranged, stays, hasGroup])
  const [kept] = useState(() => createKeptArrangements(desktop))
  const [stage, setStage] = useState<'reading' | 'tabs' | 'read'>('reading')
  /** Whether the session used last is to be shown, and what is when there is none. */
  const [wantsLast, setWantsLast] = useState<{ other: SessionRef | null } | null>({ other: null })

  const latest = useRef(deps)
  const drawn = useRef(window)
  useLayoutEffect(() => {
    latest.current = deps
    drawn.current = window
  })
  const now = useCallback(() => drawn.current, [])

  /** What the last run left of a session's arrangement, with the session in it. */
  const left = useCallback(
    (session: SessionRef): Arrangement | undefined => {
      const arrangement = kept.ofSession(session, latest.current.ownerOf(session))
      return arrangement === undefined ? undefined : takenUp(arrangement, session, latest.current.exists)
    },
    [kept]
  )
  const kin = useMemo(
    (): Kin => ({
      parentOf: (session) => latest.current.parentOf?.(session),
      leftOf: left,
      groupLeftOf: (host, group) => kept.get(host, groupOwner(group))
    }),
    [kept, left]
  )
  const change = useCallback((op: (window: Arrangements) => Arrangements) => {
    setArranged((current) => {
      const before = settledWindow(current, staysBy(latest.current), latest.current.hasGroup)
      return roomy(before, inStep(before, op(before), kin), latest.current.roomOf)
    })
  }, [kin])
  const commit = useCallback(
    (op: (arrangement: Arrangement) => Arrangement) => change((current) => changeOnShow(current, op)),
    [change]
  )
  const commitHeld = useCallback(
    (op: (arrangement: Arrangement) => Arrangement) => change((current) => changeHeld(current, op)),
    [change]
  )

  const commitAt = useCallback(
    (key: string, op: (arrangement: Arrangement) => Arrangement) => change((current) => changeAt(current, key, op)),
    [change]
  )
  /** Brings the window of a panel that is out in one to the front. */
  const raiseLatest = useCallback((id: string) => {
    if (panelIsOut(drawn.current, id)) latest.current.raise?.(id)
  }, [])
  const showGroupHere = useCallback(
    (host: string, group: string, settle: (arrangement: Arrangement) => Arrangement, ref?: PanelRef) => {
      setWantsLast(null)
      const made = kept.get(host, groupOwner(group)) ?? EMPTY_ARRANGEMENT
      change((current) =>
        ref === undefined ? showGroup(current, host, group, made, settle) : showInGroup(current, host, group, ref, { leftOf: () => settle(made) })
      )
      if (ref !== undefined) raiseLatest(paneId(ref))
    },
    [change, kept, raiseLatest]
  )

  const out = useMemo(() => panelsOut(window), [window])
  /** Brings a panel's window to the front, when it is out in one. */
  const raise = useCallback(
    (id: string) => {
      if (panelIsOut(window, id)) latest.current.raise?.(id)
    },
    [window]
  )

  /** What the last run left open on a host with no session, opened since the tabs went or not. */
  const looseLeft = useCallback((host: string) => kept.get(host, LOOSE_OWNER) ?? kept.get(host, OPEN_BEFORE_OWNER), [kept])
  const forgetLoose = useCallback(
    (host: string) => {
      kept.forget(host, OPEN_BEFORE_OWNER)
      kept.forget(host, LOOSE_OWNER)
    },
    [kept]
  )
  const showLooseHere = useCallback(
    (host: string, id?: string) => {
      setWantsLast(null)
      const made = looseLeft(host)
      change((current) => showLoose(current, host, made ?? EMPTY_ARRANGEMENT, id))
      if (id !== undefined) raise(id)
    },
    [change, looseLeft, raise]
  )
  const closeLooseHere = useCallback(
    (host: string, id: string) => {
      const made = looseLeft(host)
      change((current) => closeLoose(current, host, made ?? EMPTY_ARRANGEMENT, id))
      return ![...window.all].some(([key, { arrangement }]) => key !== looseKey(host) && holdsPanel(arrangement, id))
    },
    [change, looseLeft, window.all]
  )
  const ownerOfHeld = useCallback(
    ({ session, group }: HeldArrangement): string =>
      group !== undefined ? groupOwner(group) : session === null ? LOOSE_OWNER : ownerOf(session),
    [ownerOf]
  )
  /**
   * What this window has held or let go of, by owner and session. What was kept
   * there is over: what is held is saved a moment later, and nothing is drawn
   * again once it is, so what is on show has to win over it.
   */
  const [had, setHad] = useState<ReadonlyMap<string, Had>>(new Map())
  const hadNow = [...window.all.values()].flatMap((held) => {
    const owner = ownerOfHeld(held)
    // What was open before there were panels is opened as what has no session.
    return (owner === LOOSE_OWNER ? [owner, OPEN_BEFORE_OWNER] : [owner]).map((each) => hadAs(held.host, each, held.session))
  })
  const newlyHad = hadNow.filter(([key]) => !had.has(key))
  if (newlyHad.length > 0) setHad(new Map([...had, ...newlyHad]))
  /** The names of those that are over. One whose session is gone is not: what was kept is there for the one that takes it up. */
  const over = useMemo(
    () => new Set([...had.values()].flatMap(({ name, session }) => (session === null || exists(session) ? [name] : []))),
    [had, exists]
  )
  const removeLoose = useCallback(
    (host: string) => {
      forgetLoose(host)
      setHad((had) => new Map([...had, hadAs(host, LOOSE_OWNER, null), hadAs(host, OPEN_BEFORE_OWNER, null)]))
      change((current) => withoutLoose(current, host))
    },
    [change, forgetLoose]
  )

  const known = useMemo(
    (): GroupsKnown => ({
      of: (session) => (latest.current.groupsOf?.(session) ?? []).map((group) => ({ group, usedAt: kept.usedAt(hostOf(session), groupOwner(group)) })),
      leftOf: (host, group) => {
        const arrangement = kept.get(host, groupOwner(group)) ?? EMPTY_ARRANGEMENT
        return latest.current.settleGroup?.(host, group, arrangement) ?? arrangement
      }
    }),
    [kept]
  )
  const closeAt = useCallback(
    (key: string, id: string) => {
      const closed = (all: Arrangements): Arrangements => changeAt(all, key, (arrangement) => closePanel(arrangement, id))
      change(closed)
      const after = inStep(window, closed(window), kin)
      return !heldPanels(after).some((ref) => paneId(ref) === id)
    },
    [change, window, kin]
  )
  const place = useCallback(
    (ref: PanelRef, beside: string | null, edge: PaneEdge) =>
      change((current) => {
        const now = changeOnShow(current, (arrangement) => placePanel(arrangement, ref, beside, edge))
        return ref.kind === 'session' && now.shown !== null ? broughtIn(current, now, now.shown, ref, kin, true) : now
      }),
    [change, kin]
  )
  const makeGroup = useCallback(
    (key: string, group: string) =>
      change((current) => {
        const host = current.all.get(key)?.host
        return groupMade(current, key, group, kin, host === undefined ? undefined : kept.get(host, groupOwner(group)))
      }),
    [change, kept, kin]
  )
  const comeApart = useCallback(
    (key: string, asked: readonly SessionRef[]) => change((current) => cameApart(current, key, asked)),
    [change]
  )
  const bringOwn = useCallback((key: string) => change((current) => withMembersOwn(current, key, kin)), [change, kin])
  const takeOut = useCallback(
    (key: string, session: SessionRef, leaving: Leaving) => change((current) => takenOut(current, key, session, kin, leaving)),
    [change, kin]
  )
  const dissolve = useCallback((key: string) => change((current) => dissolved(current, key, kin)), [change, kin])
  const giveBack = useCallback(
    (group: Arrangement, sessions?: SessionRef[]) => change((current) => givenBack(current, group, kin, sessions)),
    [change, kin]
  )
  const takeBack = useCallback(
    (was: Arrangements, keys: readonly string[]) => change((current) => takenBack(current, was, keys)),
    [change]
  )
  const show = useCallback(
    (session: SessionRef) => {
      setWantsLast(null)
      const arrangement = left(session)
      change((current) => showSession(current, session, arrangement, known))
      raise(paneId(session))
    },
    [change, left, raise, known]
  )
  const showPanel = useCallback(
    (session: SessionRef, id: string) => {
      setWantsLast(null)
      const arrangement = left(session)
      change((current) => showPanelOf(current, session, id, arrangement))
      raise(id)
    },
    [change, left, raise]
  )
  const showBeside = useCallback(
    (child: SessionRef, parent: SessionRef) => {
      setWantsLast(null)
      const arrangement = left(parent)
      change((current) => showChild(current, child, parent, arrangement, known))
      raise(paneId(child))
    },
    [change, left, raise, known]
  )
  const open = useCallback(
    (ref: PanelRef, how: Omit<OpenHere, 'loose' | 'from'>) => {
      setWantsLast(null)
      const loose = looseLeft(how.host)
      const inFront = latest.current.windowInFront?.() ?? null
      const from = out.find(({ id }) => id === inFront)
      const isAway = opensOut(window, ref, how.strip) !== undefined
      change((current) => {
        const next = openHere(current, ref, { ...how, loose, from })
        const key = from?.key ?? next.shown
        return ref.kind === 'session' && key !== null ? broughtIn(current, next, key, ref, kin, true) : next
      })
      if (isAway && how.focus !== false) latest.current.raise?.(paneId(ref))
    },
    [change, looseLeft, out, window, kin]
  )
  const openForSession = useCallback(
    (ref: PanelRef, line: readonly SessionRef[], strip?: boolean) => {
      const root = line.at(-1)
      const arrangement = root === undefined ? undefined : left(root)
      change((current) => openFor(current, ref, line, arrangement, known, strip))
    },
    [change, left, known]
  )
  const replace = useCallback(
    (pairs: ReadonlyMap<number, number>, host: string) => {
      kept.replace(pairs, host)
      // They run already, and a change in the same event must not take them for gone before a render has them.
      const cameBack = new Set([...pairs.values()].map((id) => paneId(sessionRef(id, host))))
      const { exists: existed } = latest.current
      latest.current = { ...latest.current, exists: (ref) => cameBack.has(paneId(ref)) || existed(ref) }
      change((current) => sessionsReplaced(current, pairs, host))
    },
    [change, kept]
  )

  useEffect(() => {
    kept.read().then(
      (hasTabs) => setStage(hasTabs ? 'tabs' : 'read'),
      (error: unknown) => console.warn(`arrangements: ${(error as Error).message}`)
    )
  }, [kept])

  const isBringing = useRef(false)
  useEffect(() => {
    if (stage !== 'tabs' || earlier === null || earlier.isWaiting === true || isBringing.current) return
    isBringing.current = true
    kept.bringOver(earlier).then(
      (page) => {
        if (page !== null) change((current) => (current.page === null ? { ...current, page } : current))
        setStage('read')
      },
      (error: unknown) => {
        console.warn(`arrangements: ${(error as Error).message}`)
        setStage('read')
      }
    )
  }, [stage, earlier, kept, change])

  // Which sessions there are is known once `earlier` is: the first one shown is the one used last that still is.
  const isReady = stage === 'read' && earlier !== null
  const showFirst = useCallback(() => {
    setWantsLast(null)
    if (window.shown !== null) return
    for (const { host, owner } of kept.owners()) {
      if (owner === OPEN_BEFORE_OWNER || owner === LOOSE_OWNER) {
        const loose = kept.get(host, owner)
        if (loose === undefined || settledWindow(showLoose(NO_ARRANGEMENTS, host, loose), stays).shown === null) continue
        change((current) => showLoose(current, host, loose))
        return
      }
      const group = groupOfOwner(owner)
      if (group !== null) {
        if (hasGroup?.(host, group) === false) continue
        change((current) => ({ ...showGroup(current, host, group, kept.get(host, owner) ?? EMPTY_ARRANGEMENT, (same) => same), page: current.page }))
        return
      }
      const session = sessionOf(host, owner)
      if (session === null) continue
      // It was put in a group since, on another device: it is gone to there, as from anywhere.
      if (known.of(session).length > 0) {
        change((current) => ({ ...showSession(current, session, undefined, known), page: current.page }))
        return
      }
      const arrangement = left(session)
      // A page that is there already stays over it.
      change((current) => ({ ...showAsLeft(current, session, arrangement), page: current.page }))
      return
    }
    if (wantsLast?.other != null) show(wantsLast.other)
  }, [wantsLast, window.shown, kept, stays, hasGroup, sessionOf, change, left, show, known])
  useEffect(() => {
    if (!isReady || wantsLast === null) return undefined
    // After this commit and before it is painted, so that neither an empty window nor two renders in a row are seen.
    let isCurrent = true
    queueMicrotask(() => {
      if (isCurrent) showFirst()
    })
    return () => {
      isCurrent = false
    }
  }, [isReady, wantsLast, showFirst])

  /** What the last run left with panels in windows, by its owner, until its session or group is there to be held. */
  const [apart, setApart] = useState<ReadonlyArray<{ host: string; owner: string }> | null>(null)
  if (isReady && apart === null) setApart(kept.owners().filter(({ host, owner }) => (kept.get(host, owner)?.floating.length ?? 0) > 0))
  /** Those of them that are held, once each: one that is closed later stays closed. */
  const taken = useRef(new Set<object>())
  useEffect(() => {
    const found = (apart ?? []).filter((each) => !taken.current.has(each)).flatMap((each): Array<{ each: typeof each; key: string; held: HeldArrangement }> => {
      const { host, owner } = each
      const group = groupOfOwner(owner)
      if (group !== null || owner === LOOSE_OWNER) {
        const key = group === null ? looseKey(host) : groupKey(host, group)
        return [{ each, key, held: { session: null, host, arrangement: kept.get(host, owner)!, ...(group !== null && { group }) } }]
      }
      const session = sessionOf(host, owner)
      const arrangement = session === null ? undefined : left(session)
      return session === null || arrangement === undefined ? [] : [{ each, key: paneId(session), held: { session, host, arrangement } }]
    })
    if (found.length === 0) return
    // Behind what is on show, so that their windows open and nothing here changes.
    change((current) => found.reduce((window, { key, held }) => hold(window, key, held), current))
    for (const { each } of found) taken.current.add(each)
  }, [apart, kept, sessionOf, left, change])

  /** The owners as one string: what a session does changes `ownerOf` several times a minute, and its name hardly ever. */
  const owners = [...window.all.values()].map((one) => `${String(hasTold(one))} ${ownerOfHeld(one)}`).join('\n')
  const keeping = useRef({ window, ownerOfHeld, hasTold })
  useLayoutEffect(() => {
    keeping.current = { window, ownerOfHeld, hasTold }
  })
  useEffect(() => {
    if (stage !== 'read') return undefined
    const timer = setTimeout(() => {
      kept.save(keeping.current.window, keeping.current.ownerOfHeld, keeping.current.hasTold)
      // Opened, and written as what is open there with no session: it is a group no more.
      for (const host of kept.onHosts(LOOSE_OWNER).keys()) kept.forget(host, OPEN_BEFORE_OWNER)
    }, SAVE_PANES_MS)
    return () => clearTimeout(timer)
  }, [stage, window.all, window.shown, owners, kept])
  useEffect(() => {
    if (stage !== 'read' || hasGroup === undefined) return
    // Whose a panel is, and what a session has, is known once its host has said which it has.
    const isKnown = (host: string): boolean => hasTold({ session: null, host, arrangement: EMPTY_ARRANGEMENT })
    for (const { host, owner, arrangement } of kept.dropGroups((host, group) => hasGroup(host, group) || !isKnown(host))) {
      // One this window held has given back what it had.
      if (!over.has(keptName(host, owner))) giveBack(arrangement)
    }
  }, [stage, hasGroup, hasTold, kept, over, giveBack])

  // Its last panel closed, there is nothing left to show there again.
  useEffect(() => {
    for (const { host, owner } of had.values()) {
      if (owner !== LOOSE_OWNER || window.all.has(looseKey(host))) continue
      if (latest.current.hasTold?.({ session: null, host, arrangement: EMPTY_ARRANGEMENT }) !== false) forgetLoose(host)
    }
  }, [had, window.all, forgetLoose])
  // So with a session's. One let go of with its session gone, or before its host has told, keeps what was kept.
  const heldBefore = useRef(window.all)
  useEffect(() => {
    const before = heldBefore.current
    heldBefore.current = window.all
    const { exists, hasTold, ownerOf } = latest.current
    const stillHeld = new Set([...window.all.values()].map((held) => keptName(held.host, ownerOfHeld(held))))
    for (const [key, held] of before) {
      const { session, host } = held
      if (window.all.has(key) || session === null || !exists(session) || hasTold?.(held) === false) continue
      // By its row too: it may not have been saved since its conversation was learned.
      for (const owner of [ownerOf(session), ownerName(session.id, null)]) {
        if (!stillHeld.has(keptName(host, owner))) kept.forget(host, owner)
      }
    }
  }, [window.all, ownerOfHeld, kept])
  const { loose, openBefore } = useMemo(() => {
    const leftTo = (owner: string) => (stage === 'read' ? [...kept.onHosts(owner)].filter(([host]) => !over.has(keptName(host, owner))) : [])
    const held = [...window.all].flatMap(([key, { host, arrangement }]) => (key === looseKey(host) ? [[host, arrangement] as const] : []))
    const there = (all: ReadonlyArray<readonly [string, Arrangement]>) =>
      new Map(all.map(([host, arrangement]) => [host, dropGone(arrangement, stays)] as const).filter(([, arrangement]) => panelsOf(arrangement).length > 0))
    const loose = there([...leftTo(LOOSE_OWNER), ...held])
    return { loose, openBefore: there(leftTo(OPEN_BEFORE_OWNER).filter(([host]) => !loose.has(host))) }
  }, [stage, kept, over, window.all, stays])
  const terminalsOfSessions = useMemo(() => {
    const left = stage === 'read' ? kept.allBut(over) : []
    return [...[...window.all.values()].map(({ arrangement }) => arrangement), ...left].flatMap((arrangement) =>
      panelsOf(arrangement).flatMap((ref) => {
        const { maker } = marksOf(arrangement, paneId(ref))
        return ref.kind === 'terminal' && maker !== null ? [{ ref, maker }] : []
      })
    )
  }, [stage, kept, over, window.all])
  const groupLeft = useCallback((host: string, group: string) => kept.get(host, groupOwner(group)), [kept])

  const ownOf = useCallback(
    (session: SessionRef, owner: string) =>
      window.all.get(paneId(session))?.arrangement ??
      (stage === 'read' ? (kept.get(hostOf(session), owner) ?? kept.get(hostOf(session), ownerName(session.id, null))) : undefined),
    [stage, kept, window.all]
  )

  const showLast = useCallback((other: SessionRef | null) => setWantsLast({ other }), [])
  const reveal = useCallback(
    (id: string) => {
      change((current) => showHolding(current, id))
      raise(id)
      return isHeld(heldPanels(window), id)
    },
    [change, window, raise]
  )
  const groups = useMemo(
    () => new Map([...window.all].flatMap(([key, { host, group, arrangement }]) => (group === undefined ? [] : [[key, { host, group, arrangement }] as const]))),
    [window.all]
  )
  const onShow = window.shown === null ? undefined : window.all.get(window.shown)
  return useMemo(
    () => ({
      onShow: arrangementOnShow(window),
      shown: window.shown,
      page: window.page,
      host: onShow?.host ?? null,
      session: onShow?.session ?? null,
      group: onShow?.group ?? null,
      groups,
      groupLeft,
      usedBefore: kept.usedAt,
      openBefore,
      loose,
      terminalsOfSessions,
      held: heldPanels(window),
      out,
      now,
      leftOf: left,
      ownOf,
      at: (key) => window.all.get(key)?.arrangement ?? EMPTY_ARRANGEMENT,
      live: livePanels(window),
      settled: wantsLast === null,
      change,
      commit,
      commitHeld,
      commitAt,
      showGroup: showGroupHere,
      all: window.all,
      place,
      makeGroup,
      comeApart,
      bringOwn,
      takeOut,
      dissolve,
      giveBack,
      takeBack,
      known,
      kin,
      showLoose: showLooseHere,
      closeLoose: closeLooseHere,
      closeAt,
      removeLoose,
      show,
      showPanelOf: showPanel,
      showBeside,
      open,
      openFor: openForSession,
      isOnShowFor: (line) => isOnShowFor(window, line, known),
      replace,
      showLast,
      reveal
    }),
    [window, kept, out, now, left, ownOf, onShow, groups, groupLeft, openBefore, loose, terminalsOfSessions, wantsLast, change, commit, commitHeld, commitAt, showGroupHere, place, makeGroup, comeApart, bringOwn, takeOut, dissolve, giveBack, takeBack, known, kin, showLooseHere, closeLooseHere, closeAt, removeLoose, show, showPanel, showBeside, open, openForSession, replace, showLast, reveal]
  )
}
