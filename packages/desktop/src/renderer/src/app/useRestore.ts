import { useCallback, useEffect, useRef, useState } from 'react'
import { hasRunningParent, sessionLabel, type RestoreOffer, type SessionRecord } from '@floti/core/types'
import type { RestoreSessionsRequest, RestoreSessionsResult } from '../../../shared/ipc'
import { desktop } from './bridge'
import { readable } from './errors'

/**
 * The window's half of restoring after a crash: the offer main holds, read
 * when the window mounts, again each time the window gets its host back
 * after losing it (`reconnects`), since the new host offers what the old one
 * lost, and again each time a session is told lost while the host stays
 * (its session keeper went), which the host then offers back; and the one
 * call that answers it.
 *
 * Where the reopened sessions go is the caller's - it owns the panes. This
 * owns what is said about it afterwards.
 */
export interface RestoreState {
  /** What a crash took, until it is answered. Null when there was nothing, or the read failed. */
  offer: RestoreOffer | null
  /**
   * The sentence the last read of the offer failed with: what was running is
   * not known, which is never said as nothing to restore. Null when the last
   * read answered, with an offer or with none, and before the first answers.
   */
  unread: string | null
  /** Whether a read of the offer has answered or failed yet: false while the first still waits for the host. */
  answered: boolean
  /** True while a read asked for with `retry` is under way. */
  retrying: boolean
  /** Reads the offer again after a read failed. */
  retry: () => void
  /** Forgets that the read failed, until the next read fails again. */
  dismissUnread: () => void
  busy: boolean
  /**
   * Reopens these, each at its pane's grid, and answers the offer. Resolves to
   * what main did, or null when it refused outright.
   */
  restore: (
    picks: RestoreSessionsRequest['sessions'],
    options?: RestoreOptions
  ) => Promise<RestoreSessionsResult | null>
  /** "Not now": answers the offer with nothing. */
  dismiss: () => void
  /** One line about how it went, for the toast. */
  report: { text: string; failed: boolean } | null
  dismissReport: () => void
}

export interface RestoreOptions {
  /** Nobody was asked (`restoreWithoutAsking`), so the report says it happened. */
  unasked?: boolean
}

const plural = (count: number, one: string, many: string): string =>
  `${String(count)} ${count === 1 ? one : many}`

/**
 * What a restore did, in one line, worst news first: what did not come back
 * and why, else what came back short of something; then those already
 * running, which are shown rather than started again; then - only when
 * nobody was asked and nothing else was said - that anything happened at all.
 */
export function restoreReport(
  result: RestoreSessionsResult,
  unasked: boolean
): { text: string; failed: boolean } | null {
  const parts: string[] = []
  if (result.failed.length > 0) {
    const reasons = result.failed.map(({ name, reason }) => `“${name}” could not be resumed: ${reason}`)
    const back =
      result.restored.length === 0
        ? ''
        : `Resumed ${plural(result.restored.length, 'session', 'sessions')}. `
    parts.push(back + reasons.join(' '))
  } else {
    const warnings = result.restored.flatMap((restored) => restored.launched.warnings)
    if (warnings.length > 0) parts.push(warnings.join(' '))
  }
  for (const { session } of result.running ?? []) {
    parts.push(`“${sessionLabel(session)}” was already running.`)
  }
  if (parts.length === 0 && unasked && result.restored.length > 0) {
    parts.push(`Resumed ${plural(result.restored.length, 'session', 'sessions')}.`)
  }
  return parts.length === 0 ? null : { text: parts.join(' '), failed: result.failed.length > 0 }
}

/**
 * Each lost row a restore answered for, to the row now showing it: the
 * session that reopened it, or the one already running its conversation,
 * which takes its place as a reopened one would.
 */
export function restoredPairs(result: RestoreSessionsResult): Map<number, number> {
  return new Map([
    ...result.restored.map(({ from, launched }): [number, number] => [from, launched.session.id]),
    ...(result.running ?? []).map(({ from, session }): [number, number] => [from, session.id])
  ])
}

/**
 * The sessions a restore brought back that open in a tab of their own when
 * none here shows them. A child whose parent runs is not one: it is drawn in
 * its parent's tab, as when its parent started it. `sessions` are those known
 * before the restore answered.
 */
export function restoredToTabs(result: RestoreSessionsResult, sessions: readonly SessionRecord[]): number[] {
  const back = [
    ...result.restored.map(({ launched }) => launched.session),
    ...(result.running ?? []).map(({ session }) => session)
  ]
  const byId = new Map([...sessions, ...back].map((session): [number, SessionRecord] => [session.id, session]))
  return back.map((session) => session.id).filter((id) => !hasRunningParent(byId, id))
}

export function useRestore(reconnects = 0): RestoreState {
  const [offer, setOffer] = useState<RestoreOffer | null>(null)
  const [unread, setUnread] = useState<string | null>(null)
  const [answered, setAnswered] = useState(false)
  /** How many times `retry` asked: each asks the host again. */
  const [retries, setRetries] = useState(0)
  const [retrying, setRetrying] = useState(false)
  const [busy, setBusy] = useState(false)
  const [report, setReport] = useState<{ text: string; failed: boolean } | null>(null)
  /** Sessions lost while the window had its host (their keeper went): each makes the host offer them back. */
  const [losses, setLosses] = useState(0)

  useEffect(
    () =>
      desktop.on('session:exit', (record) => {
        if (record.status === 'lost') setLosses((count) => count + 1)
      }),
    []
  )

  useEffect(() => {
    let live = true
    void desktop
      .invoke('session:restorable')
      .then((answer) => {
        if (!live) return
        setOffer(answer)
        setUnread(null)
      })
      // Could not look is not nothing there: after a crash an offer that
      // silently vanished would be the worst case. An offer already shown
      // stays; what the failed read would have said is not known.
      .catch((err: unknown) => {
        if (live) setUnread(readable(err))
      })
      .finally(() => {
        if (!live) return
        setRetrying(false)
        setAnswered(true)
      })
    return () => {
      live = false
    }
  }, [reconnects, losses, retries])

  const retry = useCallback(() => {
    setRetrying(true)
    setRetries((count) => count + 1)
  }, [])

  const restore = useCallback(
    async (
      picks: RestoreSessionsRequest['sessions'],
      options: RestoreOptions = {}
    ): Promise<RestoreSessionsResult | null> => {
      setBusy(true)
      setReport(null)
      try {
        const result = await desktop.invoke('session:restore', { sessions: picks })
        setReport(restoreReport(result, options.unasked === true))
        return result
      } catch (err: unknown) {
        setReport({ text: readable(err), failed: true })
        return null
      } finally {
        // Answered either way: main forgets an offer the moment it is asked.
        setOffer(null)
        setBusy(false)
      }
    },
    []
  )

  const dismiss = useCallback(() => {
    setOffer(null)
    void desktop.invoke('session:restore', { sessions: [] }).catch(() => undefined)
  }, [])

  return {
    offer,
    unread,
    answered,
    retrying,
    retry,
    dismissUnread: useCallback(() => setUnread(null), []),
    busy,
    restore,
    dismiss,
    report,
    dismissReport: useCallback(() => setReport(null), [])
  }
}

/**
 * Whether the Restore tab stays in the layout: while it has an offer or a
 * failed read to show, and while it waits - for the first read to answer, or
 * for this PC's host while it cannot be used, when it says so
 * (`RestoreWaitingPane`). Only once a read has answered with nothing left to
 * show does it go, so a saved Restore tab survives a start against a host
 * that refuses this Floti.
 */
export function restoreTabKept(state: {
  offer: RestoreOffer | null
  unread: string | null
  answered: boolean
  hostWaiting: boolean
}): boolean {
  return state.offer !== null || state.unread !== null || !state.answered || state.hostWaiting
}

/**
 * Opens the restore page (`open`) once for each failed read of the offer,
 * and not before the saved layout is in (`ready`): a tab opened over none
 * would be saved over the tabs the person had. A failure that comes first
 * opens it once the layout is in. A Try again that fails again leaves the
 * page where it is, or closed if it was set aside.
 */
export function useOpenOnFailedRead(unread: string | null, ready: boolean, open: () => void): void {
  const hadUnread = useRef(false)
  useEffect(() => {
    if (!ready) return
    const failed = unread !== null
    if (failed && !hadUnread.current) open()
    hadUnread.current = failed
  }, [unread, ready, open])
}
