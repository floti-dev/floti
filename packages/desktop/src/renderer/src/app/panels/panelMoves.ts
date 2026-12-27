import {
  focusedPanel,
  focusPanel,
  groupById,
  neighbourAt,
  paneId,
  panelToward,
  placePanel,
  resizePanels,
  tiledPanels,
  type Arrangement,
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
  const id = paneId(ref)
  const { tiled } = arrangement
  const group = tiled.groups.find((each) => each.activeId === id)
  const beside = group === undefined ? null : neighbourAt(tiled, group.id, edge)
  return placePanel(arrangement, ref, beside === null ? null : groupById(tiled, beside)!.activeId, edge)
}

/** Moves the divider after a panel that way. */
export function sizedToward(arrangement: Arrangement, id: string, edge: PaneEdge, gap: number): Arrangement {
  const room = roomOnScreen()
  if (room === null || arrangement.zoomed !== null) return arrangement
  const group = arrangement.tiled.groups.find((each) => each.activeId === id)
  if (group === undefined) return arrangement
  const sized = nudged(arrangement.tiled.root, group.id, edge, STEP, { ...room, gap: Math.max(1, gap) })
  return sized === null ? arrangement : resizePanels(arrangement, sized.path, sized.sizes)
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
