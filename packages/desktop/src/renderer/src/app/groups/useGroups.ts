import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { EMPTY_ARRANGEMENT, holdsPanel, LOCAL_HOST_KEY, paneId, sessionsOf, type Arrangement, type PanelRef, type ParentOf, type SessionRef } from '@floti/core/types'
import type { KeptGroup, KeptPanels } from '../../../../shared/host/protocol'
import { groupKey, hold, putBack } from '../arrangements'
import { bridgeFor } from '../bridge'
import type { ArrangementsState } from '../useArrangements'
import { useHostStates } from '../useHostStates'
import { endedHere, panelsHere, threadOf, type EndedInGroup, type HostFacts, type PanelHere } from './listed'
import { isNamedByFloti } from './naming'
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

export const panelsOfGroup = (panels: KeptPanels | undefined, group: string): KeptPanels['owners'][number] | undefined =>
  panels?.owners.find(({ owner }) => owner.kind === 'group' && owner.group === group)

/** The sessions a host lists in a group, by their threads. */
export const groupThreads = (panels: KeptPanels | undefined, group: string): string[] =>
  (panelsOfGroup(panels, group)?.panels ?? []).flatMap(({ shows }) => (shows.kind === 'session' ? [shows.session] : []))

/** Takes a session a person closed out of the groups of its host. One that comes back by itself, after a crash or a resume, was not closed. `but` are groups that go whole. */
export function leaveGroups(lists: GroupLists, host: string, thread: string | undefined, but: ReadonlySet<string> = new Set()): void {
  if (thread === undefined) return
  for (const { owner, panels } of lists.panels.get(host)?.owners ?? []) {
    if (owner.kind !== 'group' || but.has(owner.group)) continue
    for (const { id, shows } of panels) {
      if (shows.kind !== 'session' || shows.session !== thread) continue
      bridgeFor(host)
        .invoke('panels:remove', { panel: id })
        .catch((error: unknown) => console.warn(`groups: panel ${String(id)} stays: ${(error as Error).message}`))
    }
  }
}

/** The groups a host lists a session in, in the person's order. A session a crash took is known by the row it had. */
export function groupsWith({ of, panels }: Pick<GroupLists, 'of' | 'panels'>, { host, id, thread }: { host: string; id: number; thread: string | undefined }): string[] {
  const has = (group: string): boolean =>
    panelsOfGroup(panels.get(host), group)?.panels.some(
      ({ shows, session }) => shows.kind === 'session' && (shows.session === thread || (thread === undefined && session?.id === id))
    ) === true
  return (of.get(host) ?? []).flatMap(({ id: group }) => (has(group) ? [group] : []))
}

/** The sessions that another device took out of a group: still there, and in no panel its host lists. One that goes on in another row has not left. */
function sessionsLeft(before: Arrangement, after: Arrangement, here: readonly PanelHere[], facts: HostFacts, parentOf: ParentOf): SessionRef[] {
  const stay = new Set(here.flatMap(({ ref }) => (ref.kind === 'session' ? [threadOf(facts, ref)] : [])))
  return sessionsOf(before, parentOf).filter((session) => {
    const thread = threadOf(facts, session)
    return thread !== undefined && !stay.has(thread) && !holdsPanel(after, paneId(session))
  })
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
  arrangements: Pick<
    ArrangementsState,
    'groups' | 'groupLeft' | 'commitAt' | 'showGroup' | 'change' | 'now' | 'kin' | 'takeOut' | 'dissolve' | 'giveBack' | 'takeBack' | 'bringOwn'
  >
  /** What a host's sessions are called, but those another started. */
  sessionNames: (host: string) => readonly string[]
  /** What a session is called. */
  nameOf: (session: SessionRef) => string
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
  /** Shows it as it was left, or with the keyboard in panel `ref` of it. */
  show: (host: string, group: string, ref?: PanelRef) => void
  /** A group's arrangement brought to what its host lists. */
  settled: (host: string, group: string, arrangement: Arrangement) => Arrangement
  /** Takes a session out of a group, which goes as well with its last pair, unless a person named it. */
  takeOut: (host: string, group: string, session: SessionRef) => void
  /**
   * Puts a session in a group, out of group `from` where it is moved: a panel
   * where there is room, else minimized, with what it has open of its own
   * minimized, whether the group is on show or not. Both happen or neither.
   */
  putIn: (host: string, group: string, session: SessionRef, from?: string) => Promise<void>
  /** What takes a session out of all its groups once it is closed. Asked before, while it still has its name. */
  closing: (session: SessionRef) => () => void
  /** Makes a group with nothing in it, and shows it. False when the host would not. */
  makeEmpty: (host: string, name: string) => Promise<boolean>
  rename: (host: string, group: string, name: string) => void
  /** Removes a group, each session with its own arrangement again. It ends nothing. */
  remove: (host: string, group: string) => void
}

/** The window's groups: each brought together with its host's list for as long as it is held, and what a person does with one. */
export function useGroups({ lists, hasTold, factsOf, arrangements, sessionNames, nameOf, onProblem }: GroupsDeps): Groups {
  const { groups, groupLeft, commitAt, showGroup, change, now, kin, takeOut, dissolve, giveBack, takeBack, bringOwn } = arrangements
  const memory = useRef(new Map<string, GroupMemory>())
  /** The groups as they were held last. One that is gone from its host's list and not by this window has things here to give back. */
  const heldLast = useRef<ArrangementsState['groups']>(new Map())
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
    for (const [key, { host, group, arrangement }] of heldLast.current) if (!groups.has(key) && !lists.has(host, group)) giveBack(arrangement)
    heldLast.current = groups
    for (const [key, { host, group, arrangement }] of groups) {
      const here = panelsIn(host, group)
      if (here === null) continue
      const isFirst = !memory.current.has(key)
      const before = memory.current.get(key) ?? NO_MEMORY
      const facts = factsOf(host)
      const synced = syncGroup(arrangement, here, before, facts)
      memory.current.set(key, synced.memory)
      const left = sessionsLeft(arrangement, synced.arrangement, here, facts, kin.parentOf)
      if (left.length > 0) giveBack(arrangement, left)
      if (synced.arrangement !== arrangement) {
        // One that was changed meanwhile is brought together when it is drawn.
        commitAt(key, (now): Arrangement =>
          now.tiled.places === arrangement.tiled.places && now.marks === arrangement.marks ? syncGroup(now, here, before, facts).arrangement : now
        )
      }
      if (isFirst) bringOwn(key)
      for (const each of synced.asks) {
        ask(key, host, group, each).catch((error: unknown) => console.warn(`groups: ${askKey(each)}: ${(error as Error).message}`))
      }
    }
  }, [groups, lists, panelsIn, factsOf, commitAt, giveBack, bringOwn, kin, refusals])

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
  const settled = (host: string, group: string, arrangement: Arrangement): Arrangement => {
    const here = panelsIn(host, group)
    return here === null ? arrangement : syncGroup(arrangement, here, NO_MEMORY, factsOf(host)).arrangement
  }
  const show = (host: string, group: string, ref?: PanelRef): void => {
    showGroup(host, group, (arrangement) => settled(host, group, arrangement), ref)
  }
  /** A group's arrangement, held from now on as one brought together with its host's list. Null while that is not known. */
  const held = (host: string, group: string): Arrangement | null => {
    const key = groupKey(host, group)
    const here = panelsIn(host, group)
    if (here === null) return null
    const there = now().all.get(key)?.arrangement
    if (there !== undefined) return there
    const facts = factsOf(host)
    const first = syncGroup(groupLeft(host, group) ?? EMPTY_ARRANGEMENT, here, NO_MEMORY, facts)
    const { memory: seen } = syncGroup(first.arrangement, here, first.memory, facts)
    memory.current.set(key, { ...seen, asked: new Set() })
    change((window) => hold(window, key, { session: null, host, group, arrangement: first.arrangement }))
    return first.arrangement
  }
  /** Whether a group goes as one of its sessions leaves: it is its last pair, and has the name Floti gave it. */
  const goesWithLast = (host: string, group: string, arrangement: Arrangement): boolean => {
    const known = lists.known.get(host)
    const name = known?.groups.find(({ id }) => id === group)?.name
    const inIt = sessionsOf(arrangement, kin.parentOf)
    // Those that ended are in it too, and may be resumed there.
    const count = Math.max(inIt.length, groupThreads(known?.panels, group).length)
    return name !== undefined && count < 3 && isNamedByFloti(name, inIt.map(nameOf), sessionNames(host))
  }
  /** Asks a host to remove a group that is gone here already. Where it will not, what changed here is put back, and it answers false. */
  const askRemoval = async (host: string, group: string, sessions: readonly SessionRef[]): Promise<boolean> => {
    const was = now()
    // It is not one that went elsewhere: its sessions have what was theirs.
    heldLast.current = new Map([...heldLast.current].filter(([key]) => key !== groupKey(host, group)))
    const isGone = await told(groupAsks.remove(host, group))
    if (!isGone) takeBack(was, [groupKey(host, group), ...sessions.map(paneId)])
    return isGone
  }
  /** Takes a session out of a group that stays, by its host's `panel` of it. Where the host will not, it is there as before, and it answers false. */
  const askLeave = async (host: string, group: string, session: SessionRef, panel: number): Promise<boolean> => {
    const key = groupKey(host, group)
    const was = now().all.get(key)
    // It is asked for here, and not as the group is brought together with its list.
    const seen = memory.current.get(key) ?? NO_MEMORY
    memory.current.set(key, { ...seen, closing: new Set([...seen.closing, panel]) })
    takeOut(key, session, { goes: false })
    const isGone = await told(groupAsks.removePanel(host, panel))
    if (!isGone) {
      memory.current.set(key, removalRefused(memory.current.get(key) ?? NO_MEMORY, panel))
      if (was !== undefined) change((window) => putBack(window, key, was))
    }
    return isGone
  }
  /** Takes a session out of group `from`, which goes as well with its last pair. False where the host refused. */
  const askOut = async (host: string, from: string, session: SessionRef, thread: string): Promise<boolean> => {
    const arrangement = now().all.get(groupKey(host, from))?.arrangement
    // It has left meanwhile.
    if (arrangement === undefined || !holdsPanel(arrangement, paneId(session))) return true
    if (goesWithLast(host, from, arrangement)) {
      const isGone = askRemoval(host, from, sessionsOf(arrangement, kin.parentOf))
      takeOut(groupKey(host, from), session, { goes: true })
      return isGone
    }
    const panel = panelsOfGroup(lists.panels.get(host), from)?.panels.find(({ shows }) => shows.kind === 'session' && shows.session === thread)
    if (panel !== undefined) return askLeave(host, from, session, panel.id)
    takeOut(groupKey(host, from), session, { goes: false })
    return true
  }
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
    settled,
    takeOut: (host, group, session) => {
      const arrangement = held(host, group)
      if (arrangement === null) return
      const goes = goesWithLast(host, group, arrangement)
      if (goes) void askRemoval(host, group, sessionsOf(arrangement, kin.parentOf))
      takeOut(groupKey(host, group), session, { goes })
    },
    putIn: async (host, group, session, from) => {
      const thread = threadOf(factsOf(host), session)
      if (thread === undefined || held(host, group) === null || (from !== undefined && held(host, from) === null)) return
      let panel: number
      try {
        // The group has it here as its host lists it.
        panel = await groupAsks.addSession(host, group, thread)
      } catch (error) {
        onProblem((error as Error).message)
        return
      }
      if (from === undefined) return
      // What was opened for it there is its own again by now, and comes along.
      if (await askOut(host, from, session, thread)) bringOwn(groupKey(host, group))
      else await askLeave(host, group, session, panel)
    },
    closing: (session) => {
      const { host = LOCAL_HOST_KEY, id } = session
      const thread = threadOf(factsOf(host), session)
      const going = groupsWith(lists, { host, id, thread }).flatMap((group) => {
        const arrangement = held(host, group)
        return arrangement !== null && goesWithLast(host, group, arrangement) ? [{ group, sessions: sessionsOf(arrangement, kin.parentOf) }] : []
      })
      return () => {
        leaveGroups(lists, host, thread, new Set(going.map(({ group }) => group)))
        for (const { group, sessions } of going) {
          void askRemoval(host, group, sessions)
          takeOut(groupKey(host, group), session, { goes: true, closed: true })
        }
      }
    },
    makeEmpty: (host, name) =>
      told(groupAsks.make(host, name).then((id) => show(host, id))),
    rename: (host, group, name) => void told(groupAsks.rename(host, group, name)),
    remove: (host, group) => {
      const key = groupKey(host, group)
      const arrangement = held(host, group) ?? now().all.get(key)?.arrangement ?? groupLeft(host, group) ?? EMPTY_ARRANGEMENT
      // Not held yet where its host has not said what it has: then it is as the last run left it.
      change((window) => hold(window, key, { session: null, host, group, arrangement }))
      void askRemoval(host, group, sessionsOf(arrangement, kin.parentOf))
      dissolve(key)
    }
  }
}
