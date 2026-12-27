import { createContext, use, useLayoutEffect, useState } from 'react'

/**
 * The window a component stands in. A panel can stand in a window of its own,
 * drawn by the same React from Floti's, so the `window` and `document` a module
 * sees are Floti's and not always the component's. What draws outside its own
 * element, listens, measures or observes asks here, or asks its element
 * (`windowOf`); a lint rule refuses the bare globals everywhere else in this
 * package.
 */
export type OwnWindow = Window & typeof globalThis

/** Floti's window, where whatever says nothing else stands. */
export const homeWindow = (): OwnWindow => window

const StandsIn = createContext<OwnWindow | null>(null)

/** Says which window what is in it stands in: `<InWindow value={view}>`. */
export const InWindow = StandsIn.Provider

/** The window the component stands in, which changes as its panel moves: what observes or listens is made again from it. */
export const useOwnWindow = (): OwnWindow => use(StandsIn) ?? homeWindow()

/**
 * Calls `onLeft` when the panel of the component goes to another window: what
 * was open over it closes with the window it was opened in.
 */
export function useClosedWithWindow(onLeft: () => void): void {
  const view = useOwnWindow()
  const [opened] = useState(() => view)
  useLayoutEffect(() => {
    if (view !== opened) onLeft()
  }, [view, opened, onLeft])
}

/** The window an element is in now. Floti's for one whose window has closed. */
export const windowOf = (element: Node): OwnWindow => element.ownerDocument?.defaultView ?? homeWindow()

/*
 * What `instanceof` cannot say: each window has classes of its own, and an
 * element is one of the window that made it, wherever it is.
 */

/** Whether a target or whatever else is a node, of any window. */
export const isNode = (it: unknown): it is Node => typeof it === 'object' && it !== null && 'nodeType' in it

export const isElement = (it: unknown): it is Element => isNode(it) && it.nodeType === 1

export const isHTMLElement = (it: unknown): it is HTMLElement =>
  isElement(it) && it.namespaceURI === 'http://www.w3.org/1999/xhtml'

export const isInput = (it: unknown): it is HTMLInputElement => isHTMLElement(it) && it.localName === 'input'
