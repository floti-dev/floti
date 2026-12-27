/**
 * Moving an iframe without reloading it.
 *
 * `appendChild` of a connected node removes it first, and a frame that leaves
 * the document loses its page. A frame is moved with `moveBefore`, Chromium's
 * state-preserving move, and one with no slot on screen is parked in a hidden
 * holder rather than removed. No move keeps it from one window to another, so it
 * is parked in the window it is in. Whoever keeps frames (`artifactFrames.ts`, and
 * the desktop's `pluginFrames.ts`) decides when one ends.
 */

const holders = new WeakMap<Document, HTMLDivElement>()

/** `Element.moveBefore` - in Chromium since 133, not yet in TypeScript's DOM types. */
interface MovableParent {
  moveBefore(node: Node, child: Node | null): void
}

/** Where a frame waits with no slot on screen: in its document, so it keeps its page, and not drawn. */
function parking(within: Document): HTMLDivElement {
  const last = holders.get(within)
  if (last?.isConnected === true) return last
  const holder = within.createElement('div')
  holders.set(within, holder)
  holder.dataset['frameParking'] = ''
  holder.style.display = 'none'
  within.body.appendChild(holder)
  return holder
}

/**
 * Puts a frame under `parent` without reloading it when the engine can. A
 * fresh frame, or one whose move is refused, is appended - which for a frame
 * already in the document is the reload this file exists to avoid.
 */
export function placeFrame(parent: HTMLElement, element: HTMLIFrameElement): void {
  if (element.parentElement === parent) return
  if (element.isConnected && element.ownerDocument === parent.ownerDocument && 'moveBefore' in parent) {
    try {
      ;(parent as unknown as MovableParent).moveBefore(element, null)
      return
    } catch (error) {
      console.warn('moveBefore refused, the frame will reload:', error)
    }
  }
  parent.appendChild(element)
}

/**
 * The slot is going away: parks the frame. Too late once the slot has already
 * left the document with the frame in it; the next placing loads it again.
 */
export function parkFrame(slot: HTMLElement, element: HTMLIFrameElement): void {
  if (slot.isConnected) placeFrame(parking(slot.ownerDocument), element)
}
