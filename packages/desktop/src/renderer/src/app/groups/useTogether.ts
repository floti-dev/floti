import { useEffect, useRef, useState } from 'react'
import { EMPTY_ARRANGEMENT, sessionsOf, type SessionRef } from '@floti/core/types'
import { groupKey } from '../arrangements'
import type { ArrangementsState } from '../useArrangements'
import { nameOfTogether } from './naming'
import { groupAsks, groupThreads, panelsOfGroup, type GroupLists } from './useGroups'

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

/**
 * The first group a host lists with the sessions and the name of this one: that
 * itself, but where two devices made one of the same sessions at once. Both
 * then keep the first, and each removes only what it made.
 */
function firstLike({ of, panels }: Pick<GroupLists, 'of' | 'panels'>, host: string, group: string): string {
  const listed = of.get(host) ?? []
  const name = listed.find(({ id }) => id === group)?.name
  const sessionsIn = (id: string): string => JSON.stringify(groupThreads(panels.get(host), id).sort())
  return listed.find((each) => each.name === name && sessionsIn(each.id) === sessionsIn(group))?.id ?? group
}

/** A group its host made, until it lists it: by the key of the arrangement that is to be its. */
interface Made {
  host: string
  group: string
  names: boolean
  /** The sessions it is made for, by their threads: one may be closed meanwhile. */
  threads: readonly string[]
}

/**
 * Two sessions that stand for themselves are together only in a group. This is
 * the one place that makes it: of an arrangement a session was just put in, by
 * whatever did that, and of one from before there was this rule, the first time
 * it is shown. A group its host has with the same sessions is used, so that it
 * is made once and not once on each device.
 *
 * The panels stand where they were put meanwhile, and the arrangement becomes
 * the group's as the host lists it. Where the host makes none, what came goes
 * again, and what was together before stays so until it is shown another time
 * or something joins it. A host that keeps no groups has them stand together
 * as they are.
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
  /** What is asked for at this moment, as the effect may run again before `made` is drawn. */
  const asking = useRef(new Set<string>())
  /** What its host made no group of: it is not asked for again until it is shown another time or something joins it. */
  const refused = useRef(new Set<string>())
  const [naming, setNaming] = useState<string | null>(null)
  // Whoever went on left the name as it is.
  if (naming !== null && shown !== naming) setNaming(null)

  const ask = (key: string, host: string, name: string, threads: string[], names: boolean): Promise<void> => {
    asking.current.add(key)
    return groupAsks.make(host, name, threads).then((group) => setMade((now) => new Map(now).set(key, { host, group, names, threads })))
  }

  useEffect(() => {
    if (!settled) return
    for (const key of refused.current) if (key !== shown) refused.current.delete(key)
    /** What is a group's from here on: `all` still has it as it was. */
    const became = new Set<string>()
    const threadsIn = (key: string): Array<string | undefined> => sessionsOf(all.get(key)?.arrangement ?? EMPTY_ARRANGEMENT, kin.parentOf).map(threadOf)
    const remove = (host: string, group: string): void =>
      void groupAsks.remove(host, group).catch((error: unknown) => console.warn(`groups: ${(error as Error).message}`))
    const forget = (key: string): void => {
      asking.current.delete(key)
      setMade((now) => new Map([...now].filter(([each]) => each !== key)))
    }
    const become = (key: string, host: string, group: string, names: boolean): void => {
      became.add(key)
      makeGroup(key, group)
      if (names && shown === key) setNaming(groupKey(host, group))
    }
    for (const [key, { host, group, names, threads }] of made) {
      // Its host lists it, and in its other list what it has, before anything is shown as it.
      if (lists.of.get(host)?.some(({ id }) => id === group) !== true || panelsOfGroup(lists.panels.get(host), group) === undefined) continue
      forget(key)
      const there = threadsIn(key)
      // One was closed or taken away meanwhile: what is left is asked for anew.
      const isWhole = threads.every((thread) => there.includes(thread))
      const first = isWhole ? firstLike(lists, host, group) : null
      if (first !== group) remove(host, group)
      if (first !== null) become(key, host, first, names)
    }
    for (const [key, { host, group, arrangement, coming }] of all) {
      if (group !== undefined || (coming === undefined && key !== shown) || asking.current.has(key) || became.has(key) || !lists.of.has(host) || !lists.panels.has(host) || !hasTold(host)) continue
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
      if (coming === undefined && refused.current.has(key)) continue
      ask(key, host, nameOfTogether(sessions.map(nameOf)), threads, names).catch((error: unknown) => {
        onProblem((error as Error).message)
        refused.current.add(key)
        // Drawn again, so that what came there since is asked for.
        forget(key)
        comeApart(key, sessions)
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
      ask(shown, held.host, name, sessions.flatMap((each) => threadOf(each) ?? []), false).catch((error: unknown) => {
        asking.current.delete(shown)
        onProblem((error as Error).message)
      })
    }
  }
}
