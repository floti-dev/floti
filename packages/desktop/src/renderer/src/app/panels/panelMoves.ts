import {
  floatPanel,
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
import { floatingAt, floatingBox, movedBox, nudged, sizedBox, type PaneBox, type Room } from '@floti/ui'

/** How far one press of a key sizes a panel, or moves one that floats, in pixels. */
export const STEP = 40

/** The area the panels are drawn in, or null while none are. */
function roomOnScreen(): Room | null {
  const grid = document.querySelector('[data-pane-grid]')
  return grid === null ? null : { width: grid.clientWidth, height: grid.clientHeight }
}

/** The arrangement with floating panel `id` where `to` puts it, or null when it does not float. */
function floated(arrangement: Arrangement, id: string, to: (box: PaneBox, room: Room) => PaneBox): Arrangement | null {
  const panel = arrangement.floating.find((each) => paneId(each.ref) === id)
  if (panel === undefined) return null
  const room = roomOnScreen()
  if (arrangement.zoomed !== null || room === null || room.width === 0 || room.height === 0) return arrangement
  return floatPanel(arrangement, id, floatingAt(to(floatingBox(panel.at, room), room), room))
}

/**
 * Puts a panel beside the one on that side of it, or along that side of them
 * all when there is none. One that floats goes a step that way.
 */
export function movedToward(arrangement: Arrangement, ref: PanelRef, edge: PaneEdge): Arrangement {
  const id = paneId(ref)
  const by = edge === 'right' || edge === 'bottom' ? STEP : -STEP
  const isAcross = edge === 'left' || edge === 'right'
  const moved = floated(arrangement, id, (box, room) => movedBox(box, isAcross ? by : 0, isAcross ? 0 : by, room))
  if (moved !== null) return moved
  const { tiled } = arrangement
  const group = tiled.groups.find((each) => each.activeId === id)
  const beside = group === undefined ? null : neighbourAt(tiled, group.id, edge)
  return placePanel(arrangement, ref, beside === null ? null : groupById(tiled, beside)!.activeId, edge)
}

/** Moves the divider after a panel that way, or the right or bottom edge of one that floats. */
export function sizedToward(arrangement: Arrangement, id: string, edge: PaneEdge, gap: number): Arrangement {
  const room = roomOnScreen()
  if (room === null || arrangement.zoomed !== null) return arrangement
  const by = edge === 'right' || edge === 'bottom' ? STEP : -STEP
  const side = edge === 'left' || edge === 'right' ? 'right' : 'bottom'
  const resized = floated(arrangement, id, (box) => sizedBox(box, [side], by, by, room))
  if (resized !== null) return resized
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

/**
 * The panel `step` places from the one in focus and round again: the tiled ones
 * in reading order, then those that float, in the order they were made, which
 * focus does not change. Null where there is no other.
 */
export function panelAfter(arrangement: Arrangement, step: 1 | -1): string | null {
  const floating = [...arrangement.floating].sort((a, b) => a.id - b.id).map((panel) => panel.ref)
  const ids = [...tiledPanels(arrangement), ...floating].map(paneId)
  const focused = focusedPanel(arrangement)
  if (ids.length < 2 || focused === null) return null
  return ids[(ids.indexOf(paneId(focused)) + step + ids.length) % ids.length]!
}
