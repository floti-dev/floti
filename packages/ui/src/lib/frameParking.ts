/**
 * Moving an iframe without reloading it.
 *
 * `appendChild` of a connected node removes it first, and a frame that leaves
 * the document loses its page. A frame is moved with `moveBefore`, Chromium's
 * state-preserving move, and one with no slot on screen is parked in a hidden
 * holder rather than removed. Whoever keeps frames (`artifactFrames.ts`, and
 * the desktop's `pluginFrames.ts`) decides when one ends.
 */

let holder: HTMLDivElement | null = null

/** `Element.moveBefore` - in Chromium since 133, not yet in TypeScript's DOM types. */
interface MovableParent {
  moveBefore(node: Node, child: Node | null): void
}

/** Where a frame waits with no slot on screen: in the document, so it keeps its page, and not drawn. */
function parking(): HTMLDivElement {
  if (holder?.isConnected === true) return holder
  holder = document.createElement('div')
  holder.dataset['frameParking'] = ''
  holder.style.display = 'none'
  document.body.appendChild(holder)
  return holder
}

/**
 * Puts a frame under `parent` without reloading it when the engine can. A
 * fresh frame, or one whose move is refused, is appended - which for a frame
 * already in the document is the reload this file exists to avoid.
 */
export function placeFrame(parent: HTMLElement, element: HTMLIFrameElement): void {
  if (element.parentElement === parent) return
  if (element.isConnected && 'moveBefore' in parent) {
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
  if (slot.isConnected) placeFrame(parking(), element)
}
