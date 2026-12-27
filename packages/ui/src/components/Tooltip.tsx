import type { JSX, ReactNode } from 'react'
import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { isNode, useOwnWindow } from '../lib/ownWindow'
import { placePopup } from '../lib/popup'

/** How long the pointer rests before it is told. */
export const TOOLTIP_DELAY_MS = 500

/**
 * A few words about a control, under it, once the pointer has rested on it or
 * the keyboard has reached it (DESIGN.md 4). For what a control's own `title`
 * cannot draw: a shortcut beside the words, or more than one line.
 *
 * Not an overlay: a browser view does not stand down for a hint, so over a
 * page one is hidden, as the platform's own would not be. Controls in the
 * browser's bar keep `title`.
 */
export function Tooltip({ says, children }: { says: ReactNode; children: ReactNode }): JSX.Element {
  const view = useOwnWindow()
  const id = useId()
  const anchor = useRef<HTMLSpanElement>(null)
  const tip = useRef<HTMLDivElement>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const [open, setOpen] = useState(false)
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null)

  const close = (): void => {
    clearTimeout(timer.current)
    setOpen(false)
    setPlace(null)
  }
  useEffect(() => () => clearTimeout(timer.current), [])

  useLayoutEffect(() => {
    const control = anchor.current?.firstElementChild
    if (!open || !control || !tip.current) return
    const { width, height } = tip.current.getBoundingClientRect()
    setPlace(
      placePopup({ below: control.getBoundingClientRect() }, { width, height }, { width: view.innerWidth, height: view.innerHeight })
    )
    control.setAttribute('aria-describedby', id)
    return () => control.removeAttribute('aria-describedby')
  }, [open, id, view])

  return (
    <span
      ref={anchor}
      className="contents"
      onPointerOver={() => {
        if (open) return
        clearTimeout(timer.current)
        timer.current = setTimeout(() => setOpen(true), TOOLTIP_DELAY_MS)
      }}
      onPointerOut={(event) => {
        // Between two parts of the same control is not off it.
        const to = event.relatedTarget
        if (!(isNode(to) && event.currentTarget.contains(to))) close()
      }}
      onPointerDown={close}
      onFocus={(event) => {
        if (event.target.matches(':focus-visible')) setOpen(true)
      }}
      onBlur={close}
      onKeyDown={close}
    >
      {children}
      {open &&
        createPortal(
          <div
            ref={tip}
            id={id}
            role="tooltip"
            style={{ left: place?.left ?? 0, top: place?.top ?? 0, visibility: place === null ? 'hidden' : undefined }}
            className="popup pointer-events-none fixed z-50 max-w-[280px] rounded-field px-2.5 py-1.5 text-secondary text-fg"
          >
            {says}
          </div>,
          view.document.body
        )}
    </span>
  )
}
