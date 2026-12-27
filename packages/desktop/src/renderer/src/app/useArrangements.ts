import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { fromSaved, toSaved, type PaneLayout, type PaneRef, type SavedPaneLayout } from '@floti/core/types'
import {
  arrangementOnShow,
  changeHeld,
  changeOnShow,
  reconcileArrangements,
  WINDOW_ARRANGEMENT,
  windowOnly,
  type Arrangements,
  type HeldChange
} from './arrangements'

export interface ArrangementsDeps {
  /** `AppSettings.paneLayout`: what the last launch left, or null. */
  saved: SavedPaneLayout | null
  /** Whether a tab's thing still exists. */
  keep: (ref: PaneRef) => boolean
  /** What must have a tab whether or not anything placed it. */
  extra: readonly PaneRef[]
}

export interface ArrangementsState {
  /** The arrangement that is drawn: read by drawing, focus, sizes and where a new tab lands. */
  onShow: PaneLayout
  /** Every arrangement, the one on show among them: read by streams, frames, pages and whatever ends one. */
  held: readonly PaneLayout[]
  /** Those of `held` that are not on show. */
  notShown: readonly PaneLayout[]
  /** The arrangement `AppSettings.paneLayout` keeps. */
  ofWindow: PaneLayout
  /** Changes the arrangement on show. */
  commit: (op: (current: PaneLayout) => PaneLayout) => void
  /** Changes every arrangement held: a tab renamed, replaced or gone wherever it is. */
  commitHeld: (op: HeldChange) => void
  /** Changes which arrangements there are and which is on show. */
  arrange: (op: (current: Arrangements) => Arrangements) => void
}

/**
 * The one place that holds the window's arrangements and which is on show.
 *
 * Until something is arranged in this run they are the saved ones, by
 * derivation rather than by an effect that copies the setting into state: the
 * settings arrive a moment after the first paint, and a copy would draw the
 * empty window first and the real one after.
 *
 * Every change is a functional update, so two in one event compose, and is
 * reconciled against the latest of what exists, read through a ref, because a
 * launch resolves long after the render that started it.
 */
export function useArrangements({ saved, keep, extra }: ArrangementsDeps): ArrangementsState {
  /** Null while nothing has been arranged this run, which is not the same as every tab closed. */
  const [arranged, setArranged] = useState<Arrangements | null>(null)
  const drawn = useMemo(
    () => reconcileArrangements(arranged ?? windowOnly(fromSaved(saved)), keep, extra),
    [arranged, saved, keep, extra]
  )

  const latest = useRef({ saved, keep, extra })
  useLayoutEffect(() => {
    latest.current = { saved, keep, extra }
  }, [saved, keep, extra])
  const arrange = useCallback((op: (current: Arrangements) => Arrangements) => {
    setArranged((current) => {
      const now = latest.current
      return op(reconcileArrangements(current ?? windowOnly(fromSaved(now.saved)), now.keep, now.extra))
    })
  }, [])
  const commit = useCallback(
    (op: (current: PaneLayout) => PaneLayout) => arrange((current) => changeOnShow(current, op)),
    [arrange]
  )
  const commitHeld = useCallback((op: HeldChange) => arrange((current) => changeHeld(current, op)), [arrange])

  return useMemo(() => {
    const onShow = arrangementOnShow(drawn)
    const held = [...drawn.all.values()]
    return {
      onShow,
      held,
      notShown: held.filter((layout) => layout !== onShow),
      ofWindow: drawn.all.get(WINDOW_ARRANGEMENT) ?? onShow,
      commit,
      commitHeld,
      arrange
    }
  }, [drawn, commit, commitHeld, arrange])
}

/** How long the panes stand still before they are saved: a drag moves a tab at a time, and each write is a round trip. */
export const SAVE_PANES_MS = 500

/**
 * Writes the panes back whenever they change. Compared as JSON against what is
 * stored, so the write that comes back as a `settings:changed` broadcast finds
 * nothing to do.
 */
export function useSavedPanes(
  layout: PaneLayout,
  saved: SavedPaneLayout | null,
  settingsLoaded: boolean,
  write: (layout: SavedPaneLayout) => void
): void {
  const next = useMemo(() => JSON.stringify(toSaved(layout)), [layout])
  const stored = useMemo(() => JSON.stringify(saved), [saved])
  useEffect(() => {
    if (!settingsLoaded || next === stored) return undefined
    const timer = setTimeout(() => write(JSON.parse(next) as SavedPaneLayout), SAVE_PANES_MS)
    return () => clearTimeout(timer)
  }, [settingsLoaded, next, stored, write])
}
