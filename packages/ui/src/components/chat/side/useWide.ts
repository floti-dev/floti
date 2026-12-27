import { useLayoutEffect, useRef, useState, type RefObject } from 'react'
import { useOwnWindow } from '../../../lib/ownWindow'

/** The narrowest chat with its side beside it. */
export const SIDE_FROM = 980

/** Whether an element is wide enough for a chat and its side. It is asked of the element itself: a panel can stand in any window. */
export function useWide(): { ref: RefObject<HTMLDivElement | null>; wide: boolean } {
  const view = useOwnWindow()
  const ref = useRef<HTMLDivElement>(null)
  const [wide, setWide] = useState(false)
  useLayoutEffect(() => {
    const element = ref.current
    if (element === null) return
    // One that is not on show has no width, and stays as it was.
    const look = (): void => {
      if (element.clientWidth > 0) setWide(element.clientWidth >= SIDE_FROM)
    }
    look()
    if (typeof view.ResizeObserver === 'undefined') return
    const observer = new view.ResizeObserver(look)
    observer.observe(element)
    return () => observer.disconnect()
  }, [view])
  return { ref, wide }
}
