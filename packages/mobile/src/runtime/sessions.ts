import type {
  LiveSession,
  SessionActivity,
  SessionActivityState,
  SessionEnding,
  SessionRecord,
  SessionsOverview
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { isCrash } from '../../../core/src/layout/crash'
import { pendingSessions } from '../../../core/src/layout/pending'
import type { HostSession, SessionState } from './types'

/** What each activity a host sends is here. */
export const STATES: Record<SessionActivity, SessionState> = {
  busy: 'working',
  shell: 'pending',
  waiting: 'waiting',
  idle: 'idle',
  error: 'error'
}

/** A clock may be this far from the host's before the host's times are moved by it. */
const CLOCK_SLACK = 2_000

/**
 * How far the phone's clock is ahead of the host's, by an overview that
 * arrived at `now`: a `fresh` one was read as it was sent, and any other may
 * have been read long before. `held` is kept while it is near enough, so a
 * time shown does not move with each overview's journey.
 */
export function clockAhead(held: number, overview: SessionsOverview, now: number, fresh: boolean): number {
  const ahead = now - overview.readAtMs
  const known = fresh ? Math.abs(ahead - held) >= CLOCK_SLACK : ahead < held
  return known ? ahead : held
}

/** What of `activity` a change of may come with another title or other children in the list. */
export const doingIn = (activity: readonly SessionActivityState[]) =>
  JSON.stringify(activity.map(({ id, activity, conversationId }) => [id, activity, conversationId]))

/** What an overview says that the list has too: who runs, and what they are called. */
export const namesIn = (live: readonly LiveSession[]) =>
  JSON.stringify(live.filter(({ hostSessionId }) => hostSessionId !== null).map(({ hostSessionId, name }) => [hostSessionId, name]))

/** What the host said of its sessions, as the app shows them. */
export function sessionsOf(
  records: readonly SessionRecord[],
  activity: readonly SessionActivityState[],
  live: readonly LiveSession[],
  ahead: number
): HostSession[] {
  const activities = new Map(activity.map((each) => [each.id, each]))
  const lives = new Map(live.map((each) => [each.hostSessionId, each]))
  // The host lists the stopped children a parent keeps too, which are its to resume and nobody's to see.
  const running = records.filter(({ kept }) => kept !== true)
  const pending = pendingSessions(running, (id) => activities.get(id)?.activity)
  const sessions = running.map((record): HostSession => {
    const now = activities.get(record.id)
    const status = lives.get(record.id)
    const doing = now?.activity ?? null
    // An overview from before the change would time the state before it.
    const sinceMs = status && status.activity === doing ? status.statusSinceMs : null
    return {
      id: record.id,
      ...(record.thread !== undefined && { thread: record.thread }),
      name: record.label ?? record.name,
      label: record.label,
      ownTitle: ownTitleOf(record),
      title: record.title ?? null,
      backend: record.backend,
      folder: record.cwd,
      branch: record.branch,
      parentId: record.parentId ?? null,
      parentName: record.parentName ?? null,
      outlives: record.outlive === true,
      command: record.command ?? null,
      state: pending.has(record.id) ? 'pending' : doing ? STATES[doing] : 'unknown',
      ...(doing === 'busy' && now?.progress !== undefined && { progress: now.progress }),
      since: sinceMs === null ? null : sinceMs + ahead,
      detail: (doing === 'waiting' ? now?.waitingFor : doing === 'error' ? now?.message : null) ?? null,
      prompt: doing === 'waiting' ? now?.prompt : undefined,
      ...(record.notify && { notify: record.notify }),
      conversationId: now?.conversationId ?? record.conversationId,
      agent: record.agent ?? null
    }
  })
  return parentsFirst(sessions)
}

/** What the host calls the program of a plain session, which has no agent. */
const PLAIN = 'shell'

/** `session` as one that crashed, by how the host says it `ended`. Null for any other end, and for what has no agent. */
export function crashOf(
  session: HostSession,
  ended: Pick<SessionEnding, 'status' | 'exitCode' | 'stopped' | 'endedBy' | 'endedAt'>,
  ahead: number
): HostSession | null {
  if (session.command !== null || session.backend === PLAIN || !isCrash(ended)) return null
  const { progress: _, prompt: __, ...rest } = session
  return {
    ...rest,
    state: 'crashed',
    since: ended.endedAt === null ? null : Date.parse(ended.endedAt) + ahead,
    detail: exitedWith(ended.exitCode)
  }
}

/**
 * Whether the crash of a session is the user's to see to, as the host judges
 * it: a child's is its parent's, unless the child was started to outlive that
 * parent and `isRunning` says the parent has ended.
 */
export function isUsersCrash(parentId: number | null, outlives: boolean, isRunning: (id: number) => boolean): boolean {
  return parentId === null || (outlives && !isRunning(parentId))
}

export const exitedWith = (code: number | null) => `Exited with code ${code}`

/** What a session is called while the user has given it no name, as on the desktop: a child keeps its parent's name for it. */
function ownTitleOf({ name, title, parentId }: SessionRecord): string {
  return (parentId ?? null) === null && title ? title : name
}

/** Each session followed by those it started, oldest first. */
function parentsFirst(sessions: HostSession[]): HostSession[] {
  const byAge = [...sessions].sort((a, b) => a.id - b.id)
  const listed = new Set(byAge.map(({ id }) => id))
  const children = new Map<number | null, HostSession[]>()
  for (const session of byAge) {
    // One whose parent has ended stands by itself.
    const under = session.parentId !== null && listed.has(session.parentId) ? session.parentId : null
    children.set(under, [...(children.get(under) ?? []), session])
  }
  const ordered: HostSession[] = []
  const add = (under: number | null) => {
    for (const session of children.get(under) ?? []) {
      ordered.push(session)
      add(session.id)
    }
  }
  add(null)
  return ordered
}
