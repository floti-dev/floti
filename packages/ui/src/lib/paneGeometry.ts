import { isSplit, type PaneAxis, type PaneEdge, type PaneNode } from '@floti/core/types'

/**
 * Pixels for the pane tree: where each pane and each divider goes, how far a
 * divider may be dragged, and which part of a pane a dragged panel is over.
 *
 * Pure, so the arithmetic is tested without a window. `PaneGrid` writes what
 * comes out of here straight onto the DOM.
 */

/**
 * The smallest a pane is dragged or split to: a header with its name and
 * buttons, and a few rows of terminal.
 * A window made smaller than its panes need shrinks them anyway; this bounds
 * what a gesture may do, not what a monitor may.
 */
export const PANE_MIN_WIDTH = 200
export const PANE_MIN_HEIGHT = 140

/** How tall the strip of the minimized panels is, under the panes. */
export const STRIP_HEIGHT = 32

/**
 * Sent on `window` whenever the panes are moved or resized. A pane can move
 * without changing size - the one after a divider - and `ResizeObserver` only
 * hears about size, so anything drawn natively over a pane (the browser's
 * view) listens for this as well.
 */
export const PANES_MOVED_EVENT = 'floti:panes-moved'

export interface Box {
  left: number
  top: number
  width: number
  height: number
}

/** A divider: the gutter after child `index` of the split at `path`. */
export interface SashRef {
  /** Stable while the tree's shape is: `path` and `index`. */
  key: string
  path: readonly number[]
  index: number
  /** The split's axis. A row's divider stands upright and drags sideways. */
  axis: PaneAxis
}

export interface GridGeometry {
  panes: Map<number, Box>
  sashes: Map<string, Box>
  /** Each split's room along its axis, gutters taken out, by `pathKey`. */
  rooms: Map<string, number>
}

export const pathKey = (path: readonly number[]): string => path.join('.')

/** Every divider in a tree, in reading order. Shape only, so it is known at render time. */
export function sashesOf(node: PaneNode, path: readonly number[] = []): SashRef[] {
  if (!isSplit(node)) return []
  return node.children.flatMap((child, index) => [
    ...sashesOf(child, [...path, index]),
    ...(index < node.children.length - 1
      ? [{ key: `${pathKey(path)}:${String(index)}`, path, index, axis: node.axis }]
      : [])
  ])
}

/**
 * Where everything goes in a box `width` by `height`, with `gap` pixels of
 * gutter between neighbours.
 *
 * Each split shares its room, less its gutters, by its shares. Every edge is
 * rounded once, where it is computed, and a pane's size is the difference
 * between its rounded edges - so a pane, the gutter after it and the pane after
 * that tile without a gap or an overlap, and every hairline lands on a whole
 * pixel.
 */
export function gridGeometry(root: PaneNode, width: number, height: number, gap: number): GridGeometry {
  const panes = new Map<number, Box>()
  const sashes = new Map<string, Box>()
  const rooms = new Map<string, number>()
  const box = (x0: number, y0: number, x1: number, y1: number): Box => {
    const left = Math.round(x0)
    const top = Math.round(y0)
    return { left, top, width: Math.round(x1) - left, height: Math.round(y1) - top }
  }
  const place = (node: PaneNode, x0: number, y0: number, x1: number, y1: number, path: number[]): void => {
    if (!isSplit(node)) {
      panes.set(node.place, box(x0, y0, x1, y1))
      return
    }
    const row = node.axis === 'row'
    const room = Math.max(0, (row ? x1 - x0 : y1 - y0) - gap * (node.children.length - 1))
    rooms.set(pathKey(path), room)
    let cursor = row ? x0 : y0
    node.children.forEach((child, index) => {
      const end = cursor + room * node.sizes[index]!
      if (row) place(child, cursor, y0, end, y1, [...path, index])
      else place(child, x0, cursor, x1, end, [...path, index])
      if (index < node.children.length - 1) {
        sashes.set(
          `${pathKey(path)}:${String(index)}`,
          row ? box(end, y0, end + gap, y1) : box(x0, end, x1, end + gap)
        )
      }
      cursor = end + gap
    })
  }
  place(root, 0, 0, width, height, [])
  return { panes, sashes, rooms }
}

/** The least room a subtree needs along `axis` for none of its panes to go under the minimum. */
export function minExtent(node: PaneNode, axis: PaneAxis, gap: number): number {
  if (!isSplit(node)) return axis === 'row' ? PANE_MIN_WIDTH : PANE_MIN_HEIGHT
  const each = node.children.map((child) => minExtent(child, axis, gap))
  return node.axis === axis
    ? each.reduce((total, extent) => total + extent, 0) + gap * (node.children.length - 1)
    : Math.max(...each)
}

/**
 * A split's shares once the divider after child `index` has moved `delta`
 * pixels. Only the two children either side of it change, as with any
 * divider, and neither is taken below `mins` - what its own panes need. When
 * the two together are already smaller than that, the divider stays where it
 * is rather than favour one of them.
 */
export function dragShares(
  sizes: readonly number[],
  index: number,
  delta: number,
  room: number,
  mins: readonly number[]
): number[] {
  if (room <= 0) return [...sizes]
  const before = sizes[index]! * room
  const pair = before + sizes[index + 1]! * room
  const low = mins[index]!
  const high = pair - mins[index + 1]!
  if (high < low) return [...sizes]
  const moved = Math.min(high, Math.max(low, before + delta))
  const out = [...sizes]
  out[index] = moved / room
  out[index + 1] = (pair - moved) / room
  return out
}

/** The tree with the split at `path` given `sizes`, or the tree itself if `path` names no split. */
export function withShares(node: PaneNode, path: readonly number[], sizes: readonly number[]): PaneNode {
  if (!isSplit(node)) return node
  if (path.length === 0) return { ...node, sizes }
  const [at, ...rest] = path
  return { ...node, children: node.children.map((child, index) => (index === at ? withShares(child, rest, sizes) : child)) }
}

/**
 * What a key that sizes the panel in `place` toward `edge` does to the shares:
 * the divider on its right or bottom moves that way by `by` pixels, or the one
 * before it where it is the last of its row or column. Null where no divider
 * could move so, in a box `width` by `height`.
 */
export function nudged(
  root: PaneNode,
  place: number,
  edge: PaneEdge,
  by: number,
  { width, height, gap }: { width: number; height: number; gap: number }
): { path: readonly number[]; sizes: readonly number[] } | null {
  const axis: PaneAxis = edge === 'left' || edge === 'right' ? 'row' : 'column'
  const holds = (node: PaneNode): boolean => (isSplit(node) ? node.children.some(holds) : node.place === place)
  let found: { split: Extract<PaneNode, { axis: PaneAxis }>; path: readonly number[]; at: number } | null = null
  let node = root
  let path: readonly number[] = []
  while (isSplit(node)) {
    const at = node.children.findIndex(holds)
    if (at < 0) return null
    if (node.axis === axis) found = { split: node, path, at }
    node = node.children[at]!
    path = [...path, at]
  }
  if (found === null) return null
  const { split, at } = found
  const room = gridGeometry(root, width, height, gap).rooms.get(pathKey(found.path)) ?? 0
  const sizes = dragShares(
    split.sizes,
    Math.min(at, split.children.length - 2),
    edge === 'right' || edge === 'bottom' ? by : -by,
    room,
    split.children.map((child) => minExtent(child, axis, gap))
  )
  return { path: found.path, sizes }
}

/** The split at `path`, or null. */
export function splitAt(node: PaneNode, path: readonly number[]): Extract<PaneNode, { axis: PaneAxis }> | null {
  let current: PaneNode | undefined = node
  for (const at of path) current = current !== undefined && isSplit(current) ? current.children[at] : undefined
  return current !== undefined && isSplit(current) ? current : null
}
