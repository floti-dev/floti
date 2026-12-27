import {
  focusedPanel,
  focusPanel,
  isSplit,
  paneId,
  panelToward,
  tiledPlace,
  placePanel,
  placesIn,
  resizePanels,
  tiledPanels,
  type Arrangement,
  type PaneAxis,
  type PaneEdge,
  type PanelRef
} from '@floti/core/types'
import { nudged } from '@floti/ui'

/** How far one press of a key sizes a panel, in pixels. */
export const STEP = 40

/** The area the panels are drawn in, or null while none are. */
function roomOnScreen(): { width: number; height: number } | null {
  const grid = document.querySelector('[data-pane-grid]')
  return grid === null ? null : { width: grid.clientWidth, height: grid.clientHeight }
}

/**
 * Puts a panel beside the one on that side of it, or along that side of them
 * all when there is none.
 */
export function movedToward(arrangement: Arrangement, ref: PanelRef, edge: PaneEdge): Arrangement {
  return placePanel(arrangement, ref, panelToward(arrangement, paneId(ref), edge), edge)
}

/** Moves the divider after a panel that way. */
export function sizedToward(arrangement: Arrangement, id: string, edge: PaneEdge, gap: number): Arrangement {
  const room = roomOnScreen()
  if (room === null || arrangement.zoomed !== null) return arrangement
  const { tiled } = arrangement
  const place = tiledPlace(tiled, id)
  if (place === undefined || tiled.root === null) return arrangement
  const sized = nudged(tiled.root, place.id, edge, STEP, { ...room, gap: Math.max(1, gap) })
  return sized === null ? arrangement : resizePanels(arrangement, sized.path, sized.sizes)
}

/** The least and the most a panel is given of the split it stands in. */
const LEAST = 0.05

/**
 * A panel given `share` of the whole width (`row`) or height, by the divider
 * beside it: what shares its row or column takes the rest, in proportion.
 * Answers a sentence where it cannot be.
 */
export function sizedTo(arrangement: Arrangement, id: string, axis: PaneAxis, share: number): Arrangement | string {
  const { tiled } = arrangement
  const place = tiledPlace(tiled, id)?.id
  if (place === undefined) return 'It stands in no place that has a size.'
  let split: { path: readonly number[]; sizes: readonly number[]; at: number; room: number } | null = null
  let [node, path, room] = [tiled.root!, [] as readonly number[], 1]
  while (isSplit(node)) {
    const at = node.children.findIndex((child) => placesIn(child).includes(place))
    if (node.axis === axis) {
      split = { path, sizes: node.sizes, at, room }
      room *= node.sizes[at]!
    }
    ;[node, path] = [node.children[at]!, [...path, at]]
  }
  if (split === null) return `It has the whole ${axis === 'row' ? 'width' : 'height'}: nothing stands beside it there.`
  const given = share / split.room
  if (given < LEAST || given > 1 - LEAST) {
    const [least, most] = [LEAST, 1 - LEAST].map((each) => String(Math.round(each * split.room * 100) / 100))
    return `It can have from ${least!} to ${most!} there.`
  }
  const { at } = split
  const others = 1 - split.sizes[at]!
  return resizePanels(
    arrangement,
    split.path,
    split.sizes.map((size, index) => (index === at ? given : (size * (1 - given)) / others))
  )
}

/** The arrangement with the keyboard in the panel on that side of the one in focus. */
export function wentToward(arrangement: Arrangement, id: string, edge: PaneEdge): Arrangement {
  const to = panelToward(arrangement, id, edge)
  return to === null ? arrangement : focusPanel(arrangement, to)
}

/** The panel `step` places from the one in focus and round again, in reading order. Null where there is no other. */
export function panelAfter(arrangement: Arrangement, step: 1 | -1): string | null {
  const ids = tiledPanels(arrangement).map(paneId)
  const focused = focusedPanel(arrangement)
  if (ids.length < 2 || focused === null) return null
  return ids[(ids.indexOf(paneId(focused)) + step + ids.length) % ids.length]!
}
