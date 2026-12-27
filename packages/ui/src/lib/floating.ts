import { homeWindow } from './ownWindow'

/**
 * What floats over the panes without being modal, by where it is.
 *
 * A web page is a native view and paints over all of the window's DOM, so a
 * page has to stand down for whatever floats over it. A dialog or a menu says
 * only that it is up (`overlay.ts`) and every page stands down. What floats
 * for longer says its rectangle here, and only the pages under it do; the rest
 * run on. A page can float too, in a panel, so each says its level and the page
 * it holds, which runs on under nothing but what is above that. Each says the
 * window it is in, as nothing covers a page of another.
 */

/** A rectangle in the window, in CSS pixels. */
export interface Box {
  x: number
  y: number
  width: number
  height: number
}

export interface Floating {
  /** It moved, or has another size or level. */
  move: (box: Box, level?: number) => void
  /** It is gone. Saying so twice is saying it once. */
  remove: () => void
}

interface Drawn {
  box: Box
  level: number
  page: number | null
  view: Window
}

const drawn = new Map<symbol, Drawn>()
const listeners = new Set<() => void>()

function announce(): void {
  for (const listener of listeners) listener()
}

/**
 * Records something floating at `box`, all of it that is drawn: over whatever
 * has a lower level, and over everything when it says none. `page` is the web
 * page it holds, and `view` the window it is in, Floti's unless it says another.
 */
export function floatAt(
  box: Box,
  { level = Infinity, page = null, view = homeWindow() }: { level?: number; page?: number | null; view?: Window } = {}
): Floating {
  const key = Symbol('floating')
  drawn.set(key, { box, level, page, view })
  announce()
  return {
    move: (next, to) => {
      const was = drawn.get(key)
      if (was === undefined) return
      drawn.set(key, { ...was, box: next, level: to ?? was.level })
      announce()
    },
    remove: () => {
      if (drawn.delete(key)) announce()
    }
  }
}

/** Whether anything floats over some part of `under` in `view`, where web page `page` is drawn. */
export function floatsOver(under: Box, page: number | null = null, view: Window = homeWindow()): boolean {
  const all = [...drawn.values()].filter((each) => each.view === view)
  const own = page === null ? undefined : all.find((each) => each.page === page)
  for (const { box, level } of all) {
    if (
      (own === undefined || level > own.level) &&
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
