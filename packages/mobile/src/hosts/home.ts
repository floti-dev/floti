import type { Host, HostPanels, HostProblem, HostSession, HostSessions, HostState, HostTerminal, HostTerminals } from '../runtime/types'
import { ownerKey } from '../runtime/panels'
import { terminalName } from '../terminals/name'
import { reportedIn } from '../terminals/reported'

/** One host, as it is now. */
export interface HostNow {
  readonly host: Host
  readonly state: HostState
  readonly sessions: HostSessions
  readonly terminals: HostTerminals
  readonly panels: HostPanels
}

export interface HomeRow {
  readonly host: Host
  readonly session: HostSession
  /** False until its host has given its list: the row is as it was. */
  readonly live: boolean
  /** Under the session that started it, and whether the line down to it ends there. */
  readonly child: false | 'more' | 'last'
  /** The session that started it, where it does not stand under it. */
  readonly startedBy: string | null
  /** The group it stands under, where it opens in that. */
  readonly group?: string
}

/** A plain terminal in its host's section. */
export interface TerminalInHome {
  readonly host: Host
  readonly terminal: HostTerminal
  /** False until its host has given its list: the row is as it was. */
  readonly live: boolean
}

export interface HomeSection {
  readonly now: HostNow
  readonly rows: readonly HomeRow[]
  readonly terminals: readonly TerminalInHome[]
}

export interface Home {
  /** Every session waiting for the user, and every one that crashed, on every host, the newest first. */
  readonly needsYou: readonly HomeRow[]
  /** The terminals whose program waits for the user. */
  readonly terminalsNeedYou: readonly TerminalInHome[]
  readonly hosts: readonly HomeSection[]
  /** The phone has no network, which is said once for all the hosts. */
  readonly noNetwork: boolean
  /** When what is shown was last so, while there is no network. */
  readonly asOf: number | null
}

/** Whether a host's sessions are as they are now: only once the connection there is has given them. */
export function isLive({ state, sessions }: Pick<HostNow, 'state' | 'sessions'>): boolean {
  return state.state === 'online' && sessions.current === true
}

/** How many sessions and terminals need the user, of the hosts that have said. */
export function needingYou(hosts: readonly HostNow[]): number {
  return hosts
    .filter(isLive)
    .map((now) => {
      const terminals = terminalsOf(now).filter(({ live }) => live)
      return needingIn(now.sessions).length + terminals.filter(needs).length
    })
    .reduce((all, count) => all + count, 0)
}

/** Those of a host's sessions that need the user. */
const needingIn = ({ list, crashed = [] }: HostSessions) => [...list.filter(({ state }) => state === 'waiting'), ...crashed]

/** Whether every word of `typed` is in one of the names it is given, whatever their case. */
export function finder(typed: string): (...names: readonly (string | null | undefined)[]) => boolean {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean)
  return (...names) => {
    const text = names.filter(Boolean).join('\n').toLowerCase()
    return words.every((word) => text.includes(word))
  }
}

/** The hosts that have a session or a terminal whose names hold every word of `typed`, each with only those. All of them for no word. */
export function finding(hosts: readonly HostNow[], typed: string): readonly HostNow[] {
  if (typed.trim() === '') return hosts
  const found = finder(typed)
  return hosts.flatMap((now) => {
    const isFound = ({ name, label, ownTitle, title, folder, branch }: HostSession) =>
      found(name, label, ownTitle, title, folderName(folder), branch, now.host.name)
    const sessions = now.sessions.list.filter(isFound)
    const crashed = now.sessions.crashed?.filter(isFound) ?? []
    const terminals = now.terminals.list.filter((terminal) =>
      found(terminalName(terminal), folderName(terminal.folder), now.host.name)
    )
    if (sessions.length + crashed.length + terminals.length === 0) return []
    return [{ ...now, sessions: { ...now.sessions, list: sessions, crashed }, terminals: { ...now.terminals, list: terminals } }]
  })
}

/** The home: what needs the user first, then each host's other sessions that are in no group, each under the one that started it. */
export function homeOf(hosts: readonly HostNow[]): Home {
  const needsYou = hosts.flatMap((now) =>
    needingIn(now.sessions).map((session): HomeRow => {
      return { host: now.host, session, live: isLive(now), child: false, startedBy: session.parentName }
    })
  )
  const noNetwork =
    hosts.length > 0 &&
    hosts.every(({ state }) => state.state === 'offline' && state.problem.kind === 'noNetwork')
  const times = hosts.map(({ sessions }) => sessions.asOf).filter((asOf) => asOf !== null)
  return {
    needsYou: needsYou.sort((a, b) => (b.session.since ?? 0) - (a.session.since ?? 0)),
    terminalsNeedYou: hosts.flatMap((now) => terminalsOf(now).filter(needs)),
    hosts: hosts.map((now) => ({ now, rows: rowsOf(now), terminals: terminalsOf(now).filter((row) => !needs(row)) })),
    noNetwork,
    asOf: times.length > 0 ? Math.max(...times) : null
  }
}

const needs = ({ terminal }: TerminalInHome) => reportedIn(terminal)?.state === 'waiting'

function terminalsOf({ host, state, terminals }: HostNow): TerminalInHome[] {
  const live = state.state === 'online' && terminals.current
  return terminals.list.map((terminal) => ({ host, terminal, live }))
}

/** The threads of the sessions that are in `group`, in its order. */
const threadsIn = (panels: HostPanels, group: string): readonly string[] =>
  (panels.owners.get(ownerKey({ kind: 'group', group })) ?? []).flatMap(({ shows }) => (shows.kind === 'session' ? [shows.session] : []))

/** `tops` and all that is under them. A list has parents before their children. */
export function withThoseUnder(list: readonly HostSession[], tops: ReadonlySet<number>): ReadonlySet<number> {
  const all = new Set(tops)
  for (const { id, parentId } of list) if (parentId !== null && all.has(parentId)) all.add(id)
  return all
}

function rowsOf(now: HostNow): HomeRow[] {
  const { host, sessions, panels } = now
  const live = isLive(now)
  const threads = new Set((panels.groups ?? []).flatMap(({ id }) => threadsIn(panels, id)))
  const tops = sessions.list.flatMap(({ id, thread }) => (thread !== undefined && threads.has(thread) ? [id] : []))
  const grouped = withThoseUnder(sessions.list, new Set(tops))
  const shown = sessions.list.filter(({ id, state }) => state !== 'waiting' && !grouped.has(id))
  const ids = new Set(shown.map(({ id }) => id))
  // The list has parents before their children, so a session is under the
  // nearest row over it that is not a child.
  const under = (session: HostSession) => session.parentId !== null && ids.has(session.parentId)
  return shown.map((session, index) => {
    const next = shown[index + 1]
    return {
      host,
      session,
      live,
      child: under(session) && (next && under(next) ? 'more' : 'last'),
      startedBy: under(session) ? null : session.parentName
    }
  })
}

/**
 * What keeps a host away, the same through one attempt after another. Null for
 * one that is online, or on its way: at its first attempt, or at the first
 * after its connection ended.
 */
export function awayOf(state: HostState): HostProblem | null {
  if (state.state === 'offline') return state.problem
  if (state.state === 'online' || state.after === null) return null
  const ended = state.after.kind === 'lost' || state.after.kind === 'hostClosed'
  return ended ? null : state.after
}

/** How long since `since`, as short as it can be said. */
export function ago(since: number, now: number): string {
  const minutes = Math.floor(Math.max(0, now - since) / 60_000)
  if (minutes < 1) return 'now'
  if (minutes < 60) return `${minutes}m`
  const hours = Math.floor(minutes / 60)
  return hours < 24 ? `${hours}h` : `${Math.floor(hours / 24)}d`
}

/** `at` as the time of day, with the day when it is not today. */
export function clockTime(at: number, now: number): string {
  const [then, today] = [new Date(at), new Date(now)]
  const two = (n: number) => String(n).padStart(2, '0')
  const time = `${two(then.getHours())}:${two(then.getMinutes())}`
  if (then.toDateString() === today.toDateString()) return time
  return `${time} on ${then.getFullYear()}-${two(then.getMonth() + 1)}-${two(then.getDate())}`
}

/** What a session is called where its title does not stand beside its name. A list kept by an older app has only the name. */
export function calledOf({ label, ownTitle, name }: Pick<HostSession, 'label' | 'ownTitle' | 'name'>): string {
  return label ?? ownTitle ?? name
}

/** `/home/me/work/storefront` as `storefront`: a row has no room for the rest. */
export function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path
}
