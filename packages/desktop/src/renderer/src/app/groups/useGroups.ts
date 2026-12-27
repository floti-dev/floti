import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { EMPTY_ARRANGEMENT, paneId, type Arrangement } from '@floti/core/types'
import type { KeptGroup, KeptPanels } from '../../../../shared/host/protocol'
import { groupKey } from '../arrangements'
import { bridgeFor } from '../bridge'
import type { ArrangementsState } from '../useArrangements'
import { useHostStates } from '../useHostStates'
import { endedHere, panelsHere, threadOf, type EndedInGroup, type HostFacts, type PanelHere } from './listed'
import { askKey, NO_MEMORY, removalRefused, syncGroup, type GroupAsk, type GroupMemory } from './sync'

/** What a host said of its groups. */
export interface KnownGroups {
  groups: readonly KeptGroup[]
  panels: KeptPanels
}

/** The groups each host keeps, in the person's order. A host that keeps none, or cannot be asked, has no entry. */
export interface GroupLists {
  of: ReadonlyMap<string, readonly KeptGroup[]>
  panels: ReadonlyMap<string, KeptPanels>
  /** What each host said last, one that is away now with them. */
  known: ReadonlyMap<string, KnownGroups>
  /** Whether a host has a group, true while it has not said. */
  has: (host: string, group: string) => boolean
}

export function useGroupLists(hosts: readonly string[]): GroupLists {
  const listed = useHostStates('groups:list', hosts)
  const panels = useHostStates('panels:list', hosts)
  const [last, setLast] = useState<{ listed: typeof listed; panels: typeof panels; known: GroupLists['known'] }>({ listed, panels, known: new Map() })
  let { known } = last
  if (last.listed !== listed || last.panels !== panels) {
    const told = [...listed].flatMap(([host, { groups }]) => {
      const there = panels.get(host)
      return there === undefined ? [] : [[host, { groups, panels: there }] as const]
    })
    known = new Map([...known, ...told])
    setLast({ listed, panels, known })
  }
  return useMemo(() => {
    const of = new Map([...listed].map(([host, { groups }]) => [host, groups] as const))
    return { of, panels, known, has: (host, group) => of.get(host)?.some(({ id }) => id === group) ?? true }
  }, [listed, panels, known])
}

const panelsOfGroup = (panels: KeptPanels | undefined, group: string): KeptPanels['owners'][number] | undefined =>
  panels?.owners.find(({ owner }) => owner.kind === 'group' && owner.group === group)

/** The sessions a host lists in a group, by their threads. */
export const groupThreads = (panels: KeptPanels | undefined, group: string): string[] =>
  (panelsOfGroup(panels, group)?.panels ?? []).flatMap(({ shows }) => (shows.kind === 'session' ? [shows.session] : []))

/** Takes a session a person closed out of the groups of its host. One that comes back by itself, after a crash or a resume, was not closed. */
export function leaveGroups(lists: GroupLists, host: string, thread: string | undefined): void {
  if (thread === undefined) return
  for (const { owner, panels } of lists.panels.get(host)?.owners ?? []) {
    if (owner.kind !== 'group') continue
    for (const { id, shows } of panels) {
      if (shows.kind !== 'session' || shows.session !== thread) continue
      bridgeFor(host)
        .invoke('panels:remove', { panel: id })
        .catch((error: unknown) => console.warn(`groups: panel ${String(id)} stays: ${(error as Error).message}`))
    }
  }
}

/** What a person or an agent changes of a host's groups. Each fails with the host's sentence. */
export const groupAsks = {
  /** Makes a group with these sessions in it, by their threads, and answers its id. */
  make: async (host: string, name: string, sessions: string[] = []): Promise<string> =>
    (await bridgeFor(host).invoke('groups:add', { name, sessions })).id,
  rename: (host: string, group: string, name: string): Promise<void> => bridgeFor(host).invoke('groups:rename', { group, name }),
  /** Ends no session and no terminal. */
  remove: (host: string, group: string): Promise<void> => bridgeFor(host).invoke('groups:remove', { group }),
  order: (host: string, groups: string[]): Promise<void> => bridgeFor(host).invoke('groups:order', { groups }),
  /** Puts a session in a group, by its thread, and answers the number of its panel. */
  addSession: async (host: string, group: string, session: string): Promise<number> =>
    (await bridgeFor(host).invoke('panels:add', { owner: { kind: 'group', group }, shows: { kind: 'session', session }, kept: true })).id,
  removePanel: (host: string, panel: number): Promise<void> => bridgeFor(host).invoke('panels:remove', { panel })
}

export interface GroupsDeps {
  lists: GroupLists
  /** Whether a host has said which sessions and terminals it has. Until then none of a group's is taken for gone. */
  hasTold: (host: string) => boolean
  factsOf: (host: string) => HostFacts
  arrangements: Pick<ArrangementsState, 'groups' | 'groupLeft' | 'commitAt' | 'showGroup' | 'makeGroup'>
  onProblem: (message: string) => void
}

export interface GroupInside {
  /** Its sessions, by their panels' ids. */
  sessions: readonly string[]
  /** How many panels it has, its sessions' among them. */
  panels: number
  /** Its sessions that ended and can be resumed. */
  ended: readonly EndedInGroup[]
  /** Its panels as they stand on this device, or would once it is opened. */
  arrangement: Arrangement
}

export interface Groups {
  /** What a group has, as its host said last. */
  inside: (host: string, group: string) => GroupInside
  /** Whether a group that is held was brought together with its host's list: from then on what goes from it goes there too. */
  isSynced: (host: string, group: string) => boolean
  show: (host: string, group: string) => void
  /** Makes a group of what is on show on `host`. False when the host would not. */
  make: (host: string, name: string, isChild: (id: number) => boolean) => Promise<boolean>
  /** Makes a group with nothing in it, and shows it. False when the host would not. */
  makeEmpty: (host: string, name: string) => Promise<boolean>
  rename: (host: string, group: string, name: string) => void
  /** Removes a group. It ends nothing. */
  remove: (host: string, group: string) => void
}

/** The window's groups: each brought together with its host's list for as long as it is held, and what a person does with one. */
export function useGroups({ lists, hasTold, factsOf, arrangements, onProblem }: GroupsDeps): Groups {
  const { groups, groupLeft, commitAt, showGroup, makeGroup } = arrangements
  const memory = useRef(new Map<string, GroupMemory>())
  /** Counts what a host refused, which is read again. */
  const [refusals, setRefusals] = useState(0)

  /** The panels of a group this window can show, or null while its host has not said all it takes to know them. */
  const panelsIn = useCallback(
    (host: string, group: string): readonly PanelHere[] | null => {
      const owner = hasTold(host) ? panelsOfGroup(lists.panels.get(host), group) : undefined
      return owner === undefined ? null : panelsHere(owner.panels, factsOf(host))
    },
    [lists, hasTold, factsOf]
  )

  useEffect(() => {
    const ask = async (key: string, host: string, group: string, asked: GroupAsk): Promise<void> => {
      const facts = factsOf(host)
      if (asked.ask === 'keep') return void (await bridgeFor(host).invoke('panels:keep', { panel: asked.panel }))
      if (asked.ask === 'remove') {
        try {
          await bridgeFor(host).invoke('panels:remove', { panel: asked.panel })
        } catch (error) {
          memory.current.set(key, removalRefused(memory.current.get(key) ?? NO_MEMORY, asked.panel))
          setRefusals((count) => count + 1)
          throw error
        }
        return
      }
      const maker = asked.maker === null ? undefined : threadOf(facts, asked.maker)
      await bridgeFor(host).invoke('panels:add', {
        owner: { kind: 'group', group },
        shows: asked.shows,
        kept: asked.kept,
        ...(maker === undefined ? {} : { maker })
      })
    }
    for (const key of memory.current.keys()) if (!groups.has(key)) memory.current.delete(key)
    for (const [key, { host, group, arrangement }] of groups) {
      const here = panelsIn(host, group)
      if (here === null) continue
      const before = memory.current.get(key) ?? NO_MEMORY
      const facts = factsOf(host)
      const synced = syncGroup(arrangement, here, before, facts)
      memory.current.set(key, synced.memory)
      if (synced.arrangement !== arrangement) {
        // One that was changed meanwhile is brought together when it is drawn.
        commitAt(key, (now): Arrangement =>
          now.tiled.places === arrangement.tiled.places && now.marks === arrangement.marks ? syncGroup(now, here, before, facts).arrangement : now
        )
      }
      for (const each of synced.asks) {
        ask(key, host, group, each).catch((error: unknown) => console.warn(`groups: ${askKey(each)}: ${(error as Error).message}`))
      }
    }
  }, [groups, panelsIn, factsOf, commitAt, refusals])

  const told = useCallback(
    (asked: Promise<unknown>): Promise<boolean> =>
      asked.then(
        () => true,
        (error: unknown) => {
          onProblem((error as Error).message)
          return false
        }
      ),
    [onProblem]
  )
  const show = (host: string, group: string): void =>
    showGroup(host, group, (arrangement) => {
      const here = panelsIn(host, group)
      return here === null ? arrangement : syncGroup(arrangement, here, NO_MEMORY, factsOf(host)).arrangement
    })
  return {
    inside: (host, group) => {
      const facts = factsOf(host)
      const listed = panelsOfGroup(lists.known.get(host)?.panels, group)?.panels ?? []
      const here = panelsHere(listed, facts)
      const held = groups.get(groupKey(host, group))?.arrangement
      return {
        sessions: here.flatMap(({ ref }) => (ref.kind === 'session' ? [paneId(ref)] : [])),
        panels: here.length,
        ended: hasTold(host) ? endedHere(listed, facts) : [],
        arrangement: held ?? syncGroup(groupLeft(host, group) ?? EMPTY_ARRANGEMENT, here, NO_MEMORY, facts).arrangement
      }
    },
    isSynced: (host, group) => memory.current.has(groupKey(host, group)),
    show,
    make: (host, name, isChild) =>
      told(
        groupAsks
          .make(host, name)
          // Its panels are added as it is shown, each with whose it is.
          .then((id) => makeGroup(id, (session) => isChild(session.id)))
      ),
    makeEmpty: (host, name) =>
      told(groupAsks.make(host, name).then((id) => show(host, id))),
    rename: (host, group, name) => void told(groupAsks.rename(host, group, name)),
    remove: (host, group) => void told(groupAsks.remove(host, group))
  }
}
