import { closePanel, EMPTY_ARRANGEMENT, holdsPanel, isFloating, isTiled, paneId, panelsOf, sessionRef, tabsOf, type Arrangement, type PaneNode, type PanelRef } from '@floti/core/types'
import {
  arrangementOnShow,
  changeAt,
  groupKey,
  hold,
  panelsOut,
  putBack,
  showHeld,
  without,
  type Arrangements,
  type HeldArrangement
} from '../arrangements'
import { readable } from '../errors'
import { takenBack } from '../groups/together'
import { groupAsks } from '../groups/useGroups'
import type { DesktopCall, DesktopToolResult } from '../host/desktopTools'
import { answerOf, askedFor, refused, saidOf, type PanelNames } from './describe'
import { changeGroups, heldAgain, isTold, takeBack, type ChangeWindow, type GroupWanted, type TakeBack } from './groupChanges'
import { NOTHING_MADE, planned, type GroupHere, type Here, type Made, type Planned } from './plan'
import { stepsOf, type Step } from './steps'

/** What the window does for `desktop_panels` and `desktop_arrange`, given by the app. */
export interface ArrangeWindow extends PanelNames {
  /** The window as it is this moment, for a session of a host. */
  here: (host: string, session: number) => Here
  /** Changes the arrangements, and answers once that is drawn. */
  change: ChangeWindow
  /** Waits until `met` is true, looked at each time the window is drawn. False when it takes too long. */
  until: (met: () => boolean) => Promise<boolean>
  /** Whether a held group was brought together with its host's list. */
  isSynced: (host: string, group: string) => boolean
  /** Waits for a pause in what the user types. False when none came. */
  keysRest: () => Promise<boolean>
  /** Opens a web page that no panel shows yet: its number, or why there is none. */
  openPage: (url: string) => Promise<number | string>
  closePage: (page: number) => void
  /** While it is true, a web page with no panel yet is left alone. */
  opening: (isOpening: boolean) => void
  /** Moves panels that are drawn into windows of their own, with the change that says so. False when it could not. */
  float: (ids: readonly string[], commit: () => void) => Promise<boolean>
  /** Gives the keyboard to what is on show now, or brings a panel's own window to the front. */
  goTo: (panel: string | null) => void
  /** What the window calls a session. */
  sessionName: (host: string, session: number) => string
  raise: (title: string, detail: string | null, undo: () => Promise<string | null>, gone: () => void) => void
  /** A file was opened to be read: its panel shows the file. */
  openedFile: (host: string, path: string) => void
  /** Holds on to what panels that close had, as a web page, until `letGo`. */
  keepClosed: (refs: readonly PanelRef[]) => void
  /** Lets go of it, but for what a panel has again. */
  letGo: (refs: readonly PanelRef[]) => void
}

const NOTHING_CHANGED = 'Nothing changed.'
const TYPING = 'The user kept typing for 30 seconds, so Floti did not take them there. Try again later, or tell them where to look.'
const SLOW = 'Floti’s host did not answer in time.'
const CHANGED_SINCE = 'This was changed since, so Floti left it as it is.'
const PARTLY = 'What was changed since stays as it is. The rest is as it was.'
const HALF_DONE = 'Floti’s host did not take back all that was done before that. desktop_panels says what there is.'

/** A call that failed with some of it done for good. */
class HalfDone extends Error {}

const sentenceOf = (error: unknown): string => {
  const why = readable(error)
  return /[.!?]$/.test(why) ? why : `${why}.`
}

/** `desktop_panels`: what is on show, the groups, and the panels of what is asked for. */
export function panelsForAgent(call: DesktopCall, window: ArrangeWindow): Promise<DesktopToolResult> {
  const asked = (call.arguments ?? {}) as { session?: number; group?: string }
  const here = window.here(call.host, call.session)
  const one = askedFor(asked, here)
  return Promise.resolve(typeof one === 'string' ? refused(one) : answerOf(saidOf(here, one === null ? [] : [one], window)))
}

/** Where each panel stands, without which has the keyboard or which of its tabs is in front: what Undo compares, and what a change is told by. */
function layoutOf(held: HeldArrangement | undefined): string | null {
  if (held === undefined) return null
  const { tiled, floating, aside, zoomed, marks } = held.arrangement
  const placed = (ref: PanelRef): string[] => tabsOf(held.arrangement, paneId(ref)).map(paneId)
  const names = new Map(tiled.places.map(({ id, ref }) => [id, placed(ref)]))
  const node = (at: PaneNode | null): unknown =>
    at === null ? null : 'place' in at ? names.get(at.place) : [at.axis, at.sizes.map((size) => size.toFixed(4)), at.children.map(node)]
  const spots = Object.entries(marks).flatMap(([id, { spot }]) => (spot ? [id] : []))
  return JSON.stringify([node(tiled.root), floating.map(({ ref }) => placed(ref)), aside.map(placed), zoomed && tabsOf(held.arrangement, zoomed).map(paneId), spots.sort()])
}

const isPanelHeld = ({ all }: Arrangements, ref: PanelRef): boolean =>
  [...all.values()].some(({ arrangement }) => panelsOf(arrangement).some((each) => paneId(each) === paneId(ref)))

/** The panels of `before` that nothing holds any more. */
export const panelsGone = (before: Arrangements, after: Arrangements): PanelRef[] => {
  const all = new Map([...before.all.values()].flatMap(({ arrangement }) => panelsOf(arrangement).map((ref) => [paneId(ref), ref] as const)))
  return [...all.values()].filter((ref) => !isPanelHeld(after, ref))
}

/** The groups as a plan leaves them, for their host. */
function wantedOf(plan: Planned, here: Here): GroupWanted[] {
  const all = [...plan.groups]
  // Each where it is, so that the order is as it was.
  for (const group of plan.parted) all.splice(here.groups?.findIndex(({ id }) => id === group.id) ?? 0, 0, group)
  return all.map(({ id, name, joined }) => ({ id, name, threads: joined.flatMap((session) => here.session(session)?.thread ?? []) }))
}

/** Panels that a plan gives a window of their own, and that are drawn in Floti's window now. */
function drawnGoingOut(before: Arrangement, after: Arrangements): string[] {
  return panelsOut(after).flatMap(({ id }) => (isTiled(before, id) && !isFloating(before, id) ? [id] : []))
}

/**
 * `desktop_arrange`: every step or none.
 *
 * The steps are checked against the window first. What they need from outside
 * it comes next: a pause in the user's typing for `show`, the web pages, and
 * the groups, which their host keeps. Then all of it changes in one go. Where
 * anything fails before that, what the call did so far is taken back.
 */
export async function arrangeForAgent(call: DesktopCall, window: ArrangeWindow): Promise<DesktopToolResult> {
  const steps = stepsOf(call.arguments)
  if (typeof steps === 'string') return refused(`${steps} ${NOTHING_CHANGED}`)
  const plan = (): Planned | string => planned(steps, window.here(call.host, call.session), undefined, window.titleOf)
  let first = plan()
  if (typeof first === 'string') return refused(`${first} ${NOTHING_CHANGED}`)
  if (first.shows) {
    if (!(await window.keysRest())) return refused(`${TYPING} ${NOTHING_CHANGED}`)
    first = plan()
    if (typeof first === 'string') return refused(`${first} ${NOTHING_CHANGED}`)
  }
  window.opening(true)
  try {
    return await carriedOut(call, steps, first, window)
  } catch (error) {
    return refused(`${sentenceOf(error)} ${error instanceof HalfDone ? HALF_DONE : NOTHING_CHANGED}`)
  } finally {
    window.opening(false)
  }
}

async function carriedOut(call: DesktopCall, steps: readonly Step[], first: Planned, window: ArrangeWindow): Promise<DesktopToolResult> {
  const { host, session } = call
  const hereNow = (): Here => window.here(host, session)
  const isThere = (group: string): Promise<boolean> => window.until(() => hereNow().groups?.some(({ id }) => id === group) === true)

  if (first.held.size > 0) {
    window.change((now) => [...first.held].reduce((all, [key, held]) => hold(all, key, held), now))
    const groups = [...first.held.values()].flatMap(({ group }) => group ?? [])
    // One that is not brought together yet would have what a step takes out of it put back.
    if (!(await window.until(() => groups.every((group) => window.isSynced(host, group))))) throw new Error(SLOW)
  }

  const checked = (here: Here, made: Made = NOTHING_MADE): Planned => {
    const plan = planned(steps, here, made, window.titleOf)
    if (typeof plan === 'string') throw new Error(plan)
    return plan
  }
  const pages = new Map<number, number>()
  const back: TakeBack = []
  let kept: readonly PanelRef[] = []
  let done: Done
  try {
    for (const { step, url } of checked(hereNow()).pages) {
      const page = await window.openPage(url)
      if (typeof page === 'string') throw new Error(page)
      pages.set(step, page)
    }
    // Every step once more, on what there is now: from here the host is asked.
    const from = hereNow()
    const plan = checked(from, { pages, groups: new Map() })
    const were = from.groups ?? []
    const wanted = wantedOf(plan, from)
    const byName = await changeGroups(host, were, wanted, window.change, isThere, back)
    const made = new Map(plan.groups.flatMap(({ id, madeBy }) => (madeBy === undefined ? [] : [[madeBy, byName.get(id)!] as const])))
    if (!(await window.until(() => isTold(were, wanted, byName, hereNow().groups ?? [])))) throw new Error(SLOW)

    const now = hereNow().window
    const last = checked({ ...from, window: now }, { pages, groups: made })
    let before = windowBefore(now, from, last)
    // The sessions of a group that is removed stay where they are listed, as when the user removes it.
    const inRemoved = were
      .filter(({ id }) => !wanted.some((group) => group.id === id))
      .flatMap(({ arrangement }) => panelsOf(arrangement).flatMap((ref) => (ref.kind === 'session' ? [paneId(ref)] : [])))
    kept = panelsGone(before, last.window).filter((ref) => !inRemoved.includes(paneId(ref)))
    window.keepClosed(kept)
    let problem: string | null = null
    const commit = (): void =>
      window.change((current) => {
        const next = planned(steps, { ...from, window: current, inFront: hereNow().inFront }, { pages, groups: made }, window.titleOf)
        problem = typeof next === 'string' ? next : null
        if (typeof next === 'string') return current
        before = windowBefore(current, from, next)
        return next.window
      })
    const out = drawnGoingOut(arrangementOnShow(now), last.window)
    if (out.length === 0) commit()
    else if (!(await window.float(out, commit))) throw new Error('Floti could not make a window for that panel.')
    if (problem !== null) throw new Error(problem)
    for (const { id } of plan.parted) {
      try {
        await groupAsks.remove(host, id)
      } catch (error) {
        window.change((current) => takenBack(current, before, [...last.keys]))
        throw error
      }
      if (!(await window.until(() => hereNow().groups?.some((group) => group.id === id) !== true))) throw new Error(SLOW)
    }
    done = {
      plan: last,
      before: { window: before, groups: were },
      groups: plan.groups.map(({ id, name }) => ({ id: byName.get(id) ?? id, name })),
      kept
    }
  } catch (error) {
    const isBack = await takeBack(back, (met) => window.until(() => met(hereNow().groups ?? [])))
    for (const page of pages.values()) window.closePage(page)
    // A session's own arrangement that was only held for this call goes again.
    window.change((now) =>
      [...first.held].reduce(
        (all, [key, held]) => (held.group === undefined && all.shown !== key && layoutOf(all.all.get(key)) === layoutOf(held) ? without(all, key) : all),
        now
      )
    )
    window.letGo(kept)
    throw isBack ? error : new HalfDone(readable(error))
  }
  for (const { do: what, file } of steps) if (what === 'open' && file !== undefined) window.openedFile(host, file)
  return finished(call, done, window)
}

/**
 * The window as it would be now without what the host was asked for this call:
 * its new groups, the sessions it put in others, and those it removed, which
 * are as they were. What the user did meanwhile is in it.
 */
function windowBefore(now: Arrangements, from: Here, plan: Planned): Arrangements {
  let before = now
  for (const { id, madeBy, joined } of plan.groups) {
    const key = groupKey(from.host, id)
    if (madeBy !== undefined) {
      before = without(before, key)
      continue
    }
    const had = from.window.all.get(key)?.arrangement
    if (had === undefined || !before.all.has(key)) continue
    const came = joined.map((session) => paneId(sessionRef(session, from.host))).filter((panel) => !holdsPanel(had, panel))
    if (came.length > 0) before = changeAt(before, key, (arrangement) => came.reduce(closePanel, arrangement))
  }
  for (const { id } of from.groups ?? []) {
    const key = groupKey(from.host, id)
    const held = from.window.all.get(key)
    if (held === undefined || [...plan.groups, ...plan.parted].some((group) => group.id === id)) continue
    before = { ...before, all: new Map(before.all).set(key, held) }
  }
  return before
}

/** What a call did. */
interface Done {
  plan: Planned
  /** The window as it was, and the groups of the caller's host. */
  before: Pick<Here, 'window' | 'groups'>
  /** The groups as the call left them, in their order. */
  groups: ReadonlyArray<{ id: string; name: string }>
  /** What closed with it, until there is no Undo any more. */
  kept: readonly PanelRef[]
}

/** How many steps the toast names. */
const STEPS_NAMED = 4

/** What was done, a step on each line, and how many more there were. */
const stepsSaid = (said: readonly string[]): string =>
  [...said.slice(0, STEPS_NAMED), ...(said.length > STEPS_NAMED ? [`${String(said.length - STEPS_NAMED)} more`] : [])].join('\n')

/** Shows the toast with its Undo, and answers what there is now. */
function finished(call: DesktopCall, done: Done, window: ArrangeWindow): DesktopToolResult {
  const { host, session } = call
  const { plan, kept } = done
  const after = window.here(host, session)
  if (plan.said.length > 0) {
    window.raise(`${window.sessionName(host, session)} arranged your panels`, stepsSaid(plan.said), undoOf(call, done, after.window, window), () => window.letGo(kept))
  }
  if (plan.shows) window.goTo(plan.raise)
  const about = [...plan.keys].flatMap((key) => after.window.all.get(key) ?? [])
  return answerOf(saidOf(after, about, window), plan.said.length === 0 ? [] : ['Done. The user sees a toast with Undo.'])
}

/**
 * Puts back what a call changed. An arrangement, or a group's name or place in
 * the order, that was changed since stays as it is, and the answer says so.
 */
function undoOf({ host, session }: DesktopCall, { plan, before, groups }: Done, after: Arrangements, window: ArrangeWindow): () => Promise<string | null> {
  const were = before.groups ?? []
  const changed = [...plan.keys].filter((key) => layoutOf(before.window.all.get(key)) !== layoutOf(after.all.get(key)))
  const both = new Set(were.flatMap(({ id }) => (groups.some((group) => group.id === id) ? [id] : [])))
  const orderIn = (list: ReadonlyArray<{ id: string }>): string => list.flatMap(({ id }) => (both.has(id) ? [id] : [])).join(' ')
  const isOrdered = orderIn(were) !== orderIn(groups)
  const threadsIn = (held: Arrangements, group: string): string[] =>
    panelsOf(held.all.get(groupKey(host, group))?.arrangement ?? EMPTY_ARRANGEMENT).flatMap((ref) =>
      ref.kind === 'session' ? (window.here(host, session).session(ref.id)?.thread ?? []) : []
    )
  /** The sessions the call took out of a group. Their host is asked to let them go only as the window has changed (`syncGroup`). */
  const takenOut = were.flatMap(({ id, threads }) => {
    if (!both.has(id) || !changed.includes(groupKey(host, id))) return []
    const stay = threadsIn(after, id)
    return threads.filter((thread) => !stay.includes(thread)).map((thread) => ({ id, thread }))
  })
  /** Whether the host has done so, but for one that somebody put back. One put back sooner would be let go after all. */
  const areOut = (): boolean => {
    const now = window.here(host, session)
    return takenOut.every(
      ({ id, thread }) => now.groups?.find((group) => group.id === id)?.threads.includes(thread) !== true || threadsIn(now.window, id).includes(thread)
    )
  }
  let isDone = false

  return async () => {
    if (isDone) return CHANGED_SINCE
    if (!(await window.until(areOut))) return SLOW
    const now = window.here(host, session)
    const there = now.groups ?? []
    const keys = changed.filter((key) => layoutOf(now.window.all.get(key)) === layoutOf(after.all.get(key)))
    let [todo, left] = [changed.length, changed.length - keys.length]

    const wanted: GroupWanted[] = []
    for (const { id, name } of there) {
      const was = were.find((group) => group.id === id)
      const then = groups.find((group) => group.id === id)
      const key = groupKey(host, id)
      if (then !== undefined && was === undefined) {
        // The call made it. It goes, unless somebody made it theirs since.
        const isTheirs = name !== then.name || !keys.includes(key)
        if (isTheirs && keys.includes(key)) left += 1
        if (isTheirs) wanted.push({ id, name, threads: [] })
        continue
      }
      const isRenamed = then !== undefined && was !== undefined && was.name !== then.name
      if (isRenamed) todo += 1
      if (isRenamed && name !== then.name) left += 1
      wanted.push({
        id,
        name: isRenamed && name === then.name ? was.name : name,
        threads: was !== undefined && keys.includes(key) ? was.threads : []
      })
    }
    const gone = were.filter(({ id }) => !groups.some((group) => group.id === id) && !there.some((group) => group.id === id))
    wanted.push(...gone)
    if (isOrdered) todo += 1
    if (orderIn(there) !== orderIn(groups.filter(({ id }) => there.some((group) => group.id === id)))) {
      if (isOrdered) left += 1
    } else if (isOrdered || gone.length > 0) {
      const place = new Map(were.map(({ id }, at) => [id, at]))
      wanted.sort((a, b) => (place.get(a.id) ?? were.length) - (place.get(b.id) ?? were.length))
    }
    if (todo > 0 && left === todo) return CHANGED_SINCE

    const isThere = (group: string): Promise<boolean> => window.until(() => window.here(host, session).groups?.some(({ id }) => id === group) === true)
    const back: TakeBack = []
    try {
      const again = now.groups === null ? new Map<string, string>() : await changeGroups(host, there, wanted, window.change, isThere, back)
      for (const id of again.values()) if (!(await isThere(id))) throw new Error(SLOW)
      window.change((all) => {
        const remade = [...again].reduce((each, [old, id]) => heldAgain(each, host, id, groupIn(were, old)), all)
        const settled = keys.reduce((each, key) => {
          const held = before.window.all.get(key)
          return held === undefined || (held.group !== undefined && again.has(held.group)) ? each : putBack(each, key, held)
        }, remade)
        const { shown, page } = before.window
        if (shown === null || shown === after.shown || settled.shown !== after.shown) return settled
        const { group, arrangement: front } = before.window.all.get(shown)!
        const remadeAs = group === undefined ? undefined : again.get(group)
        const focused = front.tiled.places.find(({ id }) => id === front.tiled.focused)?.ref
        return { ...showHeld(settled, remadeAs === undefined ? shown : groupKey(host, remadeAs), focused && paneId(focused)), page }
      })
      isDone = true
      return left > 0 ? PARTLY : null
    } catch (error) {
      await takeBack(back, (met) => window.until(() => met(window.here(host, session).groups ?? [])))
      return readable(error)
    }
  }
}

const groupIn = (groups: readonly GroupHere[], id: string): GroupHere => groups.find((group) => group.id === id)!
