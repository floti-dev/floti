import { useEffect, useState } from 'react'
import {
  agentState,
  commandState,
  isCommandChild,
  isCrash,
  isReportedState,
  PLAIN_BACKEND,
  type ReportedState,
  type SessionActivityState,
  type SessionRecord
} from '@floti/core/types'
import type { TabIndicator, TreeSession } from '@floti/ui'

/**
 * What a session's dot says.
 *
 * How the session *ended* outranks what it last said it was doing: a row that
 * has exited is a fact the desktop established, and the registry's last word about a
 * dead process is by definition out of date.
 *
 * While it runs, the session's own answer is preferred and `running` is the
 * fallback for every way of not having one - a record that has not appeared
 * yet, a process that cannot be proved alive, a status this build does not
 * recognise. All three paint what a tab painted before the registry was read,
 * which is the point: a CLI that renames a status degrades to the old
 * behaviour rather than to a guess.
 *
 * `pending` is whether its host's list has it waiting on work of its own
 * (`pendingSessions`).
 */
export function indicatorOf(
  session: SessionRecord,
  activity: SessionActivityState | undefined,
  pending = false
): TabIndicator {
  // A command shows only what its program reports: it waits on no work of its own.
  if (isCommandChild(session)) return commandState(session, activity?.activity)
  // An agent the host ended (Stop, End, its parent ending) did not fail, whatever code the system gave its end.
  if (session.status !== 'running') return isCrash(session) ? 'failed' : 'ended'
  return agentState(activity?.activity, pending)
}

/**
 * A plain tab: a command line run as a session of its own on the host's plain
 * backend (an agent file with a command line), not a command child. It has no
 * conversation, so it paints only what its program reports (OSC 7501), and
 * says it is a plain tab where its program reports nothing.
 */
export function isPlainTab(session: Pick<SessionRecord, 'backend' | 'command'>): boolean {
  return session.backend === PLAIN_BACKEND && !isCommandChild(session)
}

/**
 * A span as one short figure: "now", "4m", "2h", "3d". The sidebar and the
 * capsules say how long a session has been doing what it is doing, and nobody
 * reading "working for 4 minutes" wants the seconds.
 */
export function shortAge(ms: number): string {
  const minutes = Math.floor(ms / 60_000)
  if (minutes < 1) return 'now'
  if (minutes < 60) return `${String(minutes)}m`
  const hours = Math.floor(minutes / 60)
  if (hours < 48) return `${String(hours)}h`
  return `${String(Math.floor(hours / 24))}d`
}

/**
 * The word at the right of a session's row in the tree.
 *
 * `since` is when the session entered its current state, from the registry,
 * or null where nothing says - in which case a working session says nothing
 * rather than an age measured from the wrong moment. A session the host ended
 * says `stopped` and one that exited by itself `ended`.
 */
export function sessionNote(
  state: TabIndicator,
  since: number | null,
  now: number,
  how: { stopped?: boolean | undefined } = {}
): string {
  switch (state) {
    case 'waiting':
      return 'needs you'
    case 'error':
      return 'error'
    case 'busy':
      return since === null ? '' : shortAge(now - since)
    case 'pending':
      return 'waiting'
    case 'idle':
      return 'idle'
    case 'ended':
      return how.stopped === true ? 'stopped' : 'ended'
    case 'failed':
      return 'failed'
    default:
      return ''
  }
}

/**
 * How long a session has waited on work of its own, which its row says after
 * its word where there is room. Undefined for one that does not, under a
 * minute, and where nothing says since when.
 */
export function waitedFor(state: TabIndicator, since: number | null, now: number): string | undefined {
  return state !== 'pending' || since === null || now - since < 60_000 ? undefined : shortAge(now - since)
}

/** When a session started, in milliseconds, or null for a time that is not one: how long a command has run. */
export function startedMs(session: Pick<SessionRecord, 'startedAt'>): number | null {
  const started = Date.parse(session.startedAt)
  return Number.isNaN(started) ? null : started
}

/** How long a command has run: seconds under a minute, then as {@link shortAge} says it. */
export function runAge(ms: number): string {
  return ms < 60_000 ? `${String(Math.max(1, Math.floor(ms / 1000)))}s` : shortAge(ms)
}

/**
 * What a running session's hint adds to its folder: what one needs the user
 * for, and a reported error's message. The CLI's sentence and the program's
 * message are shown verbatim and never matched against. Null when it says
 * nothing more.
 */
export function statusHint(
  status: Pick<SessionActivityState, 'activity' | 'waitingFor' | 'message'> | undefined
): string | null {
  if (status === undefined) return null
  if (status.activity === 'error') return status.message === null ? null : `Error: ${status.message}`
  return status.waitingFor === null ? null : `Needs you: ${status.waitingFor}`
}

/** Running sessions, and the terminals whose program reports, by what they are doing, for the status bar. */
export interface StatusCounts {
  working: number
  /** They need the user. */
  waiting: number
  /** Alive, and its program reports an error: never counted idle. */
  error: number
  /** A command child that runs and reports nothing: it takes no turns, so it is neither working nor idle. */
  running: number
  /** Handed back, while something they started still runs. */
  pending: number
  /** Alive and none of the above: done, or saying nothing. */
  idle: number
}

/** Counts the running sessions by the state each paints, and `terminals` by what each one's program reports. */
export function statusCounts(
  sessions: readonly SessionRecord[],
  stateOf: (session: SessionRecord) => TabIndicator,
  terminals: readonly ReportedState[] = []
): StatusCounts {
  const counts: StatusCounts = { working: 0, waiting: 0, error: 0, running: 0, pending: 0, idle: 0 }
  const count = (state: TabIndicator): void => {
    if (state === 'busy') counts.working += 1
    else if (state === 'waiting') counts.waiting += 1
    else if (state === 'error') counts.error += 1
    else if (state === 'pending') counts.pending += 1
    else counts.idle += 1
  }
  for (const session of sessions) {
    if (session.status !== 'running') continue
    const state = stateOf(session)
    if (isCommandChild(session) && !isReportedState(state)) counts.running += 1
    else count(state)
  }
  terminals.forEach(count)
  return counts
}

/**
 * The time, re-read every `intervalMs`, for figures that age on screen.
 *
 * A clock rather than a timer per row: one interval for the whole window, and
 * the rows it feeds are a re-render of strings, so thirty seconds is as often
 * as "4m" can change in a way anybody would read.
 */
export function useNow(intervalMs: number): number {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), intervalMs)
    return () => clearInterval(timer)
  }, [intervalMs])
  return now
}

/**
 * The time to the second while `active`: the window's clock (`now`, which
 * moves every half minute and can be that old) is too coarse for a command
 * that counts its seconds. While `active` this is the real time, re-read each
 * second; with `active` off it is `now`.
 */
export function useSecondsClock(now: number, active: boolean): number {
  const [sampled, setSampled] = useState(() => Date.now())
  useEffect(() => {
    if (!active) return undefined
    const sample = (): void => setSampled(Date.now())
    // The first sample is at once, because the one held may be from before
    // this became active.
    const first = setTimeout(sample, 0)
    const timer = setInterval(sample, 1000)
    return () => {
      clearTimeout(first)
      clearInterval(timer)
    }
  }, [active])
  return active ? Math.max(sampled, now) : now
}

/**
 * The agent a person started this session as, for its agent tag: set only for
 * a session with no parent. A child is named after its agent already, and is
 * marked by its family (the tree's guide, its tab's parent badge), so it has
 * no tag of its own there.
 */
export function startedAsAgent(
  session: Pick<SessionRecord, 'agent' | 'parentId' | 'command'>
): string | undefined {
  if (session.parentId !== null && session.parentId !== undefined) return undefined
  if (isCommandChild(session)) return undefined
  return typeof session.agent === 'string' && session.agent !== '' ? session.agent : undefined
}

/** What a session's row in the Sessions tree adds for its agent tag: nothing for a child or a session started as no agent. */
export function agentRow(
  session: Pick<SessionRecord, 'agent' | 'parentId' | 'command'>
): Pick<TreeSession, 'agent'> | null {
  const agent = startedAsAgent(session)
  return agent === undefined ? null : { agent }
}
