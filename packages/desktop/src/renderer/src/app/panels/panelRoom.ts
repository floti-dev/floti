import {
  focusedPanel,
  isSplit,
  marksOf,
  paneId,
  setAside,
  tabsOf,
  tiledPanels,
  type Arrangement,
  type PaneNode,
  type SessionRef
} from '@floti/core/types'
import { minExtent, STRIP_HEIGHT } from '@floti/ui'

/** The room panels stand in, with the pixels between two of them. */
export interface PanelRoom {
  width: number
  height: number
  gap: number
}

/** The pixels under the panels that the strip of the minimized ones takes, with the space over it. */
export const stripRoom = ({ aside }: Pick<Arrangement, 'aside'>, gap: number): number => (aside.length === 0 ? 0 : STRIP_HEIGHT + gap)

/** The tree with shares that give each panel its least width and height, where `width` by `height` is enough for all. */
function shared(node: PaneNode, width: number, height: number, gap: number): PaneNode {
  if (!isSplit(node)) return node
  const isRow = node.axis === 'row'
  const room = (isRow ? width : height) - gap * (node.children.length - 1)
  const least = node.children.map((child) => minExtent(child, node.axis, gap))
  const spare = room - least.reduce((sum, each) => sum + each, 0)
  let given = node.sizes.map((size) => size * room)
  // Pixels are rounded where they are drawn, so less than one is no shortage.
  if (spare >= 0 && given.some((size, at) => size < least[at]! - 1)) {
    const over = given.map((size, at) => Math.max(0, size - least[at]!))
    const all = over.reduce((sum, each) => sum + each, 0)
    given = least.map((size, at) => size + (all === 0 ? spare / least.length : (spare * over[at]!) / all))
  }
  const children = node.children.map((child, at) => (isRow ? shared(child, given[at]!, height, gap) : shared(child, width, given[at]!, gap)))
  const isSame = children.every((child, at) => child === node.children[at]) && given.every((size, at) => size === node.sizes[at]! * room)
  return isSame ? node : { ...node, children, sizes: given.map((size) => size / room) }
}

/**
 * The arrangement with no panel drawn under its least size. While there is no
 * room for all, the one longest out of focus is set aside, and one that was
 * opened since `was` takes its place, but one that was set aside goes back to
 * its own. The panel in focus stays, and so does
 * that of `own`, the session the arrangement is of, where the others are found.
 */
export function fitted(arrangement: Arrangement, was: Arrangement, { width, height, gap }: PanelRoom, own: SessionRef | null): Arrangement {
  const isTight = (now: Arrangement): boolean => {
    const { root } = now.tiled
    return root !== null && (minExtent(root, 'row', gap) > width || minExtent(root, 'column', gap) > height - stripRoom(now, gap))
  }
  const before = new Set(tiledPanels(was).flatMap((ref) => tabsOf(was, paneId(ref))).map(paneId))
  // One with another of its tabs in front is no new panel.
  const opened = tiledPanels(arrangement)
    .map(paneId)
    .filter((id) => !tabsOf(arrangement, id).some((ref) => before.has(paneId(ref))))
  const focused = focusedPanel(arrangement)
  const stays = new Set([...opened, ...[focused, own].flatMap((ref) => (ref === null ? [] : [paneId(ref)]))])
  const [only] = opened.length === 1 && !marksOf(arrangement, opened[0]!).placed && !was.aside.some((ref) => paneId(ref) === opened[0]) ? opened : []
  let next = arrangement
  for (let instead = only ?? null; isTight(next); instead = null) {
    const lastUsed = (id: string): number => (next.used.includes(id) ? next.used.indexOf(id) : next.used.length)
    const [longest] = tiledPanels(next)
      .map(paneId)
      .filter((id) => !stays.has(id))
      .sort((a, b) => lastUsed(b) - lastUsed(a))
    if (longest === undefined) break
    next = setAside(next, longest, instead)
  }
  if (next.tiled.root === null) return next
  const root = shared(next.tiled.root, width, height - stripRoom(next, gap), gap)
  return root === next.tiled.root ? next : { ...next, tiled: { ...next.tiled, root } }
}
