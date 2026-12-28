import {
  agentReach,
  arrangementOf,
  bringTab,
  browserReachAllows,
  closePanel,
  dockPanel,
  EMPTY_ARRANGEMENT,
  floatPanel,
  floatTab,
  focusPanel,
  focusedPanel,
  focusStays,
  frontOf,
  goBack,
  goForward,
  isRead,
  hostOf,
  holdsPanel,
  isAside,
  isFloating,
  isLoopbackUrl,
  isTiled,
  joinPanel,
  keepPanel,
  LOCAL_HOST_KEY,
  nextOnTrail,
  openPanel,
  paneId,
  panelIdOf,
  panelsOf,
  placePanel,
  placeTab,
  sessionInFocus,
  tabsOf,
  sessionRef,
  setAside,
  tiledPanels,
  unzoomed,
  zoomPanel,
  type Arrangement,
  type BrowserReach,
  type PanelRef,
  type PluginInfo,
  type SessionRef
} from '@floti/core/types'
import {
  changeAt,
  groupKey,
  hold,
  keyFor,
  panelIsOut,
  panelsOut,
  showChild,
  showHeld,
  showSession,
  without,
  type Arrangements,
  type HeldArrangement
} from '../arrangements'
import { sizedTo } from '../panels/panelMoves'
import type { Step } from './steps'

/** A session of the caller's host, as the steps read it. */
export interface SessionHere {
  name: string
  /** What its host names it by in a group, or undefined for one that says none. */
  thread: string | undefined
  /** It and those it was started by that run, nearest first. */
  line: readonly SessionRef[]
}

export interface GroupHere {
  id: string
  name: string
  /** Its panels as they stand here, or would once it is opened. */
  arrangement: Arrangement
  /** The sessions its host has in it, by their threads. */
  threads: readonly string[]
}

/** What opening one of a plugin's pages takes of it. */
export type OpenablePlugin = Pick<PluginInfo, 'name' | 'tabs' | 'pageStrip'>

/** The page of a plugin that `named` is, `id` or `id/page`: the one it names, or a plugin's only one. */
export function pluginPage(host: string, named: string, pluginOf: (id: string) => OpenablePlugin | undefined): ReturnType<Here['pluginPage']> {
  const at = named.indexOf('/')
  const id = (at < 0 ? named : named.slice(0, at)).trim()
  const plugin = pluginOf(id)
  if (plugin === undefined) return `there is no plugin ${id} that is on: desktop_status lists them by id`
  const pages = Object.keys(plugin.tabs)
  const page = at < 0 ? (pages.length === 1 ? pages[0] : undefined) : named.slice(at + 1).trim()
  if (pages.length === 0) return `${plugin.name} has no page to open`
  if (page === undefined || !Object.hasOwn(plugin.tabs, page)) return `say which page of ${plugin.name}: ${pages.map((each) => `${id}/${each}`).join(', ')}`
  return {
    ref: { kind: 'plugin', plugin: id, tab: page, params: {}, title: null, ...(host === LOCAL_HOST_KEY ? {} : { host }) },
    // One panel for its pages is this PC's plugins' only.
    strip: host === LOCAL_HOST_KEY && plugin.pageStrip
  }
}

/** What the steps are checked against and done to. */
export interface Here {
  /** The caller's host: what a step names is there. */
  host: string
  /** The caller and those it was started by that run, nearest first. */
  line: readonly SessionRef[]
  window: Arrangements
  /** The groups of the caller's host in their order, or null when it keeps none or has not said yet. */
  groups: readonly GroupHere[] | null
  session: (id: number) => SessionHere | undefined
  /** What the last run left of a session's arrangement. */
  leftOf: (session: SessionRef) => Arrangement | undefined
  hasArtifact: (id: string) => boolean
  /** A number for the terminal a step opens: the same one each time that step is asked about. */
  terminalFor: (step: Step) => number
  /** The page a plugin opens for `id` or `id/page`, or why there is none. */
  pluginPage: (named: string) => { ref: PanelRef; strip: boolean } | string
  /** Whether a web page is open, by its number. */
  hasPage: (page: number) => boolean
  /** The panel in whose own window somebody is, by its `paneId`, or null. */
  inFront: string | null
  /** Why no web page can be opened, or null. */
  noPages: string | null
  reach: { browserReach: BrowserReach; browserMcpLocalOnly: boolean }
  /** A number for what has this `paneId`, the same one for as long as the window is open. */
  numberOf: (id: string) => number
}

/** What is made outside the arrangements before the steps are done for good, by the number of its step. */
export interface Made {
  /** The web pages, by their number in the desktop's main process. */
  pages: ReadonlyMap<number, number>
  /** The groups, by their host's id. */
  groups: ReadonlyMap<number, string>
}

export const NOTHING_MADE: Made = { pages: new Map(), groups: new Map() }

/** A group as the steps leave it. */
export interface GroupThen {
  id: string
  name: string
  /** The step that makes it. */
  madeBy?: number
  /** The sessions that steps put in it, by number, and that are still there. */
  joined: readonly number[]
}

export interface Planned {
  window: Arrangements
  groups: readonly GroupThen[]
  /** The arrangements the steps are about, by key. */
  keys: ReadonlySet<string>
  /** Those of them that no step made: they are held before anything is done. */
  held: ReadonlyMap<string, HeldArrangement>
  /** The web pages to be made. */
  pages: ReadonlyArray<{ step: number; url: string }>
  /** Whether a step takes the user somewhere. */
  shows: boolean
  /** The panel in a window of its own that comes to the front, by its `paneId`. */
  raise: string | null
  /** What was done, for the user, one for each step that changes something. */
  said: readonly string[]
}

class Refusal extends Error {}
const refuse = (why: string): never => {
  throw new Refusal(why)
}

const focusedId = (arrangement: Arrangement): string | null => {
  const ref = focusedPanel(arrangement)
  return ref === null ? null : paneId(ref)
}

/**
 * A panel as an agent names it: its `paneId`, without the host where that is
 * the agent's own. A plugin's page has a number, as its `paneId` holds what the
 * page was opened with.
 */
export const panelName = (ref: PanelRef, { host, numberOf }: Pick<Here, 'host' | 'numberOf'>): string =>
  ref.kind === 'plugin'
    ? `plugin-page:${String(numberOf(paneId(ref)))}`
    : host !== LOCAL_HOST_KEY && hostOf(ref) === host ? paneId({ ...ref, host: undefined } as unknown as PanelRef) : paneId(ref)

/** `arrangement` changed by `op`, with the keyboard and a zoomed panel left as they are. */
function quietly(arrangement: Arrangement, op: (arrangement: Arrangement) => Arrangement): Arrangement {
  const next = focusStays(arrangement, op(arrangement))
  const { zoomed } = arrangement
  return zoomed === null || zoomed === next.zoomed || !isTiled(next, zoomed) ? next : { ...next, zoomed }
}

/**
 * What the steps come to, in their order, or the sentence saying which cannot
 * be done. It changes nothing: each step is the function that the user's own
 * click or key calls, given the window as the steps before it leave it.
 *
 * Only `show` changes what is on show or where the keyboard is. A step that
 * would, as closing the panel the user is in, is refused.
 */
export function planned(steps: readonly Step[], here: Here, made: Made = NOTHING_MADE, titleOf: (ref: PanelRef) => string = (ref) => panelName(ref, here)): Planned | string {
  let { window } = here
  let groups: GroupThen[] | null = here.groups?.map(({ id, name }) => ({ id, name, joined: [] })) ?? null
  const keys = new Set<string>()
  const held = new Map<string, HeldArrangement>()
  const refs = new Map<string, { group: string } | { panel: string; key: string }>()
  const pages: Array<{ step: number; url: string }> = []
  const said: string[] = []
  let shows = false
  let raise: string | null = null

  const groupsHere = (): GroupThen[] => groups ?? refuse('Floti has not read this computer’s groups yet, or its host keeps none')
  const sessionAt = (id: number): SessionHere =>
    here.session(id) ?? refuse(`there is no session ${String(id)} on this computer in Floti`)
  const at = (key: string): Arrangement => window.all.get(key)?.arrangement ?? EMPTY_ARRANGEMENT

  /** The arrangement with this key among those the steps are about, held if it is not. */
  const about = (key: string, one: () => HeldArrangement): string => {
    keys.add(key)
    if (!window.all.has(key)) {
      const each = one()
      held.set(key, each)
      window = hold(window, key, each)
    }
    return key
  }
  const groupNamed = (name: string): GroupThen => {
    const known = refs.get(name)
    const id = known === undefined ? name : 'group' in known ? known.group : refuse(`${name} is a panel, not a group`)
    return groupsHere().find((group) => group.id === id) ?? refuse(`there is no group ${name}`)
  }
  const keyOfGroup = ({ id }: GroupThen): string =>
    about(groupKey(here.host, id), () => ({
      session: null,
      host: here.host,
      group: id,
      arrangement: here.groups?.find((group) => group.id === id)?.arrangement ?? EMPTY_ARRANGEMENT
    }))
  /** The arrangement of a session: its own, or that of the one it was started by where it has none. */
  const keyOfSession = (line: readonly SessionRef[], isOwn: boolean): string => {
    const own = (isOwn ? line[0] : line.at(-1))!
    const left = window.all.has(paneId(own)) ? undefined : here.leftOf(own)
    const elsewhere = isOwn && (window.all.has(paneId(own)) || left !== undefined) ? undefined : keyFor(window, line)
    return about(elsewhere ?? paneId(own), () => ({ session: own, host: here.host, arrangement: left ?? arrangementOf(own) }))
  }
  const keyIn = (step: Step): string => {
    if (step.group !== undefined) return keyOfGroup(groupNamed(step.group))
    if (step.session !== undefined) return keyOfSession(sessionAt(step.session).line, true)
    for (const name of [step.panel, step.beside, step.into]) {
      const known = name === undefined ? undefined : refs.get(name)
      if (known !== undefined && 'panel' in known) return known.key
    }
    return keyOfSession(here.line, false)
  }
  /** The panel a step names, in the arrangement it is about. */
  const panelIn = (key: string, name: string): PanelRef => {
    const known = refs.get(name)
    if (known !== undefined && 'group' in known) refuse(`${name} is a group, not a panel`)
    const id = known !== undefined && 'panel' in known ? known.panel : null
    return (
      panelsOf(at(key)).find((ref) => paneId(ref) === (id ?? name) || (id === null && panelName(ref, here) === name)) ??
      refuse(`there is no panel ${name} there`)
    )
  }
  const change = (key: string, op: (arrangement: Arrangement) => Arrangement): void => {
    const before = at(key)
    window = changeAt(window, key, op)
    const focused = focusedId(before)
    if (key === window.shown && focused !== null && focused !== focusedId(at(key))) {
      refuse('the user is in the panel that has the keyboard, and it would lose it. Only show moves the keyboard')
    }
  }
  /** The panel it is a tab of, or is itself, by the tab in front, among those that have a place. */
  const tiled = (key: string, name: string): string => {
    const front = frontOf(at(key), paneId(panelIn(key, name)))!
    if (isTiled(at(key), front)) return front
    return refuse(isFloating(at(key), front) ? `${name} is in a window of its own: dock it first` : `${name} is minimized: restore it first`)
  }
  /** A panel in a window that somebody is in stays there. */
  /** The panel a step makes a tab in, by the tab in front. */
  const tabbed = (key: string, name: string, ref: PanelRef): string => {
    const front = frontOf(at(key), paneId(panelIn(key, name)))!
    if (![ref, ...tabsOf(at(key), front)].every(isRead)) refuse('sessions, commands and terminals are never tabs')
    if (front === here.inFront) refuse('the user is in that panel’s window')
    return front
  }
  const notInFront = (ref: PanelRef): void => {
    if (paneId(ref) === here.inFront) refuse('the user is in that panel’s window')
  }

  const open = (step: Step, index: number): void => {
    const key = keyIn(step.panel === undefined ? step : { ...step, panel: undefined })
    const on = here.host === LOCAL_HOST_KEY ? {} : { host: here.host }
    let ref: PanelRef
    let strip = false
    if (step.file !== undefined) ref = { kind: 'file', root: step.root!, path: step.file, ...on }
    else if (step.artifact !== undefined) {
      if (!here.hasArtifact(step.artifact)) refuse(`there is no artifact ${step.artifact}`)
      ref = { kind: 'artifact', artifact: step.artifact, ...on }
    } else if (step.terminal !== undefined) ref = { kind: 'terminal', id: here.terminalFor(step), path: step.terminal, ...on }
    else if (step.plugin !== undefined) {
      const page = here.pluginPage(step.plugin)
      if (typeof page === 'string') return refuse(page)
      ;({ ref, strip } = page)
    } else if (step.address !== undefined) {
      const url = pageAddress(step.address, here)
      // Not made yet, it has a number that no page has.
      ref = { kind: 'browser', page: made.pages.get(index) ?? -1 - index }
      pages.push({ step: index, url })
    } else {
      const id = /^session:(\d+)$/.exec(step.panel!)?.[1]
      if (id === undefined) refuse('panel names the session to open, as session:12')
      sessionAt(Number(id))
      ref = sessionRef(Number(id), here.host)
    }
    const there = panelIdOf(at(key), ref)
    if (there === null && panelIsOut(window, paneId(ref))) refuse('it is in a window of its own already')
    const beside = step.beside === undefined ? null : tiled(key, step.beside)
    const into = step.into === undefined ? null : tabbed(key, step.into, ref)
    const inGroup = window.all.get(key)?.group !== undefined
    change(key, (now) => {
      // In a group a session stands for itself.
      const maker = inGroup && ref.kind === 'session' ? null : holdsPanel(now, paneId(here.line[0]!)) ? here.line[0]! : sessionInFocus(now)
      return quietly(now, (current) =>
        step.side === undefined
          ? openPanel(current, ref, { maker, focus: false, keep: true, into, strip })
          : placePanel(current, ref, beside, step.side, maker)
      )
    })
    if (inGroup && ref.kind === 'session') joined(key, [ref.id], true)
    if (step.ref !== undefined) refs.set(step.ref, { panel: panelIdOf(at(key), ref) ?? paneId(ref), key })
    said.push(step.address === undefined ? `Opened ${titleOf(ref)}` : `Opened ${step.address}`)
  }

  /** Notes which sessions steps put in the group with this key, or took out. */
  const joined = (key: string, ids: readonly number[], isIn: boolean): void => {
    groups = groupsHere().map((group) =>
      groupKey(here.host, group.id) !== key
        ? group
        : { ...group, joined: [...group.joined.filter((id) => !ids.includes(id)), ...(isIn ? ids : [])] }
    )
  }
  const addSessions = (key: string, ids: readonly number[]): void => {
    for (const id of ids) {
      if (sessionAt(id).thread === undefined) refuse(`its host cannot put session ${String(id)} in a group`)
      const ref = sessionRef(id, here.host)
      if (panelsOut(window).some((panel) => panel.id === paneId(ref) && panel.key !== key)) continue
      change(key, (now) => quietly(now, (current) => openPanel(current, ref, { focus: false, keep: true })))
    }
    joined(key, ids, true)
  }

  const show = (step: Step): void => {
    shows = true
    let id: string | null = null
    if (step.panel !== undefined) {
      const key = keyIn(step)
      id = paneId(panelIn(key, step.panel))
      const tab = id
      // One in a window of its own is seen there, whatever is on show here.
      if (isFloating(at(key), frontOf(at(key), tab)!)) window = changeAt(window, key, (now) => bringTab(now, tab))
      else window = showHeld(window, key, tab)
    } else if (step.group !== undefined) {
      const key = keyOfGroup(groupNamed(step.group))
      window = showHeld(window, key)
    } else {
      const { line } = sessionAt(step.session!)
      const [ref, parent] = line as [SessionRef, SessionRef | undefined]
      id = paneId(ref)
      window =
        parent === undefined ? showSession(window, ref, here.leftOf(ref)) : showChild(window, ref, parent, here.leftOf(parent))
    }
    if (window.shown !== null) keys.add(window.shown)
    raise = id !== null && panelsOut(window).some((panel) => panel.id === id) ? id : null
  }

  const run = (step: Step, index: number): void => {
    switch (step.do) {
      case 'group_make': {
        const id = made.groups.get(index) ?? `new:${String(index)}`
        groups = [...groupsHere(), { id, name: step.name!, madeBy: index, joined: [] }]
        const key = groupKey(here.host, id)
        keys.add(key)
        window = hold(window, key, { session: null, host: here.host, group: id, arrangement: EMPTY_ARRANGEMENT })
        addSessions(key, step.sessions ?? [])
        if (step.ref !== undefined) refs.set(step.ref, { group: id })
        said.push(`Made the group ${step.name!}`)
        return
      }
      case 'group_rename': {
        const { id, name } = groupNamed(step.group!)
        groups = groupsHere().map((group) => (group.id === id ? { ...group, name: step.name! } : group))
        said.push(`Named ${name} ${step.name!}`)
        return
      }
      case 'group_remove': {
        const group = groupNamed(step.group!)
        const key = keyOfGroup(group)
        if (key === window.shown) refuse('that group is on show. Show something else first, if the user asked for that')
        if (panelsOf(at(key)).some((ref) => paneId(ref) === here.inFront)) refuse('the user is in the window of one of its panels')
        window = without(window, key)
        groups = groupsHere().filter(({ id }) => id !== group.id)
        said.push(`Removed the group ${group.name}`)
        return
      }
      case 'group_order': {
        const first = [...new Set(step.groups!.map((name) => groupNamed(name)))]
        groups = [...first, ...groupsHere().filter((group) => !first.includes(group))]
        said.push('Put the groups in order')
        return
      }
      case 'group_add': {
        const group = groupNamed(step.group!)
        addSessions(keyOfGroup(group), step.sessions!)
        said.push(`Added ${step.sessions!.map((id) => sessionAt(id).name).join(', ')} to ${group.name}`)
        return
      }
      case 'group_take_out': {
        const group = groupNamed(step.group!)
        const key = keyOfGroup(group)
        for (const id of step.sessions!) {
          const ref = panelsOf(at(key)).find((each) => paneId(each) === paneId(sessionRef(id, here.host)))
          if (ref === undefined) return refuse(`session ${String(id)} is not in ${group.name}`)
          notInFront(ref)
          said.push(`Took ${titleOf(ref)} out of ${group.name}`)
          change(key, (now) => quietly(now, (current) => closePanel(current, paneId(ref))))
        }
        joined(key, step.sessions!, false)
        return
      }
      case 'open':
        return open(step, index)
      case 'show':
        return show(step)
      default:
    }

    const key = keyIn(step)
    if (step.do === 'unzoom') {
      change(key, unzoomed)
      said.push('Restored the panels')
      return
    }
    const ref = panelIn(key, step.panel!)
    const id = paneId(ref)
    switch (step.do) {
      case 'move': {
        notInFront(ref)
        if (step.into !== undefined) {
          const into = tabbed(key, step.into, ref)
          if (into === frontOf(at(key), id)) refuse(`${step.panel!} is a tab there already`)
          change(key, (now) => quietly(now, (current) => joinPanel(current, id, into, { alone: step.alone === true })))
        } else {
          const beside = step.beside === undefined ? null : tiled(key, step.beside)
          if (beside === id && step.alone !== true) refuse('a panel cannot stand beside itself')
          const place = step.alone === true ? placeTab : placePanel
          change(key, (now) => quietly(now, (current) => place(current, ref, beside, step.side!)))
        }
        said.push(`Moved ${titleOf(ref)}`)
        return
      }
      case 'size': {
        const front = tiled(key, step.panel!)
        for (const [axis, share] of [['row', step.width], ['column', step.height]] as const) {
          if (share === undefined) continue
          const sized = sizedTo(at(key), front, axis, share)
          if (typeof sized === 'string') return refuse(sized.replace(/\.$/, ''))
          change(key, () => sized)
        }
        said.push(`Sized ${titleOf(ref)}`)
        return
      }
      case 'zoom': {
        const front = tiled(key, step.panel!)
        change(key, (now) => (now.zoomed === front ? now : zoomPanel(now, front)))
        said.push(`Zoomed ${titleOf(ref)}`)
        return
      }
      case 'minimize': {
        if (isAside(at(key), frontOf(at(key), id)!)) return
        const front = tiled(key, step.panel!)
        if (tiledPanels(at(key)).length < 2) refuse(`${step.panel!} is the only panel standing there`)
        change(key, (now) => quietly(now, (current) => setAside(current, front)))
        said.push(`Minimized ${titleOf(ref)}`)
        return
      }
      case 'restore': {
        const front = frontOf(at(key), id)!
        if (!isAside(at(key), front)) return refuse(`${step.panel!} is not minimized`)
        change(key, (now) => quietly(now, (current) => focusPanel(current, front)))
        said.push(`Restored ${titleOf(ref)}`)
        return
      }
      case 'float':
        if (isFloating(at(key), id)) return
        tiled(key, step.panel!)
        if (panelsOut(window).some((panel) => panel.id === id)) refuse(`${step.panel!} is in a window of its own already, from another session or group`)
        change(key, (now) => quietly(now, (current) => (step.alone === true ? floatTab : floatPanel)(current, id)))
        said.push(`Gave ${titleOf(ref)} a window`)
        return
      case 'dock': {
        const front = frontOf(at(key), id)!
        if (!isFloating(at(key), front)) return refuse(`${step.panel!} is in no window of its own`)
        if (front === here.inFront) refuse('the user is in that panel’s window')
        change(key, (now) => quietly(now, (current) => dockPanel(current, front)))
        said.push(`Docked ${titleOf(ref)}`)
        return
      }
      case 'keep':
        change(key, (now) => keepPanel(now, id))
        said.push(`Kept ${titleOf(ref)}`)
        return
      case 'back':
      case 'forward': {
        notInFront(ref)
        if (!isRead(ref)) return refuse(`${step.panel!} has no way back or forward`)
        if (key === window.shown && focusedId(at(key)) === id) refuse('the user is in that panel')
        const next = nextOnTrail(at(key), id, step.do)
        if (next === null) return refuse(`${step.panel!} has nothing to go ${step.do} to`)
        let as: PanelRef | undefined
        if (next.kind === 'browser' && !(next.page !== undefined && here.hasPage(next.page))) {
          pages.push({ step: index, url: pageOnTrail(next.address, here) })
          as = { ...next, page: made.pages.get(index) ?? -1 - index }
        }
        const go = step.do === 'back' ? goBack : goForward
        said.push(`Went ${step.do} from ${titleOf(ref)}`)
        change(key, (now) => quietly(now, (current) => go(current, id, as)))
        const now = paneId(as ?? next)
        for (const [name, known] of refs) if ('panel' in known && known.key === key && known.panel === id) refs.set(name, { panel: now, key })
        return
      }
      case 'close':
        notInFront(ref)
        change(key, (now) => quietly(now, (current) => closePanel(current, id)))
        if (ref.kind === 'session' && window.all.get(key)?.group !== undefined) joined(key, [ref.id], false)
        said.push(`Closed ${titleOf(ref)}`)
        return
      default:
    }
  }

  for (const [index, step] of steps.entries()) {
    try {
      run(step, index)
    } catch (error) {
      if (!(error instanceof Refusal)) throw error
      return `Step ${String(index + 1)} (${step.do}): ${error.message}.`
    }
  }
  return { window, groups: groups ?? [], keys, held, pages, shows, raise, said }
}

/** The address of a web page that was in a panel, held to the same rules. It is the user's, so a refusal does not say it. */
function pageOnTrail(address: string | undefined, here: Here): string {
  try {
    return pageAddress(address ?? '', here)
  } catch (error) {
    if (!(error instanceof Refusal)) throw error
    return refuse(here.noPages?.replace(/\.$/, '') ?? 'a web page was there that your session may not open')
  }
}

/** The address of a web page a session may open, by the rules of the browser. */
function pageAddress(address: string, { host, reach, noPages }: Here): string {
  if (noPages !== null) return refuse(noPages.replace(/\.$/, ''))
  const { allowed, problem } = browserReachAllows(address, ...agentReach(reach.browserReach, reach.browserMcpLocalOnly))
  if (!allowed) return refuse((problem ?? `${address} cannot be opened`).replace(/\.$/, ''))
  if (host !== LOCAL_HOST_KEY && isLoopbackUrl(address)) {
    return refuse(`${address} is on your session’s computer, and Floti’s window is on another: open the link share_link gives`)
  }
  return new URL(address).href
}
