import {
  arrangementsFromTabs,
  fromSavedArrangement,
  GROUP_OWNER_PREFIX,
  isPersistable,
  LOCAL_HOST_KEY,
  panelsOf,
  replaceSessions,
  toSavedArrangement,
  type Arrangement,
  type SavedPaneLayout,
  type SessionRef,
  type TabFacts
} from '@floti/core/types'
import type { DesktopBridge } from '../../../shared/ipc'
import type { Arrangements, HeldArrangement, PageRef } from './arrangements'

/**
 * The arrangements `desktop.db` keeps, as this window reads and writes them.
 *
 * Each is kept by its session's owner name, which outlives the session's row
 * on its host: the id of its conversation. A session that has none yet, or
 * never has, is known by its row until then (`ownerName`).
 */
export type KeptMap = Map<string, Arrangement>

/** An owner on a host, as one string. */
export const keptName = (host: string, owner: string): string => JSON.stringify([host, owner])

/** What a session's arrangement is kept by. */
export const ownerName = (id: number, conversation: string | null | undefined): string => conversation ?? `row-${String(id)}`

/** What a group's arrangement is kept by, and the group an owner is, or null for any other. */
export const groupOwner = (group: string): string => `${GROUP_OWNER_PREFIX}${group}`
export const groupOfOwner = (owner: string): string | null => (owner.startsWith(GROUP_OWNER_PREFIX) ? owner.slice(GROUP_OWNER_PREFIX.length) : null)

const warn = (error: unknown): void => console.warn(`arrangements: ${(error as Error).message}`)

/** The tabs of an earlier build, to be brought over once. */
export interface EarlierTabs extends TabFacts {
  saved: SavedPaneLayout | null
  /** Whether what says whose a tab is has still to come. */
  isWaiting?: boolean
}

export interface KeptArrangements {
  /** What the last run left for this owner, or this one since. */
  get: (host: string, owner: string) => Arrangement | undefined
  /** When what is kept for this owner was last changed or shown, as it was read, or null where that is not known. */
  usedAt: (host: string, owner: string) => number | null
  /** What is kept for this owner on each host, by the host. */
  onHosts: (owner: string) => Map<string, Arrangement>
  /** Everything kept, whoever's it is, but what is under these names (`keptName`). */
  allBut: (over: ReadonlySet<string>) => Arrangement[]
  /** Forgets what is kept for an owner. */
  forget: (host: string, owner: string) => void
  /** Every owner, the one changed last first, as they were read. */
  owners: () => Array<{ host: string; owner: string }>
  /**
   * What is kept for a session whose owner name is `owner`. One kept under its
   * row, from before it was known to be in a conversation, is its
   * conversation's from here on.
   */
  ofSession: (session: SessionRef, owner: string) => Arrangement | undefined
  /** Puts sessions in the place of the ones they took up, by row id on one host, and writes each arrangement that changes. */
  replace: (pairs: ReadonlyMap<number, number>, host: string) => void
  /** Reads them, once. True when an earlier build's tabs are still to be brought over. */
  read: () => Promise<boolean>
  /** Brings those over, and answers the page that was in front, if one was. */
  bringOver: (tabs: EarlierTabs) => Promise<PageRef | null>
  /**
   * Writes what changed since the last time, the one on show last, so that it
   * is read first. One that is not `known` yet, as its host has not told what
   * is there, is left as it was written.
   */
  save: (window: Arrangements, ownerOf: (held: HeldArrangement) => string, known?: (held: HeldArrangement) => boolean) => void
  /** Forgets the arrangements of groups that are gone, and answers them. */
  dropGroups: (hasGroup: (host: string, group: string) => boolean) => Array<{ host: string; owner: string; arrangement: Arrangement }>
}

export function createKeptArrangements(bridge: Pick<DesktopBridge, 'invoke'>): KeptArrangements {
  /** The one changed last is last. */
  let kept: KeptMap = new Map()
  let order: Array<{ host: string; owner: string }> = []
  const usedAt = new Map<string, number>()
  /** What is written, as JSON, by name. */
  const written = new Map<string, string>()
  /** The owner each arrangement of the window was last written for, by its key. */
  const ownerAt = new Map<string, string>()
  let lastShown: string | null = null

  const rename = (host: string, from: string, to: string): void => {
    const [old, now] = [keptName(host, from), keptName(host, to)]
    const json = written.get(old)
    if (kept.has(old)) {
      kept.delete(now)
      kept = new Map([...kept].map(([name, arrangement]) => [name === old ? now : name, arrangement]))
    }
    written.delete(old)
    if (json === undefined) return
    written.set(now, json)
    bridge.invoke('ownArrangements:rename', { host, from, to }).catch(warn)
  }

  const forget = (host: string, owner: string): void => {
    const name = keptName(host, owner)
    kept.delete(name)
    if (written.delete(name)) bridge.invoke('ownArrangements:remove', { host, owner }).catch(warn)
  }

  return {
    get: (host, owner) => kept.get(keptName(host, owner)),
    owners: () => order,
    usedAt: (host, owner) => usedAt.get(keptName(host, owner)) ?? null,
    onHosts: (owner) =>
      new Map(
        [...kept].flatMap(([name, arrangement]) => {
          const [host, its] = JSON.parse(name) as [string, string]
          return its === owner ? [[host, arrangement] as const] : []
        })
      ),
    allBut: (over) => [...kept].flatMap(([name, arrangement]) => (over.has(name) ? [] : [arrangement])),
    forget,
    ofSession: ({ id, host }, owner) => {
      const [on, row] = [host ?? LOCAL_HOST_KEY, ownerName(id, null)]
      if (owner !== row && !kept.has(keptName(on, owner)) && kept.has(keptName(on, row))) rename(on, row, owner)
      return kept.get(keptName(on, owner))
    },
    replace: (pairs, host) => {
      for (const [from, to] of pairs) {
        const row = ownerName(from, null)
        if (kept.has(keptName(host, row))) rename(host, row, ownerName(to, null))
      }
      // In the order they were changed in, so that the one used last stays that.
      for (const [name, arrangement] of kept) {
        const now = replaceSessions(arrangement, pairs, host)
        if (now === arrangement) continue
        kept.set(name, now)
        const layout = toSavedArrangement(now)
        const json = JSON.stringify(layout)
        if (!written.has(name) || written.get(name) === json) continue
        written.set(name, json)
        const [on, owner] = JSON.parse(name) as [string, string]
        bridge.invoke('ownArrangements:write', { host: on, owner, layout }).catch(warn)
      }
      // The one on show is written again after them.
      lastShown = null
    },
    read: async () => {
      const read = await bridge.invoke('ownArrangements:read')
      order = read.kept.map(({ host, owner }) => ({ host, owner }))
      for (const { host, owner, layout, usedAt: at } of [...read.kept].reverse()) {
        if (at !== undefined) usedAt.set(keptName(host, owner), at)
        kept.set(keptName(host, owner), fromSavedArrangement(layout))
        written.set(keptName(host, owner), JSON.stringify(layout))
      }
      return !read.tabsBroughtOver
    },
    bringOver: async ({ saved, ...facts }) => {
      const { arrangements, shown, pageShown } = arrangementsFromTabs(saved, facts)
      const front = shown === null ? undefined : arrangements[shown]
      const all = [...(front === undefined ? [] : [front]), ...arrangements.filter((each) => each !== front)]
      const isFirst = await bridge.invoke('ownArrangements:bringOver', {
        kept: all.map(({ host, owner, arrangement }) => ({ host, owner, layout: toSavedArrangement(arrangement) }))
      })
      if (!isFirst) return null
      for (const { host, owner, arrangement } of [...all].reverse()) {
        if (kept.has(keptName(host, owner))) continue
        kept.set(keptName(host, owner), arrangement)
        written.set(keptName(host, owner), JSON.stringify(toSavedArrangement(arrangement)))
        order.unshift({ host, owner })
      }
      return pageShown as PageRef | null
    },
    dropGroups: (hasGroup) =>
      [...kept].flatMap(([name, arrangement]) => {
        const [host, owner] = JSON.parse(name) as [string, string]
        const group = groupOfOwner(owner)
        if (group === null || hasGroup(host, group)) return []
        forget(host, owner)
        return [{ host, owner, arrangement }]
      }),
    save: (window, ownerOf, known = () => true) => {
      const held = [...window.all].filter(([, one]) => known(one)).sort(([a], [b]) => Number(a === window.shown) - Number(b === window.shown))
      /** One behind it is written later than it was, so it is written again. */
      let isBehindWritten = false
      for (const [key, one] of held) {
        const { host, arrangement } = one
        const owner = ownerOf(one)
        const before = ownerAt.get(key)
        if (before !== undefined && before !== owner) rename(host, before, owner)
        ownerAt.set(key, owner)
        const name = keptName(host, owner)
        if (kept.get(name) !== arrangement || key === window.shown) kept.delete(name)
        kept.set(name, arrangement)
        if (!panelsOf(arrangement).some(isPersistable)) {
          if (written.delete(name)) bridge.invoke('ownArrangements:remove', { host, owner }).catch(warn)
          continue
        }
        const layout = toSavedArrangement(arrangement)
        const json = JSON.stringify(layout)
        if (written.get(name) === json && (key !== window.shown || (lastShown === key && !isBehindWritten))) continue
        if (key !== window.shown) isBehindWritten = true
        written.set(name, json)
        bridge.invoke('ownArrangements:write', { host, owner, layout }).catch(warn)
      }
      if (window.shown === null || held.some(([key]) => key === window.shown)) lastShown = window.shown
    }
  }
}
