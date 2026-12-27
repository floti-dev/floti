/**
 * What floats over the panes without being modal, by where it is.
 *
 * A web page is a native view and paints over all of the window's DOM, so a
 * page has to stand down for whatever floats over it. A dialog or a menu says
 * only that it is up (`overlay.ts`) and every page stands down. What floats
 * for longer says its rectangle here, and only the pages under it do; the rest
 * run on.
 */

/** A rectangle in the window, in CSS pixels. */
export interface Box {
  x: number
  y: number
  width: number
  height: number
}

export interface Floating {
  /** It moved, or has another size. */
  move: (box: Box) => void
  /** It is gone. Saying so twice is saying it once. */
  remove: () => void
}

const boxes = new Map<symbol, Box>()
const listeners = new Set<() => void>()

function announce(): void {
  for (const listener of listeners) listener()
}

/** Records something floating at `box`, all of it that is drawn. */
export function floatAt(box: Box): Floating {
  const key = Symbol('floating')
  boxes.set(key, box)
  announce()
  return {
    move: (next) => {
      if (!boxes.has(key)) return
      boxes.set(key, next)
      announce()
    },
    remove: () => {
      if (boxes.delete(key)) announce()
    }
  }
}

/** Whether anything floats over some part of `under`. */
export function floatsOver(under: Box): boolean {
  for (const box of boxes.values()) {
    if (
      box.x < under.x + under.width &&
      under.x < box.x + box.width &&
      box.y < under.y + under.height &&
      under.y < box.y + box.height
    )
      return true
  }
  return false
}

/** Notified whenever something floats, moves or goes. Returns its own unsubscribe. */
export function subscribeFloating(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}
