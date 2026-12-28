import type { RefObject } from 'react'
import { useEffect, useLayoutEffect, useState } from 'react'
import { overlayMounted } from './overlay'
import { isElement, isNode, useClosedWithWindow, useOwnWindow } from './ownWindow'

/** Where a popup opens: at a point (a right-click), or under a control. */
export type PopupAnchor = { x: number; y: number } | { below: DOMRect }

/** Kept clear of the window's edge, so the border is never the edge. */
export const POPUP_MARGIN = 8
/** The gap between a control and what drops from it. */
export const POPUP_DROP = 4

/**
 * Where a popup of `size` goes, `at` a point or under a control, in a window
 * of `viewport`: flipped above a control with no room under it, and pulled
 * back to `POPUP_MARGIN` inside the window wherever it would cross the edge.
 * The one placement, for a popup in the window and for a menu the browser's
 * menu layer draws over a page.
 */
export function placePopup(
  at: PopupAnchor,
  size: { width: number; height: number },
  viewport: { width: number; height: number }
): { left: number; top: number } {
  const maxLeft = viewport.width - size.width - POPUP_MARGIN
  const maxTop = viewport.height - size.height - POPUP_MARGIN
  let left: number
  let top: number
  if ('below' in at) {
    left = at.below.left
    top = at.below.bottom + POPUP_DROP
    const above = at.below.top - size.height - POPUP_DROP
    if (top > maxTop && above >= POPUP_MARGIN) top = above
  } else {
    left = at.x
    top = at.y
  }
  return {
    left: Math.max(POPUP_MARGIN, Math.min(left, maxLeft)),
    top: Math.max(POPUP_MARGIN, Math.min(top, maxTop))
  }
}

/**
 * What every popup does that is not about its contents: it counts as an
 * overlay in the window it stands in, it is placed once its size is known, and it goes away when the
 * window stops being the thing it was placed against.
 *
 * **An overlay while it is mounted.** A browser page is a native view that paints
 * over every bit of renderer DOM, and a popup opened from a strip or the rail
 * can reach across a pane holding one - so it registers in `lib/overlay.ts`
 * exactly as a dialog does, and the view gets out of the way.
 *
 * **Placed, then shown.** Flipped above a control with no room under it, and
 * pulled back inside the window wherever it would cross the edge. Null until
 * then, so the caller can draw it hidden for the frame it is measured in. A
 * popup whose size changes once it is up is placed again.
 *
 * **A press anywhere else closes it**, as does the window losing focus or
 * changing size - a popup left floating over a layout that moved is pointing at
 * nothing. A press on the control that opened it is not "anywhere else": that
 * control's own click is what closes it, and treating the press as outside too
 * would close it and open it again in one click. `holdOpen` suspends the rule
 * while the popup has opened a list of its own, which is portalled outside it:
 * a press there belongs to the list.
 */
export function usePopup({
  ref,
  at,
  anchorRef,
  holdOpen = false,
  onDismiss
}: {
  ref: RefObject<HTMLElement | null>
  at: PopupAnchor
  anchorRef?: RefObject<HTMLElement | null> | undefined
  holdOpen?: boolean
  onDismiss: () => void
}): { left: number; top: number } | null {
  const view = useOwnWindow()
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null)

  useEffect(() => overlayMounted(view), [view])
  useClosedWithWindow(onDismiss)

  useLayoutEffect(() => {
    const popup = ref.current
    if (popup === null) return
    const placeNow = (): void => {
      const { width, height } = popup.getBoundingClientRect()
      const next = placePopup(at, { width, height }, { width: view.innerWidth, height: view.innerHeight })
      setPlace((last) => (last !== null && last.left === next.left && last.top === next.top ? last : next))
    }
    placeNow()
    // A popup that grows or shrinks once placed, as a list does when its
    // rows arrive, is placed again, so it stays inside the window.
    if (typeof view.ResizeObserver === 'undefined') return
    const observer = new view.ResizeObserver(placeNow)
    observer.observe(popup)
    return () => observer.disconnect()
  }, [ref, at, view])

  useEffect(() => {
    const outside = (event: PointerEvent): void => {
      if (holdOpen) return
      if (isNode(event.target)) {
        if (ref.current?.contains(event.target)) return
        if (anchorRef?.current?.contains(event.target)) return
        // The menu of a field in the popup.
        if (isElement(event.target) && event.target.closest('[data-menu-of-field]') !== null) return
      }
      onDismiss()
    }
    const away = (): void => onDismiss()
    view.document.addEventListener('pointerdown', outside, true)
    view.addEventListener('blur', away)
    view.addEventListener('resize', away)
    return () => {
      view.document.removeEventListener('pointerdown', outside, true)
      view.removeEventListener('blur', away)
      view.removeEventListener('resize', away)
    }
  }, [ref, anchorRef, holdOpen, onDismiss, view])

  return place
}
