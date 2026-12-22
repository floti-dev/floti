/**
 * Where the terminal is in the phone's view: `scale` 1 is its text's real size,
 * and `x` and `y` are its left and top. A view and a screen are each a width
 * and a height, the screen's at a scale of 1. `build.mjs` puts it in the page.
 */

/** The room around the screen. */
export const EDGE = 6
/** A screen narrower than the phone grows no further than this. */
const WIDEST_FIT = 1.5

/** The scale that shows the whole width. */
export function wholeScale(view, screen) {
  return Math.min(WIDEST_FIT, (view.width - 2 * EDGE) / screen.width)
}

/** The scale it opens at: its text at its real size, or larger where there is room. */
export function openScale(view, screen) {
  return Math.max(1, wholeScale(view, screen))
}

/** The largest screen of `cell`s that shows whole with its text at its real size or larger. */
export function gridFor(view, cell) {
  const cols = Math.floor((view.width - 2 * EDGE) / cell.width)
  const scale = openScale(view, { width: cols * cell.width, height: cell.height })
  return { cols, rows: Math.floor((view.height - 2 * EDGE) / (cell.height * scale)) }
}

/** `x` and `y`, moved so that no more than the edge is left empty. A screen with room to spare stands at the top, in the middle. */
export function within(view, screen, scale, x, y) {
  const room = { x: view.width - screen.width * scale, y: view.height - screen.height * scale }
  return {
    x: room.x >= 2 * EDGE ? room.x / 2 : Math.min(EDGE, Math.max(room.x - EDGE, x)),
    y: room.y >= 2 * EDGE ? EDGE : Math.min(EDGE, Math.max(room.y - EDGE, y))
  }
}

/** The top that has the last of what is written, `written` high at a scale of 1, at the foot of the view. */
export function endTop(view, written, scale) {
  return Math.min(EDGE, view.height - EDGE - written * scale)
}
