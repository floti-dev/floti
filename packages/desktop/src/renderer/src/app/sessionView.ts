import { useEffect, useState } from 'react'
import {
  agentState,
  commandState,
  endedHeaderText,
  isCommandChild,
  isReportedState,
  PLAIN_BACKEND,
  reportedWord,
  type ReportedState,
  type SessionActivityState,
  type SessionRecord
} from '@floti/core/types'
import type { CrumbParent, CrumbTag, CrumbTone, Tab, TabIndicator, TreeSession } from '@floti/ui'
import { commandWord } from './treeFamilies'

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
  if (session.status !== 'running') return session.exitCode && session.stopped !== true ? 'failed' : 'ended'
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

/** The states a plain tab is in when its program reports nothing: it runs, or it ended. */
export function unreported(indicator: TabIndicator | null): boolean {
  return indicator === null || indicator === 'running' || indicator === 'ended' || indicator === 'failed'
}

/**
 * A span as one short figure: "now", "4m", "2h", "3d". The sidebar and the
 * crumb say how long a session has been doing what it is doing, and nobody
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

/**
 * What a session, a command or a terminal reports, as its crumb says it: how
 * far a working one is, and for how long it has been so. An error carries its
 * program's own message, which the host already cut to 200 characters.
 */
export function reportedStatus(
  state: ReportedState,
  { since, now, message = null, progress }: { since: number | null; now: number; message?: string | null; progress?: number | undefined }
): { text: string; tone: CrumbTone } {
  const word = reportedWord(state, progress)
  const said = word.charAt(0).toUpperCase() + word.slice(1)
  if (state === 'error') return { text: message === null ? said : `${said} · ${message}`, tone: 'danger' }
  const tone: Record<typeof state, CrumbTone> = { waiting: 'warn', busy: 'success', idle: 'subtle' }
  return { text: since === null ? said : `${said} · ${shortAge(now - since)}`, tone: tone[state] }
}

/** The crumb's status: what the session is doing, and for how long. */
export function crumbStatus(
  session: SessionRecord,
  state: TabIndicator,
  since: number | null,
  now: number,
  message: string | null = null,
  progress?: number
): { text: string; tone: CrumbTone } {
  const shown = isCommandChild(session) ? commandState(session, state) : state
  if (isReportedState(shown)) return reportedStatus(shown, { since, now, message, progress })
  if (isCommandChild(session)) return commandCrumbStatus(session, now)
  switch (state) {
    // A session that handed control back says how long ago, as its card's
    // header does.
    case 'pending':
      return { text: since === null ? 'Waiting' : `Waiting · ${shortAge(now - since)}`, tone: 'subtle' }
    case 'failed':
      return { text: `Exited ${String(session.exitCode ?? '')}`.trim(), tone: 'danger' }
    case 'ended':
      return {
        text: session.durationMs === null ? 'Ended' : `Ended after ${shortAge(session.durationMs)}`,
        tone: 'subtle'
      }
    default:
      // A run counts its seconds until it has run a minute, as a command
      // child's card does while its output scrolls.
      return { text: since === null ? 'Running' : `Running · ${runAge(now - since)}`, tone: 'subtle' }
  }
}

/** When a session started, in milliseconds, or null for a time that is not one: how long a command has run. */
export function startedMs(session: Pick<SessionRecord, 'startedAt'>): number | null {
  const started = Date.parse(session.startedAt)
  return Number.isNaN(started) ? null : started
}

/**
 * The crumb of a command child that reports nothing, or that ended: it runs,
 * counted from when it started, and once it exited it says what its ended header says -
 * "exited 0 · 14:52" - in fg-subtle after exit 0 and in danger for any other
 * code. A code never seen keeps the ended header's agent wording.
 */
function commandCrumbStatus(session: SessionRecord, now: number): { text: string; tone: CrumbTone } {
  const state = commandState(session)
  if (state !== 'running') return { text: endedHeaderText(session), tone: state === 'failed' ? 'danger' : 'subtle' }
  const from = startedMs(session)
  return { text: from === null ? 'Running' : `Running · ${runAge(now - from)}`, tone: 'success' }
}

/** How long a command has run: seconds under a minute, then as {@link shortAge} says it. */
export function runAge(ms: number): string {
  return ms < 60_000 ? `${String(Math.max(1, Math.floor(ms / 1000)))}s` : shortAge(ms)
}

/**
 * A child's state in its card's header: what the crumb says of a session, kept
 * to a few words. An error is the one word because its program's message does
 * not fit a header (the crumb, the tab and the tooltip of its dot have it).
 */
export function childStatus(
  session: SessionRecord,
  state: TabIndicator,
  since: number | null,
  now: number,
  progress?: number
): string {
  return crumbStatus(session, state, since, now, null, progress).text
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
 * What the crumb of a child's own tab begins with: its tag (`command` for a
 * command child, the agent an agent child was started as, none for a child
 * with no agent) and the session that started it. `openParent` is given only
 * where the window lists that session, so the link is plain text otherwise.
 */
export function childCrumb(
  session: Pick<SessionRecord, 'command' | 'agent' | 'parentId' | 'parentName'>,
  openParent: (parentId: number) => void,
  listsParent: (parentId: number) => boolean
): { tag: CrumbTag | undefined; parent: CrumbParent | undefined } {
  const tag: CrumbTag | undefined = isCommandChild(session)
    ? { kind: 'command', text: 'command' }
    : typeof session.agent === 'string' && session.agent !== ''
      ? { kind: 'agent', text: session.agent }
      : undefined
  const { parentId, parentName } = session
  const parent: CrumbParent | undefined =
    parentId === null || parentId === undefined || typeof parentName !== 'string' || parentName === ''
      ? undefined
      : { name: parentName, onOpen: listsParent(parentId) ? () => openParent(parentId) : undefined }
  return { tag, parent }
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

/**
 * What a child's own tab adds to a session tab. A command child's indicator is
 * the terminal glyph in the glyph's tones (what its program reports, or success
 * while it runs, fg-subtle after exit 0, danger otherwise), and its accessible
 * name says the same (`working 40%`, `running`, `exited <code>`). Any
 * child, command or agent, carries the name of the session that started it as
 * the muted badge after its title, and the tab's accessible name ends with
 * `started by <parent>`. A session a person started as an agent, which has no
 * parent, carries its agent tag after its title instead (`startedAsAgent`).
 */
export function childTab(
  session: Pick<
    SessionRecord,
    'status' | 'exitCode' | 'stopped' | 'command' | 'parentName' | 'parentId' | 'agent' | 'backend'
  >,
  indicator: TabIndicator,
  progress?: number
): Pick<Tab, 'indicator' | 'command' | 'stateWord' | 'badge' | 'startedBy' | 'agent'> {
  const parent = typeof session.parentName === 'string' && session.parentName !== '' ? session.parentName : undefined
  const marks = isCommandChild(session)
    ? {
        indicator: commandState(session, indicator),
        command: true,
        stateWord: commandWord(session, indicator, progress)
      }
    : isPlainTab(session) && unreported(indicator)
      ? {
          indicator,
          command: true,
          stateWord: indicator === 'running' ? 'plain tab' : commandWord(session)
        }
      : { indicator }
  if (parent !== undefined) return { ...marks, badge: parent, startedBy: parent }
  const agent = startedAsAgent(session)
  return agent === undefined ? marks : { ...marks, agent }
}
