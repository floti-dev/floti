import { groupKey, putBack, type Arrangements } from '../arrangements'
import { groupAsks } from '../groups/useGroups'
import type { GroupHere } from './plan'

/** A group as it is to be. */
export interface GroupWanted {
  /** Its host's id of it, or any name of its own for one that is to be made. */
  id: string
  name: string
  /** Sessions to be in it, by thread. */
  threads: readonly string[]
}

export type ChangeWindow = (op: (window: Arrangements) => Arrangements) => void

/** Holds a group that was made again, as it was. */
export const heldAgain = (window: Arrangements, host: string, id: string, { arrangement }: GroupHere): Arrangements =>
  putBack(window, groupKey(host, id), { session: null, host, group: id, arrangement })

/** Puts a group that was removed back, under the new id its host gives it. */
async function madeAgain(host: string, group: GroupHere, change: ChangeWindow, isThere: (group: string) => Promise<boolean>): Promise<string> {
  const id = await groupAsks.make(host, group.name, [...group.threads])
  await isThere(id)
  change((window) => heldAgain(window, host, id, group))
  return id
}

const isSameList = (a: readonly string[], b: readonly string[]): boolean => a.length === b.length && a.every((each, at) => each === b[at])

/** What takes one change back, in the order they were made. */
export type TakeBack = Array<() => Promise<unknown>>

/** Takes back what a call had its host change, by what the call did and not by what is drawn. False when the host refused any of it. */
export async function takeBack(back: TakeBack): Promise<boolean> {
  let isBack = true
  for (const undo of back.reverse()) {
    await undo().catch(() => {
      isBack = false
    })
  }
  return isBack
}

/**
 * Has a host's groups go from what they are to what is wanted, and answers the
 * ids of those made, by the name each had. It stops at the first change that
 * the host refuses, with its sentence; `back` holds what takes the ones before
 * it back. The groups that go are removed last, as that is the one that loses
 * something.
 */
export async function changeGroups(
  host: string,
  from: readonly GroupHere[],
  to: readonly GroupWanted[],
  change: ChangeWindow,
  isThere: (group: string) => Promise<boolean>,
  back: TakeBack
): Promise<ReadonlyMap<string, string>> {
  const made = new Map<string, string>()
  const before = new Map(from.map((group) => [group.id, group]))
  const order = (ids: readonly string[]): Promise<void> => groupAsks.order(host, [...ids])
  for (const group of to) {
    const was = before.get(group.id)
    if (was === undefined) {
      const id = await groupAsks.make(host, group.name, [...group.threads])
      made.set(group.id, id)
      back.push(() => groupAsks.remove(host, id))
      continue
    }
    if (was.name !== group.name) {
      await groupAsks.rename(host, group.id, group.name)
      back.push(() => groupAsks.rename(host, group.id, was.name))
    }
    for (const thread of group.threads.filter((each) => !was.threads.includes(each))) {
      const panel = await groupAsks.addSession(host, group.id, thread)
      back.push(() => groupAsks.removePanel(host, panel))
    }
  }
  const wanted = to.map(({ id }) => made.get(id) ?? id)
  const stay = new Set(wanted)
  const gone = from.filter(({ id }) => !stay.has(id))
  // As the host has them now: one that is made comes last.
  const now = [...from.filter(({ id }) => stay.has(id)).map(({ id }) => id), ...made.values()]
  if (!isSameList(now, wanted)) {
    await order(wanted)
    back.push(() => order(from.map(({ id }) => id)))
  }
  for (const group of gone) {
    await groupAsks.remove(host, group.id)
    back.push(async () => {
      const id = await madeAgain(host, group, change, isThere)
      await order(from.map((each) => (each === group ? id : each.id)))
    })
  }
  return made
}

/** Whether the lists drawn now hold what `changeGroups` had their host change. */
export const isTold = (from: readonly GroupHere[], to: readonly GroupWanted[], made: ReadonlyMap<string, string>, now: readonly GroupHere[]): boolean =>
  [...made.values()].every((id) => now.some((group) => group.id === id)) &&
  from.every((was) => {
    const wanted = to.find(({ id }) => id === was.id)
    const there = now.find(({ id }) => id === was.id)
    if (wanted === undefined || there === undefined) return there === undefined
    return (wanted.name === was.name || there.name !== was.name) && wanted.threads.every((thread) => there.threads.includes(thread))
  })
