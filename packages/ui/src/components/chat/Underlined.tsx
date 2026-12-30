import { useLayoutEffect, useRef, type JSX, type ReactNode, type RefObject } from 'react'
import type { Stretch } from '@floti/core/speech'
import { useOwnWindow } from '../../lib/ownWindow'

export interface UnderlinedProps {
  /** The box it lies over. */
  boxRef: RefObject<HTMLTextAreaElement | null>
  text: string
  marks: readonly Stretch[]
}

/**
 * Underlines parts of what a text box holds, which cannot be done in the box:
 * the same text lies over it, set the same way and unseen but for its lines.
 */
export function Underlined({ boxRef, text, marks }: UnderlinedProps): JSX.Element {
  const view = useOwnWindow()
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const [box, over] = [boxRef.current, ref.current]
    if (box === null || over === null) return undefined
    const follow = (): void => {
      // Without its scrollbar, so that the lines break where the box breaks them.
      over.style.width = `${String(box.clientWidth)}px`
      over.scrollTop = box.scrollTop
    }
    follow()
    const sizes = typeof view.ResizeObserver === 'undefined' ? null : new view.ResizeObserver(follow)
    sizes?.observe(box)
    box.addEventListener('scroll', follow)
    return () => {
      sizes?.disconnect()
      box.removeEventListener('scroll', follow)
    }
  }, [boxRef, text, marks, view])

  const parts: ReactNode[] = []
  let at = 0
  for (const { start, end } of marks) {
    parts.push(
      text.slice(at, start),
      <span key={start} data-changed className="underline decoration-fg-muted decoration-dotted decoration-[1.5px] underline-offset-[5px]">
        {text.slice(start, end)}
      </span>
    )
    at = end
  }
  return (
    <div ref={ref} aria-hidden className="pointer-events-none absolute inset-y-0 left-0 overflow-hidden px-2 py-[5px] text-chat break-words whitespace-pre-wrap text-transparent">
      {parts}
      {/* A line break at the end has a line of its own in the box. */}
      {`${text.slice(at)}\u200b`}
    </div>
  )
}
