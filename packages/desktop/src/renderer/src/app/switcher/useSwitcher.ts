import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { arrangementOf, dropGone, focusedPanel, paneId, sessionRef, withOwnPanel, type Arrangement, type PanelRef, type SessionRecord, type SessionRef } from '@floti/core/types'
import { overlayOpen, type PanelSubject, type SidebarGroup, type SidebarSession } from '@floti/ui'
import type { PanelCommand } from '../../../../shared/panelKeys'
import { plainTitle } from '../arranging/describe'
import { takenUp } from '../arrangements'
import { desktop } from '../bridge'
import { groupOwner } from '../keptArrangements'
import { panelSubject, type PanelFacts } from '../panels/panelSubject'
import type { KeyboardReturn } from '../panels/useKeyboardReturn'
import { startedMs } from '../sessionView'
import type { ArrangementsState } from '../useArrangements'
import { stopAt, stopBeside, stopsOf, tilesNamed, tilesOf, type Stop, type StopTile } from './stops'

export interface SwitcherDeps {
  /** The sidebar's rows, in its order. */
  groups: readonly SidebarGroup[]
  sessions: readonly SidebarSession[]
  inside: (host: string, group: string) => { sessions: readonly string[]; arrangement: Arrangement }
  recordOf: (host: string, id: string) => SessionRecord | undefined
  arrangements: Pick<ArrangementsState, 'shown' | 'onShow' | 'ownOf' | 'usedBefore'>
  ownerOf: (session: SessionRef) => string
  /** Whether what a panel shows is there, or may come back. */
  stays: (ref: PanelRef) => boolean
  facts: PanelFacts
  /** Whether a page stands over the panels. */
  covered: boolean
  now: number
  /** Goes to a stop as a press of its row in the sidebar does, with the keyboard in `panel` where one is given. */
  go: (stop: Stop, panel: string | null) => void
  keyboard: KeyboardReturn
}

export interface SwitcherState {
  isOpen: boolean
  find: (typed: string) => readonly StopTile[]
  go: (tile: StopTile) => void
  dismiss: () => void
}

/** A panel as the switcher says it. A web page's name is without what may be secret in its address. */
function subjectIn(ref: PanelRef, facts: PanelFacts): PanelSubject | undefined {
  const subject = panelSubject(ref, null, facts)
  if (subject === undefined || ref.kind !== 'browser') return subject
  return { ...subject, name: plainTitle(subject.name, ref.page === undefined ? undefined : facts.pageOf(ref.page)?.url) }
}

/** When each arrangement was last on show in this run, by its key. */
function useLastShown(shown: string | null): () => ReadonlyMap<string, number> {
  const last = useRef(new Map<string, number>())
  useEffect(() => {
    if (shown === null) return undefined
    const { current } = last
    current.set(shown, Date.now())
    return () => void current.set(shown, Date.now())
  }, [shown])
  return useCallback(() => {
    if (shown !== null) last.current.set(shown, Date.now())
    return new Map(last.current)
  }, [shown])
}

/** The switcher, and the keys that go to the next session and the one before, which main takes from whatever has the keyboard (`main/panelKeys.ts`). */
export function useSwitcher(deps: SwitcherDeps): SwitcherState {
  const { shown, onShow } = deps.arrangements
  /** Open, with when each was used as it was then, so that none moves under who reads them. */
  const [open, setOpen] = useState<{ lastShown: ReadonlyMap<string, number>; from: string | undefined } | null>(null)
  const readLastShown = useLastShown(shown)

  const stops = (): Stop[] =>
    stopsOf(
      deps.groups,
      deps.sessions,
      (host, group) => deps.inside(host, group).sessions,
      ({ host, id }) => deps.recordOf(host, id)?.parentId != null
    )
  const sessionOf = ({ host, id }: Stop): SessionRef | undefined => {
    const record = deps.recordOf(host, id)
    return record && sessionRef(record.id, host)
  }
  const usedAt = (stop: Stop, lastShown: ReadonlyMap<string, number>): number | null => {
    const session = stop.kind === 'group' ? undefined : sessionOf(stop)
    const owner = stop.kind === 'group' ? groupOwner(stop.id) : session && deps.ownerOf(session)
    const used = lastShown.get(stop.key) ?? (owner === undefined ? null : deps.arrangements.usedBefore(stop.host, owner))
    if (used !== null) return used
    // One nobody opened here yet is as old as the newest session in it.
    const started = stop.sessions.flatMap((id) => {
      const record = deps.recordOf(stop.host, id)
      return (record && startedMs(record)) ?? []
    })
    return started.length === 0 ? null : Math.max(...started)
  }
  const arrangementAt = (stop: Stop): Arrangement => {
    if (stop.kind === 'group') return deps.inside(stop.host, stop.id).arrangement
    const session = sessionOf(stop) ?? sessionRef(0, stop.host)
    const own = deps.arrangements.ownOf(session, deps.ownerOf(session))
    return own === undefined ? arrangementOf(session) : dropGone(withOwnPanel(takenUp(own, session, deps.stays), session), deps.stays)
  }

  const tiles =
    open === null
      ? []
      : tilesOf(stops(), {
          now: deps.now,
          here: deps.covered ? null : shown,
          usedAt: (stop) => usedAt(stop, open.lastShown),
          arrangementOf: arrangementAt,
          subjectOf: (ref) => subjectIn(ref, deps.facts),
          sessionOf: (id) => deps.sessions.find((each) => each.id === id)
        })

  const inFocus = focusedPanel(onShow)
  const at = { shown, inFocus: inFocus === null ? null : paneId(inFocus) }
  const latest = useRef(at)
  /** Where the keys went last, and what was on show then: a session in a window of its own changes nothing here. */
  const wentTo = useRef<{ key: string; at: typeof at } | null>(null)
  const hear = useRef<(command: PanelCommand, from: string | undefined) => void>(() => undefined)
  useLayoutEffect(() => {
    latest.current = at
    hear.current = (command, from) => {
      if (overlayOpen()) return
      if (command.do === 'switch') {
        deps.keyboard.note()
        flushSync(() => setOpen({ lastShown: readLastShown(), from }))
      } else if (command.do === 'cycle') {
        const all = stops()
        const last = wentTo.current
        const isStill = last !== null && last.at.shown === at.shown && last.at.inFocus === at.inFocus
        const here = (isStill ? all.find(({ key }) => key === last.key) : undefined) ?? stopAt(all, at)
        const next = stopBeside(all, here, command.step)
        if (next === undefined) return
        // Drawn before the next key, which a held one sends at once.
        flushSync(() => deps.go(next, null))
        wentTo.current = { key: next.key, at: latest.current }
      }
    }
  })
  useEffect(
    () =>
      desktop.on('panelKeys:state', ({ command, window, from }) => {
        if (window === undefined && command !== null) hear.current(command, from)
      }),
    []
  )

  return {
    isOpen: open !== null,
    find: (typed) => tilesNamed(tiles, typed),
    go: ({ stop, found }) => {
      setOpen(null)
      deps.keyboard.end(false)
      deps.go(stop, found?.id ?? null)
    },
    dismiss: () => {
      setOpen(null)
      deps.keyboard.end(true)
      // Opened from a panel's own window, that one is in front again.
      if (open?.from !== undefined) desktop.send('panelWindow:show', { name: open.from })
    }
  }
}
