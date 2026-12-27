import { useCallback, useLayoutEffect, useMemo, useRef } from 'react'
import { focusedPanel, paneId, type Arrangement, type PaneEdge } from '@floti/core/types'
import type { ArrangementsState } from '../useArrangements'
import { takeTabPress } from './tabPress'

export interface SplitPlace {
  /** `open` of the arrangements, except that the next panel that takes the keyboard goes where `next` says. */
  open: ArrangementsState['open']
  /** Puts the next panel opened on this side of the one in focus, while the keyboard stays there. `apart` makes it a panel of its own, wherever that is, and null leaves it to what opens. */
  next: (edge: PaneEdge | 'apart' | null) => void
  /** Takes the side `next` asked for, for a panel that comes later. Returns what asks for it again. */
  hold: () => () => void
}

/** Where a panel lands that a person asked for and chose after, and whether it stays there. */
export function useSplitPlace(onShow: Arrangement, open: ArrangementsState['open']): SplitPlace {
  const place = useRef<{ beside: string; edge: PaneEdge } | 'apart' | null>(null)
  const inFocus = focusedPanel(onShow)
  const focused = useRef<string | null>(null)
  useLayoutEffect(() => {
    focused.current = inFocus === null ? null : paneId(inFocus)
  })
  const openThere = useCallback<ArrangementsState['open']>(
    (ref, how) => {
      const at = place.current
      if (how.focus === false) return open(ref, how)
      const asksForTab = takeTabPress()
      if (at === null) return open(ref, asksForTab ? { ...how, keep: true } : how)
      place.current = null
      if (at === 'apart') return open(ref, { ...how, apart: true })
      open(ref, at.beside === focused.current ? { ...how, at } : how)
    },
    [open]
  )
  const next = useCallback((edge: PaneEdge | 'apart' | null) => {
    place.current = edge === 'apart' ? edge : edge === null || focused.current === null ? null : { beside: focused.current, edge }
  }, [])
  const hold = useCallback(() => {
    const held = place.current
    place.current = null
    return () => {
      place.current = held
    }
  }, [])
  return useMemo(() => ({ open: openThere, next, hold }), [openThere, next, hold])
}
