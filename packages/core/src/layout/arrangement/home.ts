import { paneId } from '../panes'
import { isSplit, parentOf, placesIn, type PaneAxis, type PaneNode } from '../tree'
import type { PanelRef } from './model'
import { resizeTiled, whole, withoutPlace, type Tiled } from './tiles'

/**
 * Where a panel set aside goes back to: the tree of places as it was before
 * that, by the `paneId` of the panel in each. Those set aside earlier are in
 * it too, where they would stand, so that several come back to their places in
 * whichever order they are brought back.
 */
export type HomeTree = string | HomeSplit

export interface HomeSplit {
  readonly axis: PaneAxis
  readonly children: readonly HomeTree[]
  /** Each child's share, in the children's order. */
  readonly sizes: readonly number[]
}

/** The panels in a part of the tree, in reading order. */
export const namesIn = (home: HomeTree): string[] => (typeof home === 'string' ? [home] : home.children.flatMap(namesIn))

/** The tree as it stands, or null while nothing is tiled. */
export function homeOf({ root, places }: Tiled): HomeTree | null {
  const names = new Map(places.map(({ id, ref }) => [id, paneId(ref)]))
  const named = (node: PaneNode): HomeTree =>
    isSplit(node) ? { axis: node.axis, children: node.children.map(named), sizes: node.sizes } : names.get(node.place)!
  return root === null ? null : named(root)
}

/** Each panel in it called what `name` says. */
export const renamedHome = (home: HomeTree, name: (id: string) => string): HomeTree =>
  typeof home === 'string' ? name(home) : { ...home, children: home.children.map((child) => renamedHome(child, name)) }

/** Without the panels that are not in `keep`, or null for none left. */
export function prunedHome(home: HomeTree, keep: ReadonlySet<string>): HomeTree | null {
  if (typeof home === 'string') return keep.has(home) ? home : null
  const left = home.children.flatMap((child, at) => {
    const kept = prunedHome(child, keep)
    return kept === null ? [] : [{ child: kept, size: home.sizes[at]! }]
  })
  if (left.length < 2) return left[0]?.child ?? null
  return { axis: home.axis, children: left.map(({ child }) => child), sizes: left.map(({ size }) => size) }
}

/** What stood in one split with a panel, or with the split it was in. */
interface Sibling {
  /** The places of those of it that stand somewhere now. */
  readonly places: ReadonlySet<number>
  readonly size: number
  /** How many places before the panel, or after it for less than none. */
  readonly before: number
}

interface Level {
  readonly axis: PaneAxis
  readonly size: number
  /** Those of which something stands somewhere now. */
  readonly siblings: readonly Sibling[]
}

/** The splits `id` stood in, the innermost first. */
function levelsOf(home: HomeTree, id: string, placeOf: ReadonlyMap<string, number>): Level[] {
  if (typeof home === 'string') return []
  const at = home.children.findIndex((child) => namesIn(child).includes(id))
  if (at < 0) return []
  const siblings = home.children.flatMap((child, index): Sibling[] => {
    const places = new Set(namesIn(child).flatMap((name) => placeOf.get(name) ?? []))
    return index === at || places.size === 0 ? [] : [{ places, size: home.sizes[index]!, before: at - index }]
  })
  return [...levelsOf(home.children[at]!, id, placeOf), { axis: home.axis, size: home.sizes[at]!, siblings }]
}

const placesByName = ({ places }: Tiled): Map<string, number> => new Map(places.map(({ id, ref }) => [paneId(ref), id]))

/** The innermost split `id` stood in with something that stands here now. */
const nearestLevel = (home: HomeTree, id: string, placeOf: ReadonlyMap<string, number>): Level | undefined =>
  levelsOf(home, id, placeOf).find(({ siblings }) => siblings.length > 0)

const sum = (sizes: readonly number[]): number => sizes.reduce((total, size) => total + size, 0)
const holds = ({ places }: Sibling, node: PaneNode): boolean => placesIn(node).some((id) => places.has(id))

/** `node` with `place` beside `next`, taking its room from what it stood with. `known` are the places of all that `home` names. */
function beside(node: PaneNode, place: number, { axis, size, siblings }: Level, next: Sibling, known: ReadonlySet<number>): PaneNode {
  const isAfter = next.before > 0
  const pairWith = (other: PaneNode): PaneNode => ({
    axis,
    children: isAfter ? [other, { place }] : [{ place }, other],
    sizes: isAfter ? [next.size, size] : [size, next.size]
  })
  // What was opened since beside a panel counts as part of it.
  const isNextAlone = (part: PaneNode): boolean => placesIn(part).every((id) => next.places.has(id) || !known.has(id))
  const put = (at: PaneNode): PaneNode => {
    if (!isSplit(at) || isNextAlone(at)) return pairWith(at)
    const { children, sizes } = at
    const from = children.findIndex((child) => holds(next, child))
    const to = children.findLastIndex((child) => holds(next, child))
    if (from === to && !isNextAlone(children[from]!)) return { ...at, children: children.with(from, put(children[from]!)) }
    if (at.axis === axis) {
      const here = siblings.filter((sibling) => children.some((child) => holds(sibling, child)))
      const gives = children.map((child) => here.some((sibling) => holds(sibling, child)))
      const room = sum(sizes.filter((_, index) => gives[index]))
      const share = size / (size + sum(here.map((sibling) => sibling.size)))
      const index = isAfter ? to + 1 : from
      return {
        axis,
        children: children.toSpliced(index, 0, { place }),
        sizes: sizes.map((each, at) => (gives[at] ? each * (1 - share) : each)).toSpliced(index, 0, room * share)
      }
    }
    // Several children here where the split they were in was folded into this one.
    const run = children.slice(from, to + 1)
    const shares = sizes.slice(from, to + 1)
    const other = run.length === 1 ? run[0]! : { axis: at.axis, children: run, sizes: shares.map((each) => each / sum(shares)) }
    return { ...at, children: children.toSpliced(from, run.length, pairWith(other)), sizes: sizes.toSpliced(from, run.length, sum(shares)) }
  }
  return put(node)
}

/**
 * `ref`, which is not here, where `home` has it: beside the nearest of what it
 * stood with, at the share it had. The focus stays where it was. Null where
 * nothing it stood with is here.
 */
export function backHome(tiled: Tiled, ref: PanelRef, home: HomeTree): Tiled | null {
  const { root, places, nextId: id } = tiled
  const placeOf = placesByName(tiled)
  const level = nearestLevel(home, paneId(ref), placeOf)
  if (root === null || level === undefined) return null
  const next = level.siblings.reduce((nearest, each) => (Math.abs(each.before) < Math.abs(nearest.before) ? each : nearest))
  const known = new Set(namesIn(home).flatMap((name) => placeOf.get(name) ?? []))
  return whole({ ...tiled, root: beside(root, id, level, next, known), places: [...places, { id, ref }], nextId: id + 1 })
}

/** Without panel `id`, its room to what it stood with by `home`, in proportion: `backHome` takes it from them again. */
export function awayFromHome(tiled: Tiled, id: string, home: HomeTree | null): Tiled {
  const placeOf = placesByName(tiled)
  const place = placeOf.get(id)
  if (place === undefined) return tiled
  const without = withoutPlace(tiled, place)
  const parent = parentOf(tiled.root, place)
  if (parent === null || parent.split.children.length < 3) return without
  const siblings = (home === null ? undefined : nearestLevel(home, id, placeOf))?.siblings ?? []
  const rest = parent.split.children.flatMap((child, index) => (index === parent.at ? [] : [{ child, size: parent.split.sizes[index]! }]))
  const isSibling = ({ child }: { child: PaneNode }): boolean => siblings.some((sibling) => holds(sibling, child))
  const takers = rest.some(isSibling) ? rest.filter(isSibling) : rest
  const grown = 1 + parent.split.sizes[parent.at]! / sum(takers.map(({ size }) => size))
  return resizeTiled(
    without,
    parent.path,
    rest.map((each) => (takers.includes(each) ? each.size * grown : each.size))
  )
}
