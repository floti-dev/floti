import type { KeptGroup, KeptPanel } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { ownerKey } from '../runtime/panels'
import type { Host, HostPanels, HostRuntime, HostSession } from '../runtime/types'
import { calledOf, finder, type HostNow, isLive } from './home'

/** A group in the list. */
export interface GroupInHome {
  readonly host: Host
  readonly group: KeptGroup
  /** What its sessions are called, in its order. */
  readonly sessions: readonly string[]
  /** Whether one of its sessions, or of those they started, waits for the user. */
  readonly needsYou: boolean
  /** False until its host has given its list: the row is as it was. */
  readonly live: boolean
}

/** What a host keeps in `group`. */
export const panelsIn = (panels: HostPanels, group: string): readonly KeptPanel[] =>
  panels.owners.get(ownerKey({ kind: 'group', group })) ?? []

/** A session that can be put in a group. */
export interface Joinable {
  readonly session: HostSession
  readonly thread: string
}

/** The sessions that can be put in a group: a child session and a command come with the one that started them. */
export const joinable = (list: readonly HostSession[]): readonly Joinable[] =>
  list.flatMap((session) => (session.parentId === null && session.command === null && session.thread !== undefined ? [{ session, thread: session.thread }] : []))

/** Whether the session that is `thread` is in `group`. */
export const isInGroup = (panels: HostPanels, group: string, thread: string): boolean =>
  panelsIn(panels, group).some(({ shows }) => shows.kind === 'session' && shows.session === thread)

/** Puts the session that is `session` at the end of a group. One that is in it stays where it is. */
export const addToGroup = (host: Pick<HostRuntime, 'request'>, group: string, session: string): Promise<unknown> =>
  host.request('panels:add', { owner: { kind: 'group', group }, shows: { kind: 'session', session }, kept: true })

/** The groups of every host, in each one's order: those with every word of `typed` in their own name or their sessions'. */
export function groupsOf(hosts: readonly HostNow[], typed = ''): readonly GroupInHome[] {
  const found = finder(typed)
  return hosts.flatMap((now) => {
    const { host, sessions, panels } = now
    const live = isLive(now)
    return (panels.groups ?? []).flatMap((group): GroupInHome[] => {
      const inIt = panelsIn(panels, group.id).flatMap(({ shows, session: was }) => {
        if (shows.kind !== 'session') return []
        const session = sessions.list.find(({ thread }) => thread === shows.session) ?? null
        const name = session ? calledOf(session) : was?.name
        return name === undefined ? [] : [{ name, session }]
      })
      const names = inIt.map(({ name }) => name)
      if (!found(group.name, ...names, host.name)) return []
      const own = new Set(inIt.flatMap(({ session }) => (session ? [session.id] : [])))
      return [{ host, group, sessions: names, needsYou: live && waitsUnder(sessions.list, own), live }]
    })
  })
}

/** Whether one of `tops`, or one under them, waits for the user. A list has parents before their children. */
function waitsUnder(list: readonly HostSession[], tops: ReadonlySet<number>): boolean {
  const under = new Set(tops)
  return list.some(({ id, parentId, state }) => {
    if (parentId !== null && under.has(parentId)) under.add(id)
    return state === 'waiting' && under.has(id)
  })
}
