/**
 * The tree that places stand in: shape only, whatever stands in them.
 *
 * A **split** lays its children side by side (`row`) or one above the other
 * (`column`), each taking a share of its room, and a child is a place or a
 * split across the other axis. A place is named by an `id` that stays its own
 * for as long as it exists, never by where it is. **Reading order** is depth
 * first through the tree, so left to right and top to bottom in each split.
 *
 * Pure and browser-safe, so the renderer imports it through `@floti/core/types`.
 */

/** Side by side (`row`) or one above the other (`column`). */
export type PaneAxis = 'row' | 'column'

/** A side of a panel, where one dropped at its edge goes. */
export type PaneEdge = 'left' | 'right' | 'top' | 'bottom'

/** The place with this id. */
export interface PaneLeaf {
  readonly place: number
}

export interface PaneSplit {
  readonly axis: PaneAxis
  readonly children: readonly PaneNode[]
  /** Each child's share of the split's room, in the children's order. */
  readonly sizes: readonly number[]
}

export type PaneNode = PaneLeaf | PaneSplit

export function isSplit(node: PaneNode): node is PaneSplit {
  return 'axis' in node
}

/** The places in a part of the tree, in reading order. */
export const placesIn = (node: PaneNode): number[] => (isSplit(node) ? node.children.flatMap(placesIn) : [node.place])

/**
 * A split's shares as they are kept: each positive and finite, summing to one.
 *
 * Rescaled only when they do not already sum to one, so normalising a
 * normalised layout changes nothing. That is not tidiness: the saved layout is
 * compared as JSON against what is stored, and a share that drifted in its
 * last bit on every pass would rewrite the setting forever.
 */
function shares(sizes: readonly number[], count: number): number[] {
  const usable = sizes.length === count && sizes.every((size) => Number.isFinite(size) && size > 0)
  const raw = usable ? [...sizes] : Array.from({ length: count }, () => 1)
  const sum = raw.reduce((total, size) => total + size, 0)
  return Math.abs(sum - 1) < 1e-9 ? raw : raw.map((size) => size / sum)
}

/**
 * The tree holding only the places in `keep`, or null for none of them.
 *
 * A child that goes gives its share to the sibling before it, or to the one
 * after it when it was first, so what is beside it grows into the room. A split
 * left with one child is that child, and a child split across its parent's
 * own axis is folded into the parent with its shares scaled to the room it
 * had, so a row of three is one split of three and not a split of a split.
 */
export function prune(node: PaneNode, keep: ReadonlySet<number>): PaneNode | null {
  if (!isSplit(node)) return keep.has(node.place) ? node : null
  const given = shares(node.sizes, node.children.length)
  const children: PaneNode[] = []
  const sizes: number[] = []
  let carried = 0
  node.children.forEach((child, index) => {
    const share = given[index]!
    const kept = prune(child, keep)
    if (kept === null) {
      if (sizes.length > 0) sizes[sizes.length - 1] = sizes[sizes.length - 1]! + share
      else carried += share
      return
    }
    const room = share + carried
    carried = 0
    if (isSplit(kept) && kept.axis === node.axis) {
      kept.children.forEach((inner, at) => {
        children.push(inner)
        sizes.push(room * kept.sizes[at]!)
      })
    } else {
      children.push(kept)
      sizes.push(room)
    }
  })
  if (children.length === 0) return null
  if (children.length === 1) return children[0]!
  return { axis: node.axis, children, sizes: shares(sizes, children.length) }
}

/** The two sharing a room evenly, `node` on `edge` of `beside`. */
const pair = (node: PaneNode, beside: PaneNode, edge: PaneEdge): PaneSplit => ({
  axis: edge === 'left' || edge === 'right' ? 'row' : 'column',
  children: edge === 'left' || edge === 'top' ? [node, beside] : [beside, node],
  sizes: [0.5, 0.5]
})

/**
 * The tree with a new `place` on `edge` of place `target`, the two sharing the
 * room the target had, or along that whole side of the tree when `target` is
 * null, taking half of it. A split it makes inside one across the same axis is
 * folded in by `prune`.
 */
export function inserted(node: PaneNode, place: number, target: number | null, edge: PaneEdge): PaneNode {
  if (target === null) return pair({ place }, node, edge)
  if (isSplit(node)) return { ...node, children: node.children.map((child) => inserted(child, place, target, edge)) }
  return node.place === target ? pair({ place }, node, edge) : node
}

/** The tree with the split at `path` (child indexes from the root) given new shares, or null when `path` names no split of that many children. */
export function resized(node: PaneNode, path: readonly number[], sizes: readonly number[]): PaneNode | null {
  if (!isSplit(node)) return null
  const [at, ...rest] = path
  if (at === undefined) return node.children.length === sizes.length ? { ...node, sizes: [...sizes] } : null
  const child = node.children[at]
  const changed = child === undefined ? null : resized(child, rest, sizes)
  return changed === null ? null : { ...node, children: node.children.map((each, index) => (index === at ? changed : each)) }
}

/** The split place `id` stands in, with the way to it and its place there; null when it stands alone. */
export function parentOf(
  node: PaneNode | null,
  id: number,
  path: readonly number[] = []
): { split: PaneSplit; path: readonly number[]; at: number } | null {
  if (node === null || !isSplit(node)) return null
  const at = node.children.findIndex((child) => !isSplit(child) && child.place === id)
  if (at >= 0) return { split: node, path, at }
  for (const [index, child] of node.children.entries()) {
    const found = parentOf(child, id, [...path, index])
    if (found !== null) return found
  }
  return null
}

/**
 * The focus once some places have gone: where it was, or else the nearest
 * place before it in reading order that is still there, or else the first.
 */
export function survivor(order: readonly number[], keep: ReadonlySet<number>, focused: number | null): number | null {
  if (focused !== null && keep.has(focused)) return focused
  const before = focused === null ? [] : order.slice(0, Math.max(0, order.indexOf(focused)))
  return before.reverse().find((id) => keep.has(id)) ?? order.find((id) => keep.has(id)) ?? null
}

/** Where a place is, as a fraction of the whole. */
export interface PaneRect {
  x: number
  y: number
  width: number
  height: number
}

/** Where each place sits in a unit square, in reading order: shares only, no gutters. */
export function placeRects(root: PaneNode | null): Map<number, PaneRect> {
  const out = new Map<number, PaneRect>()
  const put = (node: PaneNode, rect: PaneRect): void => {
    if (!isSplit(node)) {
      out.set(node.place, rect)
      return
    }
    let offset = 0
    node.children.forEach((child, index) => {
      const share = node.sizes[index]!
      put(
        child,
        node.axis === 'row'
          ? { x: rect.x + offset * rect.width, y: rect.y, width: share * rect.width, height: rect.height }
          : { x: rect.x, y: rect.y + offset * rect.height, width: rect.width, height: share * rect.height }
      )
      offset += share
    })
  }
  if (root !== null) put(root, { x: 0, y: 0, width: 1, height: 1 })
  return out
}

const EPSILON = 1e-6

function overlap(start: number, length: number, otherStart: number, otherLength: number): number {
  return Math.min(start + length, otherStart + otherLength) - Math.max(start, otherStart)
}

/**
 * The place across `edge` of place `id`: of those touching that side, the one
 * sharing the most of it, the first in reading order on a tie. Null at the
 * edge of the tree.
 */
export function neighbourAt(root: PaneNode | null, id: number, edge: PaneEdge): number | null {
  const rects = placeRects(root)
  const me = rects.get(id)
  if (me === undefined) return null
  let best: number | null = null
  let most = EPSILON
  for (const [each, other] of rects) {
    if (each === id) continue
    const touching =
      edge === 'right'
        ? Math.abs(other.x - (me.x + me.width)) < EPSILON
        : edge === 'left'
          ? Math.abs(other.x + other.width - me.x) < EPSILON
          : edge === 'bottom'
            ? Math.abs(other.y - (me.y + me.height)) < EPSILON
            : Math.abs(other.y + other.height - me.y) < EPSILON
    if (!touching) continue
    const shared =
      edge === 'left' || edge === 'right'
        ? overlap(me.y, me.height, other.y, other.height)
        : overlap(me.x, me.width, other.x, other.width)
    if (shared > most + EPSILON) {
      best = each
      most = shared
    }
  }
  return best
}
