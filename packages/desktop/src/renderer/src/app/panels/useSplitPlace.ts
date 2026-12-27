import { useCallback, useLayoutEffect, useMemo, useRef } from 'react'
import { focusedPanel, paneId, type Arrangement, type PaneEdge } from '@floti/core/types'
import type { ArrangementsState } from '../useArrangements'

export interface SplitPlace {
  /** `open` of the arrangements, except that the next panel that takes the keyboard goes where `next` says. */
  open: ArrangementsState['open']
  /** Puts the next panel opened on this side of the one in focus, while the keyboard stays there. Null for where it goes by itself. */
  next: (edge: PaneEdge | null) => void
}

/** Where a panel lands that a person asked for on one side of another, and chose after. */
export function useSplitPlace(onShow: Arrangement, open: ArrangementsState['open']): SplitPlace {
  const place = useRef<{ beside: string; edge: PaneEdge } | null>(null)
  const inFocus = focusedPanel(onShow)
  const focused = useRef<string | null>(null)
  useLayoutEffect(() => {
    focused.current = inFocus === null ? null : paneId(inFocus)
  })
  const openThere = useCallback<ArrangementsState['open']>(
    (ref, how) => {
      const at = place.current
      if (how.focus === false || at === null) return open(ref, how)
      place.current = null
      open(ref, at.beside === focused.current ? { ...how, at } : how)
    },
    [open]
  )
  const next = useCallback((edge: PaneEdge | null) => {
    place.current = edge === null || focused.current === null ? null : { beside: focused.current, edge }
  }, [])
  return useMemo(() => ({ open: openThere, next }), [openThere, next])
}
