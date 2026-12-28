import type { KeptGroup, KeptPanel } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { ownerKey } from '../runtime/panels'
import type { Host, HostPanels, HostRuntime, HostSession } from '../runtime/types'
import { calledOf, finder, type HomeRow, type HostNow, isLive, withThoseUnder } from './home'

/** A group in the list. */
export interface GroupInHome {
  readonly host: Host
  readonly group: KeptGroup
  /** Its sessions, in its order, each with those it started after it. */
  readonly rows: readonly HomeRow[]
  /** What its sessions that ended were called. */
  readonly ended: readonly string[]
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

/** The groups of every host, in each one's order: those with every word of `typed` in their own name, or else with the sessions that have. */
export function groupsOf(hosts: readonly HostNow[], typed = ''): readonly GroupInHome[] {
  const found = finder(typed)
  return hosts.flatMap((now) => {
    const { host, sessions, panels } = now
    const live = isLive(now)
    return (panels.groups ?? []).flatMap((group): GroupInHome[] => {
      const isNamed = found(group.name, host.name)
      const inIt = panelsIn(panels, group.id).flatMap(({ shows, session: was }) => {
        if (shows.kind !== 'session') return []
        const session = sessions.list.find(({ thread }) => thread === shows.session) ?? null
        const name = session ? calledOf(session) : was?.name
        return name === undefined || !(isNamed || found(group.name, name, host.name)) ? [] : [{ name, session }]
      })
      if (!isNamed && inIt.length === 0) return []
      const rows = inIt.flatMap(({ session }) => {
        if (session === null) return []
        const under = withThoseUnder(sessions.list, new Set([session.id]))
        const each = sessions.list.filter(({ id }) => under.has(id))
        return each.map((one): HomeRow => ({ host, session: one, live, child: 'last', startedBy: null, group: group.id }))
      })
      return [
        {
          host,
          group,
          rows,
          ended: inIt.flatMap(({ name, session }) => (session === null ? [name] : [])),
          needsYou: live && rows.some(({ session }) => session.state === 'waiting'),
          live
        }
      ]
    })
  })
}
