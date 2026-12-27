import { describe, expect, it } from 'vitest'
import type { SessionActivity, SessionActivityState, SessionRecord } from '@floti/core/types'
import {
  agentRow,
  indicatorOf,
  sessionNote,
  startedAsAgent,
  statusCounts,
  waitedFor,
  statusHint
} from './sessionView'

function session(over: Partial<SessionRecord> = {}): SessionRecord {
  return {
    id: 1,
    name: 'shop',
    label: null,
    cwd: 'C:\\work\\shop',
    branch: 'main',
    projectPath: 'C:\\work\\shop',
    profileId: null,
    argv: [],
    claudeSessionId: 'conversation',
    status: 'running',
    startedAt: '2026-10-02T10:00:00.000Z',
    endedAt: null,
    durationMs: null,
    exitCode: null,
    ...over
  }
}

function said(
  activity: SessionActivity | null,
  waitingFor: string | null = null,
  message: string | null = null
): SessionActivityState {
  return { id: 1, activity, waitingFor, message, claudeSessionId: activity === null ? null : 'conversation' }
}

const MINUTE = 60_000

describe('the crumb of a session that handed control back', () => {
  const now = Date.parse('2026-10-02T12:00:00.000Z')

  it('says in its row how long one has waited, once that is a minute, and only idle of one that is done', () => {
    expect(sessionNote('pending', now - 10 * MINUTE, now)).toBe('waiting')
    expect(waitedFor('pending', now - 10 * MINUTE, now)).toBe('10m')
    expect(waitedFor('pending', now - MINUTE, now)).toBe('1m')
    expect(waitedFor('pending', now - MINUTE + 1, now)).toBeUndefined()
    expect(waitedFor('pending', null, now)).toBeUndefined()
    expect(sessionNote('idle', now - 10 * MINUTE, now)).toBe('idle')
    expect(waitedFor('idle', now - 10 * MINUTE, now)).toBeUndefined()
  })
})

describe('indicatorOf', () => {
  it('paints a running session with what its record says it is doing', () => {
    expect(indicatorOf(session(), said('busy'))).toBe('busy')
    expect(indicatorOf(session(), said('waiting', 'permission prompt'))).toBe('waiting')
    expect(indicatorOf(session(), said('idle'))).toBe('idle')
    expect(indicatorOf(session(), said('shell'))).toBe('pending')
    expect(indicatorOf(session(), said('idle'), true)).toBe('pending')
  })

  it('paints a plain tab with what its program reports: working, idle, needs you or error', () => {
    expect(indicatorOf(session(), said('busy'))).toBe('busy')
    expect(indicatorOf(session(), said('idle'))).toBe('idle')
    expect(indicatorOf(session(), said('waiting', 'question'))).toBe('waiting')
    expect(indicatorOf(session(), said('error', null, 'build failed'))).toBe('error')
    // A program that has exited is over, whatever it last reported.
    expect(indicatorOf(session({ status: 'exited', exitCode: 1 }), said('error', null, 'x'))).toBe('failed')
  })

  it('paints running, never a guess, where no live record speaks for the session', () => {
    // A stale record is dropped before it gets here, which leaves no activity.
    expect(indicatorOf(session(), said(null))).toBe('running')
    expect(indicatorOf(session(), undefined)).toBe('running')
  })

  it('lets how a session ended outrank the last thing its record said', () => {
    expect(indicatorOf(session({ status: 'exited', exitCode: 0 }), said('busy'))).toBe('ended')
    expect(indicatorOf(session({ status: 'exited', exitCode: 3 }), said('waiting'))).toBe('failed')
    expect(indicatorOf(session({ status: 'exited', exitCode: -1073741819 }), undefined)).toBe('failed')
    expect(indicatorOf(session({ status: 'exited', exitCode: null }), undefined)).toBe('ended')
    expect(indicatorOf(session({ status: 'lost' }), said('busy'))).toBe('ended')
  })

  it('S25: reads an agent the host ended as ended, and as stopped on its row, whatever code the system gave its end', () => {
    const stopped = session({ status: 'exited', exitCode: 1, stopped: true })
    expect(indicatorOf(stopped, undefined)).toBe('ended')
    expect(sessionNote('ended', null, 0, { stopped: true })).toBe('stopped')
    expect(sessionNote('ended', null, 0, { stopped: false })).toBe('ended')
    expect(sessionNote('failed', null, 0, { stopped: true })).toBe('failed')
  })

  it('says of a command child what its program reports, and once it ended its exit alone', () => {
    const command = (over: Partial<SessionRecord> = {}): SessionRecord => session({ command: 'pnpm test', ...over })
    expect(indicatorOf(command(), said('waiting', 'permission prompt'))).toBe('waiting')
    expect(indicatorOf(command(), said(null), true)).toBe('running')
    expect(indicatorOf(command({ status: 'exited', exitCode: 0 }), said('waiting'))).toBe('ended')
    expect(indicatorOf(command({ status: 'exited', exitCode: 2 }), undefined)).toBe('failed')
  })
})

describe('statusHint', () => {
  it('names what a reported block waits on, and a reported error, in the hint', () => {
    expect(statusHint(said('waiting', 'permission prompt'))).toBe('Needs you: permission prompt')
    expect(statusHint(said('waiting', 'question'))).toBe('Needs you: question')
    expect(statusHint(said('waiting', 'sign-in'))).toBe('Needs you: sign-in')
    expect(statusHint(said('error', null, 'build failed'))).toBe('Error: build failed')
    expect(statusHint(said('error'))).toBeNull()
  })
})

describe('statusCounts', () => {
  it('counts a session whose program reports an error as in error, never as idle', () => {
    const states = new Map<number, ReturnType<typeof indicatorOf>>([
      [1, 'busy'],
      [2, 'waiting'],
      [3, 'error'],
      [4, 'idle'],
      [5, 'running'],
      [6, 'pending']
    ])
    const running = [...states.keys()].map((id) => session({ id }))
    const ended = session({ id: 7, status: 'exited', exitCode: 0 })
    expect(statusCounts([...running, ended], (each) => states.get(each.id) ?? 'ended')).toEqual({
      working: 1,
      waiting: 1,
      error: 1,
      running: 0,
      pending: 1,
      idle: 2
    })
  })

  it('counts a command child whose command runs as running, never as idle, and one that exited not at all', () => {
    const sessions = [
      session({ id: 1 }),
      session({ id: 2, command: 'pnpm test' }),
      session({ id: 3, command: 'pnpm build' }),
      session({ id: 4, command: 'pnpm lint', status: 'exited', exitCode: 0 })
    ]
    expect(statusCounts(sessions, () => 'running')).toEqual({
      working: 0,
      waiting: 0,
      error: 0,
      running: 2,
      pending: 0,
      idle: 1
    })
  })

  it('counts a command that reports by what it reports, and the terminals that do', () => {
    const states = new Map<number, ReturnType<typeof indicatorOf>>([
      [2, 'waiting'],
      [3, 'idle'],
      [4, 'running']
    ])
    const commands = [...states.keys()].map((id) => session({ id, command: 'pnpm test' }))
    expect(statusCounts(commands, (each) => states.get(each.id) ?? 'ended', ['waiting', 'busy', 'error'])).toEqual({
      working: 1,
      waiting: 2,
      error: 1,
      running: 1,
      pending: 0,
      idle: 1
    })
  })
})

describe('the agent tag of a session a person started as an agent', () => {
  it('A23: is set for a session with an agent and no parent', () => {
    expect(startedAsAgent(session({ agent: 'lead' }))).toBe('lead')
    expect(startedAsAgent(session({ agent: 'lead', parentId: null }))).toBe('lead')
    expect(agentRow(session({ agent: 'lead' }))).toEqual({ agent: 'lead' })
  })

  it('A23: is not set for a child, a command child or a session started as no agent', () => {
    expect(startedAsAgent(session({ agent: 'reviewer', parentId: 7, parentName: 'api-refactor' }))).toBeUndefined()
    // A child whose parent's name is not known is still a child.
    expect(startedAsAgent(session({ agent: 'reviewer', parentId: 7 }))).toBeUndefined()
    expect(startedAsAgent(session({ command: 'pnpm test' }))).toBeUndefined()
    expect(startedAsAgent(session({ agent: null }))).toBeUndefined()
    expect(startedAsAgent(session({ agent: '' }))).toBeUndefined()
    expect(startedAsAgent(session())).toBeUndefined()
    expect(agentRow(session({ agent: 'reviewer', parentId: 7 }))).toBeNull()
  })
})
