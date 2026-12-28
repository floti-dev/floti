import { useEffect, useRef, useState } from 'react'
import { EMPTY_ARRANGEMENT, sessionsOf, type SessionRef } from '@floti/core/types'
import { groupKey } from '../arrangements'
import type { ArrangementsState } from '../useArrangements'
import { nameOfTogether } from './naming'
import { groupAsks, groupThreads, type GroupLists } from './useGroups'

export interface TogetherDeps {
  lists: GroupLists
  /** Whether a host has said which sessions it has. */
  hasTold: (host: string) => boolean
  arrangements: Pick<ArrangementsState, 'all' | 'shown' | 'kin' | 'makeGroup' | 'comeApart' | 'settled'>
  /** What a host names a session by in a group, or undefined for one that says none. */
  threadOf: (session: SessionRef) => string | undefined
  nameOf: (session: SessionRef) => string
  onProblem: (message: string) => void
}

/** The group a host has with all of these sessions, by their threads: the one with the fewest others. */
export function groupWithAll({ of, panels }: Pick<GroupLists, 'of' | 'panels'>, host: string, threads: readonly string[]): string | undefined {
  return (of.get(host) ?? [])
    .map(({ id }) => ({ id, has: groupThreads(panels.get(host), id) }))
    .filter(({ has }) => threads.every((thread) => has.includes(thread)))
    .sort((a, b) => a.has.length - b.has.length)[0]?.id
}

/** A group its host made, until it lists it: by the key of the arrangement that is to be its. */
interface Made {
  host: string
  group: string
  names: boolean
  /** How many sessions it is made for: fewer are left if one was closed meanwhile. */
  least: number
}

/**
 * Two sessions that stand for themselves are together only in a group. This is
 * the one place that makes it: of an arrangement a session was just put in, by
 * whatever did that, and of one from before there was this rule, the first time
 * it is shown. A group its host has with the same sessions is used, so that it
 * is made once and not once on each device.
 *
 * The panels stand where they were put meanwhile, and the arrangement becomes
 * the group's as the host lists it. Where the host makes none, it is as it was
 * before. A host that keeps no groups has them stand together as they are.
 *
 */
export interface Together {
  /** The key of the group that was just made here and whose name is asked for, or null. */
  naming: string | null
  /** Its name is given, or left as it is. */
  named: () => void
  /** Makes what is in the arrangement on show a group with this name. */
  makeOf: (name: string) => void
}

export function useTogether({ lists, hasTold, arrangements, threadOf, nameOf, onProblem }: TogetherDeps): Together {
  const { all, shown, kin, makeGroup, comeApart, settled } = arrangements
  const [made, setMade] = useState<ReadonlyMap<string, Made>>(new Map())
  /** What is asked for at this moment, as the effect may run again before `made` is drawn, and what was refused. */
  const asking = useRef(new Set<string>())
  const [naming, setNaming] = useState<string | null>(null)
  // Whoever went on left the name as it is.
  if (naming !== null && shown !== naming) setNaming(null)

  const ask = (key: string, host: string, name: string, threads: string[], how: Pick<Made, 'names' | 'least'>): Promise<void> => {
    asking.current.add(key)
    return groupAsks.make(host, name, threads).then((group) => setMade((now) => new Map(now).set(key, { host, group, ...how })))
  }

  useEffect(() => {
    if (!settled) return
    const forget = (key: string): void => {
      asking.current.delete(key)
      setMade((now) => new Map([...now].filter(([each]) => each !== key)))
    }
    const become = (key: string, host: string, group: string, names: boolean): void => {
      makeGroup(key, group)
      if (names && shown === key) setNaming(groupKey(host, group))
    }
    for (const [key, { host, group, names, least }] of made) {
      // Its host lists it before anything is shown as it.
      if (lists.of.get(host)?.some(({ id }) => id === group) !== true) continue
      forget(key)
      const arrangement = all.get(key)?.arrangement ?? EMPTY_ARRANGEMENT
      if (sessionsOf(arrangement, kin.parentOf).length >= least) become(key, host, group, names)
      // One was closed or taken away meanwhile.
      else groupAsks.remove(host, group).catch((error: unknown) => console.warn(`groups: ${(error as Error).message}`))
    }
    for (const [key, { host, group, arrangement, coming }] of all) {
      if (group !== undefined || (coming === undefined && key !== shown) || asking.current.has(key) || !lists.of.has(host) || !lists.panels.has(host) || !hasTold(host)) continue
      const sessions = sessionsOf(arrangement, kin.parentOf)
      if (sessions.length < 2) continue
      const threads = sessions.map(threadOf)
      if (!threads.every((thread) => thread !== undefined)) continue
      const names = coming?.names === true
      const there = groupWithAll(lists, host, threads)
      if (there !== undefined) {
        become(key, host, there, false)
        continue
      }
      ask(key, host, nameOfTogether(sessions.map(nameOf)), threads, { names, least: 2 }).catch((error: unknown) => {
        onProblem((error as Error).message)
        // One from before stays as it is, and is not asked for again: nothing was changed that can be put back.
        if (coming === undefined) return
        asking.current.delete(key)
        comeApart(key)
      })
    }
  }, [settled, made, lists, all, shown, kin, hasTold, threadOf, nameOf, makeGroup, comeApart, onProblem])

  return {
    naming,
    named: () => setNaming(null),
    makeOf: (name) => {
      const held = shown === null ? undefined : all.get(shown)
      if (shown === null || held === undefined || asking.current.has(shown)) return
      const sessions = sessionsOf(held.arrangement, kin.parentOf)
      ask(shown, held.host, name, sessions.flatMap((each) => threadOf(each) ?? []), { names: false, least: 1 }).catch((error: unknown) => {
        asking.current.delete(shown)
        onProblem((error as Error).message)
      })
    }
  }
}
