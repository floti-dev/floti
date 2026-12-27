import { useCallback, useEffect, useMemo, useRef } from 'react'
import type { SplitPlace } from '../panels/useSplitPlace'

/** Shows a session that was started, beside what is on show or in an arrangement of its own. */
export type PlaceStarted = (id: number, beside?: boolean, host?: string) => void

export interface StartBeside {
  /** The launcher is opened from the picker: what it starts goes where the picker was asked from. */
  ask: () => void
  /**
   * Takes that for one start, and returns what places its session. A row's
   * start closes the launcher first, so it takes it before.
   */
  take: () => PlaceStarted
}

export interface StartBesideOptions {
  launcherOpen: boolean
  hold: SplitPlace['hold']
  clear: SplitPlace['next']
  place: PlaceStarted
}

/** Where the session goes that the launcher starts, by its Start and by a project's row alike. */
export function useStartBeside({ launcherOpen, hold, clear, place }: StartBesideOptions): StartBeside {
  const isAsked = useRef(false)
  // The launcher closed: a side asked for and not taken goes with it.
  useEffect(() => {
    if (launcherOpen) return
    isAsked.current = false
    clear(null)
  }, [launcherOpen, clear])
  const ask = useCallback(() => {
    isAsked.current = true
  }, [])
  const take = useCallback((): PlaceStarted => {
    const wasAsked = isAsked.current
    const onItsSide = hold()
    isAsked.current = false
    return (id, beside = false, host) => {
      onItsSide()
      place(id, wasAsked || beside, host)
    }
  }, [hold, place])
  return useMemo(() => ({ ask, take }), [ask, take])
}
