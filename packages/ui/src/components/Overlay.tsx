import type { HTMLAttributes, JSX, ReactNode } from 'react'
import { useEffect, useRef } from 'react'
import { createPortal } from 'react-dom'
import { cn } from '../lib/cn'
import { keepTabInside } from '../lib/keepFocus'
import { overlayMounted } from '../lib/overlay'
import { useClosedWithWindow, useOwnWindow } from '../lib/ownWindow'

export interface OverlayProps extends Omit<HTMLAttributes<HTMLDivElement>, 'role' | 'className'> {
  /**
   * `alertdialog` for a destructive confirmation, `dialog` for everything else.
   * The distinction is DESIGN.md's and is about what a screen reader does with
   * it, not about how it is drawn - both are the same island.
   */
  role?: 'dialog' | 'alertdialog'
  /**
   * The island's width cap, which is the one thing that differs between the
   * dialogs - `max-w-[440px]` for a confirmation, `max-w-[620px]` for the
   * profile editor. Merged over the recipe, so a `max-w` here wins.
   */
  className?: string
  /**
   * `center` for a dialog, `top` for a palette: something typed into whose
   * list grows and shrinks under the field, which would otherwise move the
   * field with every keystroke as the island re-centred.
   */
  align?: 'center' | 'top'
  /** Escape and a click on the scrim both mean this. */
  onDismiss: () => void
  children: ReactNode
}

/**
 * The one modal overlay: the scrim, the centring, the z-index, the island and
 * its shadow, Escape, and Tab, which stays inside it.
 *
 * Four components used to carry a copy of `fixed inset-0 z-50 grid
 * place-items-center bg-black/60 p-6` and a copy of the island beneath it.
 * That is one design-system decision written down four times - DESIGN.md
 * allows a shadow *only* on what floats, and there was no single place that said
 * what a modal was, so "a modal" was whatever the last person had pasted.
 *
 * The cost of that only shows up when something outside these components needs
 * to know a dialog is open. The integrated browser pane is a native
 * `WebContentsView` and paints above all renderer DOM, so it has to hide while
 * a dialog is up; with four backdrops there is nothing to subscribe to, and
 * "remember to tell the browser pane" becomes a rule a person holds. This
 * component holds it instead - see `lib/overlay.ts` - and `no-raw-overlay` in
 * `eslint.config.js` is what stops a fifth dialog going round it.
 *
 * Drawn in the body of the window it stands in, not where it is mounted. A dialog belongs to the pane that
 * opens it, and a pane contains what is `fixed` inside it: the backdrop would
 * dim that pane and leave the sidebar lit and clickable - which is not what
 * `aria-modal` promises.
 */
export function Overlay({
  role = 'dialog',
  className,
  align = 'center',
  onDismiss,
  children,
  ...island
}: OverlayProps): JSX.Element {
  const view = useOwnWindow()
  useClosedWithWindow(onDismiss)
  // Mount and unmount are the whole protocol; the cleanup React already
  // guarantees is what says the overlay is gone.
  useEffect(() => overlayMounted(view), [view])

  // Escape closes. On the window, because the focus may be inside any of a
  // dozen fields and each of them would otherwise need the handler.
  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent): void => {
      if (event.key === 'Escape') onDismiss()
    }
    view.addEventListener('keydown', onKeyDown)
    return () => view.removeEventListener('keydown', onKeyDown)
  }, [onDismiss, view])

  // Tab stays in the overlay on top. On the window for the reason Escape is,
  // and because the focus may still be on the page behind.
  const islandRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const island = islandRef.current
    if (island === null) return
    open.push(island)
    const onKeyDown = (event: globalThis.KeyboardEvent): void => {
      if (open.findLast((each) => each.ownerDocument === island.ownerDocument) === island) keepTabInside(island, event)
    }
    view.addEventListener('keydown', onKeyDown)
    return () => {
      view.removeEventListener('keydown', onKeyDown)
      open.splice(open.indexOf(island), 1)
    }
  }, [view])

  return createPortal(
    <div
      className={cn(SCRIM, PLACEMENT[align])}
      onMouseDown={(event) => {
        // Only the scrim itself. A drag that started inside the island and
        // finished out here is a text selection, not a dismissal.
        if (event.target === event.currentTarget) onDismiss()
      }}
    >
      <div ref={islandRef} role={role} aria-modal="true" className={cn(MODAL_ISLAND, className)} {...island}>
        {children}
      </div>
    </div>,
    view.document.body
  )
}

/** The overlays that are up, the one on top in each window last. */
const open: HTMLElement[] = []

/**
 * The scrim, and the one place in the app allowed to say `fixed inset-0`.
 *
 * `no-raw-overlay` refuses that pair everywhere else under `packages/ui` and
 * the renderer, and exempts this file by name.
 */
const SCRIM = 'fixed inset-0 z-50 grid bg-black/60 p-6'

/** Where the island sits on the scrim. `top` clears the title strip and leaves
 * the field where it was whatever the list beneath it does. */
const PLACEMENT = {
  center: 'place-items-center',
  top: 'items-start justify-items-center pt-[92px]'
} as const

/**
 * The modal: a sheet (`theme.css`), which has the one line, the corners and the
 * shadow of what floats, and is the ground of whatever is on it (DESIGN.md 3).
 */
const MODAL_ISLAND = 'sheet flex max-h-full w-full flex-col overflow-hidden'
