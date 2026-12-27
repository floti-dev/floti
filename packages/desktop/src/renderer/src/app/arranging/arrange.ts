import { isFloating, isTiled, paneId, panelsOf, type Arrangement, type PaneNode, type PanelRef } from '@floti/core/types'
import { arrangementOnShow, groupKey, hold, panelsOut, putBack, showHeld, type Arrangements, type HeldArrangement } from '../arrangements'
import { readable } from '../errors'
import type { DesktopCall, DesktopToolResult } from '../host/desktopTools'
import { answerOf, askedFor, refused, saidOf, type PanelNames } from './describe'
import { changeGroups, heldAgain, type ChangeWindow, type GroupWanted } from './groupChanges'
import { planned, type GroupHere, type Here, type Planned } from './plan'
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
  /** Holds on to what panels that close had, as a web page, until `letGo`. */
  keepClosed: (refs: readonly PanelRef[]) => void
  /** Lets go of it, but for what a panel has again. */
  letGo: (refs: readonly PanelRef[]) => void
}

const NOTHING_CHANGED = 'Nothing changed.'
const TYPING = 'The user kept typing for 30 seconds, so Floti did not take them there. Try again later, or tell them where to look.'
const SLOW = 'Floti’s host did not answer in time.'
const CHANGED_SINCE = 'This was changed since, so Floti left it as it is.'

/** `desktop_panels`: what is on show, the groups, and the panels of what is asked for. */
export function panelsForAgent(call: DesktopCall, window: ArrangeWindow): Promise<DesktopToolResult> {
  const asked = (call.arguments ?? {}) as { session?: number; group?: string }
  const here = window.here(call.host, call.session)
  const one = askedFor(asked, here)
  return Promise.resolve(typeof one === 'string' ? refused(one) : answerOf(saidOf(here, one === null ? [] : [one], window)))
}

/** Where each panel stands, without which has the keyboard: what Undo compares, and what a change is told by. */
function layoutOf(held: HeldArrangement | undefined): string | null {
  if (held === undefined) return null
  const { tiled, floating, aside, zoomed, marks } = held.arrangement
  const names = new Map(tiled.places.map(({ id, ref }) => [id, paneId(ref)]))
  const node = (at: PaneNode | null): unknown =>
    at === null ? null : 'place' in at ? names.get(at.place) : [at.axis, at.sizes.map((size) => size.toFixed(4)), at.children.map(node)]
  const spots = Object.entries(marks).flatMap(([id, { spot }]) => (spot ? [id] : []))
  return JSON.stringify([node(tiled.root), floating.map(({ ref }) => paneId(ref)), aside.map(paneId), zoomed, spots.sort()])
}

const isPanelHeld = ({ all }: Arrangements, ref: PanelRef): boolean =>
  [...all.values()].some(({ arrangement }) => panelsOf(arrangement).some((each) => paneId(each) === paneId(ref)))

/** The panels of `before` that nothing holds any more. */
export const panelsGone = (before: Arrangements, after: Arrangements): PanelRef[] => {
  const all = new Map([...before.all.values()].flatMap(({ arrangement }) => panelsOf(arrangement).map((ref) => [paneId(ref), ref] as const)))
  return [...all.values()].filter((ref) => !isPanelHeld(after, ref))
}

/** The groups as a plan leaves them, for their host. */
const wantedOf = (plan: Planned, here: Here): GroupWanted[] =>
  plan.groups.map(({ id, name, joined }) => ({
    id,
    name,
    threads: joined.flatMap((session) => here.session(session)?.thread ?? [])
  }))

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
 * anything fails before that, what was made is taken away again.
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
    const why = readable(error)
    return refused(`${/[.!?]$/.test(why) ? why : `${why}.`} ${NOTHING_CHANGED}`)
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

  const here = hereNow()
  const plan = planned(steps, here, undefined, window.titleOf)
  if (typeof plan === 'string') throw new Error(plan)
  const pages = new Map<number, number>()
  let kept: readonly PanelRef[] = []
  try {
    for (const { step, url } of plan.pages) {
      const page = await window.openPage(url)
      if (typeof page === 'string') throw new Error(page)
      pages.set(step, page)
    }
    const from = here.groups ?? []
    const byName = await changeGroups(host, from, wantedOf(plan, here), window.change, isThere)
    const made = new Map(plan.groups.flatMap(({ id, madeBy }) => (madeBy === undefined ? [] : [[madeBy, byName.get(id)!] as const])))
    const giveUp = async (why: string): Promise<never> => {
      const now = hereNow().groups ?? []
      const back = new Map(from.map((group) => [group.id, group]))
      await changeGroups(host, now, from.map(({ id, name, threads }) => ({ id, name, threads })), window.change, isThere).then((again) => {
        const groups = [...here.window.all].filter(([key, { group }]) => group !== undefined && plan.keys.has(key) && !again.has(group))
        window.change((all) =>
          [...again].reduce(
            (each, [old, id]) => heldAgain(each, host, id, back.get(old)!),
            groups.reduce((each, [key, held]) => putBack(each, key, held), all)
          )
        )
      })
      throw new Error(why)
    }
    for (const id of made.values()) if (!(await isThere(id))) await giveUp(SLOW)

    const before = hereNow().window
    const outcome: { problem: string | null } = { problem: null }
    const commit = (): void =>
      window.change((now) => {
        const done = planned(steps, { ...here, window: now, inFront: hereNow().inFront }, { pages, groups: made }, window.titleOf)
        outcome.problem = typeof done === 'string' ? done : null
        return typeof done === 'string' ? now : done.window
      })
    const last = planned(steps, { ...here, window: before }, { pages, groups: made }, window.titleOf)
    if (typeof last === 'string') return await giveUp(last)
    kept = panelsGone(here.window, last.window)
    window.keepClosed(kept)
    const out = drawnGoingOut(arrangementOnShow(before), last.window)
    if (out.length === 0) commit()
    else if (!(await window.float(out, commit))) await giveUp('Floti could not make a window for that panel.')
    if (outcome.problem !== null) await giveUp(outcome.problem)
    return finished({ call, plan: last, before: here, made, kept, window })
  } catch (error) {
    for (const page of pages.values()) window.closePage(page)
    window.letGo(kept)
    throw error
  }
}

interface Finished {
  call: DesktopCall
  plan: Planned
  /** The window before the call. */
  before: Here
  made: ReadonlyMap<number, string>
  /** What closed with it, until there is no Undo any more. */
  kept: readonly PanelRef[]
  window: ArrangeWindow
}

/** Shows the toast with its Undo, and answers what there is now. */
function finished({ call, plan, before, made, kept, window }: Finished): DesktopToolResult {
  const { host, session } = call
  const after = window.here(host, session)
  const changed = [...plan.keys].filter((key) => layoutOf(before.window.all.get(key)) !== layoutOf(after.window.all.get(key)))
  if (plan.said.length > 0) {
    const undo = undoOf({ host, session, before, after, made: new Set(made.values()), changed, window })
    window.raise(`${window.sessionName(host, session)} arranged your panels`, plan.said.join(' · '), undo, () => window.letGo(kept))
  }
  if (plan.shows) window.goTo(plan.raise)
  const about = [...plan.keys].flatMap((key) => after.window.all.get(key) ?? [])
  return answerOf(saidOf(after, about, window), plan.said.length === 0 ? [] : ['Done. The user sees a toast with Undo.'])
}

interface Undoing {
  host: string
  session: number
  before: Here
  after: Here
  /** The groups the call made. */
  made: ReadonlySet<string>
  /** The arrangements it changed. */
  changed: readonly string[]
  window: ArrangeWindow
}

/** Puts the arrangements and groups back as they were before a call, unless one of them was changed since. */
const undoOf =
  ({ host, session, before, after, made, changed, window }: Undoing) =>
  async (): Promise<string | null> => {
    const now = window.here(host, session)
    const was = before.groups ?? []
    const groupIn = (groups: Here['groups'], id: string): GroupHere | undefined => groups?.find((group) => group.id === id)
    const ids = (groups: Here['groups']): string => (groups ?? []).map(({ id }) => id).join(' ')
    const touched = [...was, ...(after.groups ?? [])].map(({ id }) => id).filter((id) => groupIn(was, id)?.name !== groupIn(after.groups, id)?.name)
    const isChanged =
      changed.some((key) => layoutOf(now.window.all.get(key)) !== layoutOf(after.window.all.get(key))) ||
      touched.some((id) => groupIn(now.groups, id)?.name !== groupIn(after.groups, id)?.name) ||
      (ids(was) !== ids(after.groups) && ids(now.groups) !== ids(after.groups))
    if (isChanged) return CHANGED_SINCE

    const keys = new Set(changed)
    // A group another device made since stays, after those there were.
    const others = (now.groups ?? []).filter(({ id }) => !made.has(id) && groupIn(was, id) === undefined)
    const wanted = [...was, ...others].map((group) => {
      const isRemoved = groupIn(now.groups, group.id) === undefined
      const name = touched.includes(group.id) ? group.name : (groupIn(now.groups, group.id)?.name ?? group.name)
      return { id: group.id, name, threads: isRemoved || keys.has(groupKey(host, group.id)) ? group.threads : [] }
    })
    try {
      const again = before.groups === null ? new Map<string, string>() : await changeGroups(host, now.groups ?? [], wanted, window.change, (id) => isIn(window, host, session, id))
      for (const id of again.values()) if (!(await isIn(window, host, session, id))) return SLOW
      window.change((all) => {
        const remade = [...again].reduce((each, [old, id]) => heldAgain(each, host, id, groupIn(was, old)!), all)
        const back = changed.reduce((each, key) => {
          const held = before.window.all.get(key)
          return held === undefined || (held.group !== undefined && again.has(held.group)) ? each : putBack(each, key, held)
        }, remade)
        const { shown, page } = before.window
        if (shown === null || shown === after.window.shown || back.shown !== after.window.shown) return back
        const front = before.window.all.get(shown)!.arrangement
        const focused = front.tiled.places.find(({ id }) => id === front.tiled.focused)?.ref
        return { ...showHeld(back, shown, focused && paneId(focused)), page }
      })
      return null
    } catch (error) {
      return readable(error)
    }
  }

const isIn = (window: ArrangeWindow, host: string, session: number, group: string): Promise<boolean> =>
  window.until(() => window.here(host, session).groups?.some(({ id }) => id === group) === true)
