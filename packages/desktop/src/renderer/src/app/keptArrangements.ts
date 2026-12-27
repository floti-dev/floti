import {
  arrangementsFromTabs,
  fromSavedArrangement,
  isPersistable,
  panelsOf,
  toSavedArrangement,
  type Arrangement,
  type SavedPaneLayout,
  type SessionRef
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

const nameOf = (host: string, owner: string): string => JSON.stringify([host, owner])

/** What a session's arrangement is kept by. */
export const ownerName = (id: number, conversation: string | null | undefined): string => conversation ?? `row-${String(id)}`

const GROUP = 'group:'
/** What a group's arrangement is kept by, and the group an owner is, or null for any other. */
export const groupOwner = (group: string): string => `${GROUP}${group}`
export const groupOfOwner = (owner: string): string | null => (owner.startsWith(GROUP) ? owner.slice(GROUP.length) : null)

const warn = (error: unknown): void => console.warn(`arrangements: ${(error as Error).message}`)

/** The tabs of an earlier build, to be brought over once. */
export interface EarlierTabs {
  saved: SavedPaneLayout | null
  /** The owner a session's tab gets, or null for a session that is gone. */
  ownerOf: (session: SessionRef) => string | null
}

export interface KeptArrangements {
  /** What the last run left for this owner, or this one since. */
  get: (host: string, owner: string) => Arrangement | undefined
  /** Every owner, the one changed last first, as they were read. */
  owners: () => Array<{ host: string; owner: string }>
  /** Changes every one of them: a session replaced by another. */
  change: (op: (arrangement: Arrangement) => Arrangement) => void
  /** Reads them, once. True when an earlier build's tabs are still to be brought over. */
  read: () => Promise<boolean>
  /** Brings those over, and answers the page that was in front, if one was. */
  bringOver: (tabs: EarlierTabs) => Promise<PageRef | null>
  /** Writes what changed since the last time, the one on show last, so that it is read first. */
  save: (window: Arrangements, ownerOf: (held: HeldArrangement) => string) => void
}

export function createKeptArrangements(bridge: Pick<DesktopBridge, 'invoke'>): KeptArrangements {
  let kept: KeptMap = new Map()
  let order: Array<{ host: string; owner: string }> = []
  /** What is written, as JSON, by name. */
  const written = new Map<string, string>()
  /** The owner each arrangement of the window was last written for, by its key. */
  const ownerAt = new Map<string, string>()
  let lastShown: string | null = null

  const rename = (host: string, from: string, to: string): void => {
    const [old, now] = [nameOf(host, from), nameOf(host, to)]
    const [arrangement, json] = [kept.get(old), written.get(old)]
    kept.delete(old)
    written.delete(old)
    if (arrangement !== undefined) kept.set(now, arrangement)
    if (json === undefined) return
    written.set(now, json)
    bridge.invoke('ownArrangements:rename', { host, from, to }).catch(warn)
  }

  return {
    get: (host, owner) => kept.get(nameOf(host, owner)),
    owners: () => order,
    change: (op) => {
      kept = new Map([...kept].map(([name, arrangement]) => [name, op(arrangement)]))
    },
    read: async () => {
      const read = await bridge.invoke('ownArrangements:read')
      order = read.kept.map(({ host, owner }) => ({ host, owner }))
      for (const { host, owner, layout } of read.kept) {
        kept.set(nameOf(host, owner), fromSavedArrangement(layout))
        written.set(nameOf(host, owner), JSON.stringify(layout))
      }
      return !read.tabsBroughtOver
    },
    bringOver: async ({ saved, ownerOf }) => {
      const { arrangements, shown, pageShown } = arrangementsFromTabs(saved, ownerOf)
      const front = shown === null ? undefined : arrangements[shown]
      const all = [...(front === undefined ? [] : [front]), ...arrangements.filter((each) => each !== front)]
      const isFirst = await bridge.invoke('ownArrangements:bringOver', {
        kept: all.map(({ host, owner, arrangement }) => ({ host, owner, layout: toSavedArrangement(arrangement) }))
      })
      if (!isFirst) return null
      for (const { host, owner, arrangement } of all) {
        if (kept.has(nameOf(host, owner))) continue
        kept.set(nameOf(host, owner), arrangement)
        written.set(nameOf(host, owner), JSON.stringify(toSavedArrangement(arrangement)))
        order.push({ host, owner })
      }
      return pageShown as PageRef | null
    },
    save: (window, ownerOf) => {
      const held = [...window.all].sort(([a], [b]) => Number(a === window.shown) - Number(b === window.shown))
      for (const [key, one] of held) {
        const { host, arrangement } = one
        const owner = ownerOf(one)
        const before = ownerAt.get(key)
        if (before !== undefined && before !== owner) rename(host, before, owner)
        ownerAt.set(key, owner)
        const name = nameOf(host, owner)
        kept.set(name, arrangement)
        if (!panelsOf(arrangement).some(isPersistable)) {
          if (written.delete(name)) bridge.invoke('ownArrangements:remove', { host, owner }).catch(warn)
          continue
        }
        const layout = toSavedArrangement(arrangement)
        const json = JSON.stringify(layout)
        if (written.get(name) === json && (key !== window.shown || lastShown === key)) continue
        written.set(name, json)
        bridge.invoke('ownArrangements:write', { host, owner, layout }).catch(warn)
      }
      lastShown = window.shown
    }
  }
}
