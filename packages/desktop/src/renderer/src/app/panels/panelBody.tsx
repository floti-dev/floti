import { createContext, use, useCallback, useSyncExternalStore, type JSX, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { followTerminals } from '../../terminal'

/**
 * What a panel shows, in an element of its own.
 *
 * The body is drawn by a portal into one element that the panel keeps while it
 * is drawn, and that element is what moves: to another slot of this window, or
 * into a window of its own and back. React never sees the move, so nothing in
 * the panel is made again: a draft, a terminal and a page's bar go with it.
 */

export type DrawnWindow = Window & typeof globalThis

const StandsIn = createContext<DrawnWindow>(window)

/** The window the component stands in, which changes as its panel moves: what observes or measures is made again from it. */
export const usePanelWindow = (): DrawnWindow => use(StandsIn)

interface Body {
  element: HTMLElement
  /** Its place in this window, while there is one. */
  home: HTMLElement | null
  /** Its place in another window, and what is told if the panel goes meanwhile. */
  away: { slot: HTMLElement; onGone: () => void } | null
}

export interface PanelBodies {
  /** The element a panel's body is drawn into, made as it is first asked for. */
  elementOf: (id: string) => HTMLElement
  /** Gives a panel its place in this window. Returns what takes it away again. */
  settle: (id: string, slot: HTMLElement) => () => void
  /** Moves a panel to a slot in another window. `onGone` hears if it stops being drawn there. */
  sendTo: (id: string, slot: HTMLElement, onGone: () => void) => void
  /** Moves it back to its place in this window. */
  bringBack: (id: string) => void
  /** The panels that are drawn: the others' elements go. */
  keep: (ids: readonly string[]) => void
  windowOf: (id: string) => DrawnWindow
  subscribe: (listener: () => void) => () => void
}

/** `Element.moveBefore`: in Chromium since 133, not yet in TypeScript's DOM types. */
interface MovableParent {
  moveBefore: (node: Node, child: Node | null) => void
}

const isMovable = (parent: Element): parent is Element & MovableParent => 'moveBefore' in parent

/** Moves `element` with where everything in it is scrolled to and what in it has the keyboard. */
function move(element: HTMLElement, to: HTMLElement): void {
  if (element.parentElement === to) return
  if (!element.isConnected) {
    to.appendChild(element)
    return
  }
  const from = element.ownerDocument
  const scrolled = [element, ...element.querySelectorAll('*')]
    .filter((each) => each.scrollTop !== 0 || each.scrollLeft !== 0)
    .map((each) => ({ each, top: each.scrollTop, left: each.scrollLeft }))
  const focused = element.contains(from.activeElement) ? (from.activeElement as HTMLElement) : null
  // A frame in it keeps its page within a window; none can keep it from one to another.
  if (from === to.ownerDocument && isMovable(to)) to.moveBefore(element, null)
  else to.appendChild(element)
  followTerminals()
  for (const { each, top, left } of scrolled) {
    each.scrollTop = top
    each.scrollLeft = left
  }
  if (focused !== null && element.ownerDocument.activeElement !== focused) focused.focus({ preventScroll: true })
}

export function createPanelBodies(): PanelBodies {
  const bodies = new Map<string, Body>()
  const listeners = new Set<() => void>()
  let parking: HTMLElement | null = null

  /** Where an element waits between two slots: in the document, so that a frame in it keeps its page. */
  const parked = (): HTMLElement => {
    if (parking?.isConnected === true) return parking
    parking = document.createElement('div')
    parking.style.display = 'none'
    document.body.appendChild(parking)
    return parking
  }

  const bodyOf = (id: string): Body => {
    const existing = bodies.get(id)
    if (existing !== undefined) return existing
    const element = document.createElement('div')
    element.className = 'absolute inset-0'
    const body: Body = { element, home: null, away: null }
    bodies.set(id, body)
    return body
  }

  const place = ({ element, home, away }: Body): void => {
    const slot = away?.slot ?? home
    if (slot !== null) {
      move(element, slot)
      return
    }
    if (!element.isConnected) return
    move(element, parked())
    // One that moves within this window has its next slot in the same commit. One that does not is gone.
    queueMicrotask(() => {
      if (element.parentElement === parking) element.remove()
    })
  }

  const changed = (): void => {
    for (const listener of [...listeners]) listener()
  }

  return {
    elementOf: (id) => bodyOf(id).element,

    settle(id, slot) {
      const body = bodyOf(id)
      body.home = slot
      place(body)
      return () => {
        // Another slot can have taken it before this one goes.
        if (body.home !== slot) return
        body.home = null
        place(body)
      }
    },

    sendTo(id, slot, onGone) {
      const body = bodies.get(id)
      if (body === undefined) {
        onGone()
        return
      }
      body.away = { slot, onGone }
      place(body)
      changed()
    },

    bringBack(id) {
      const body = bodies.get(id)
      if (body === undefined || body.away === null) return
      body.away = null
      place(body)
      changed()
    },

    keep(ids) {
      for (const [id, body] of [...bodies]) {
        if (ids.includes(id)) continue
        bodies.delete(id)
        body.element.remove()
        body.away?.onGone()
      }
    },

    windowOf: (id) => bodies.get(id)?.away?.slot.ownerDocument.defaultView ?? window,

    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    }
  }
}

/** A panel's place in this window. */
export function PanelSlot({ id, bodies }: { id: string; bodies: PanelBodies }): JSX.Element {
  const slot = useCallback(
    (element: HTMLElement | null) => (element === null ? undefined : bodies.settle(id, element)),
    [id, bodies]
  )
  return <div ref={slot} className="absolute inset-0" />
}

/** What a panel shows, wherever its element is. */
export function PanelBody(props: { id: string; bodies: PanelBodies; onPress?: (() => void) | undefined; children: ReactNode }): JSX.Element {
  const { id, bodies, onPress, children } = props
  const view = useSyncExternalStore(bodies.subscribe, () => bodies.windowOf(id))
  return createPortal(
    <StandsIn value={view}>
      {/* Before anything in it sees the press, so that none of it has to know there are panels. */}
      <div className="absolute inset-0" onPointerDownCapture={onPress}>
        {children}
      </div>
    </StandsIn>,
    bodies.elementOf(id)
  )
}
