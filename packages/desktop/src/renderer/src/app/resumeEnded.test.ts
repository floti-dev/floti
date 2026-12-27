import { useCallback } from 'react'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import type { SessionRecord } from '@floti/core'
import { EMPTY_LAYOUT, LOCAL_HOST_KEY, openTab, type PaneRef, PLAIN_BACKEND, toSaved } from '@floti/core/types'
import { bridge } from './bridge.testkit'
import { endedConversation, goOnInPlace, resumedInPlace } from './resumeEnded'
import { useArrangements } from './useArrangements'
import { useSessions } from './useSessions'

vi.mock('./bridge', () => import('./bridge.testkit'))
vi.mock('./terminals', () => ({ disposeTerminal: vi.fn(), estimateGrid: () => ({ cols: 120, rows: 40 }) }))

const ended = (more: Partial<SessionRecord> = {}): SessionRecord =>
  ({ id: 3, status: 'exited', exitCode: 3, claudeSessionId: 'c1', backend: 'claude-code', ...more }) as SessionRecord

describe('the conversation an ended session is resumed by', () => {
  it('is there however it ended, with the agent it was started as', () => {
    expect(endedConversation(ended())).toEqual({ id: 'c1', agent: undefined })
    expect(endedConversation(ended({ exitCode: 0, agent: 'reviewer' }))).toEqual({ id: 'c1', agent: 'reviewer' })
    expect(endedConversation(ended({ stopped: true, endedBy: 'person' }))).not.toBeNull()
  })

  it.each<[string, Partial<SessionRecord>]>([
    ['runs', { status: 'running' }],
    ['was lost with its host', { status: 'lost' }],
    ['has no conversation', { claudeSessionId: null }],
    ['is a command', { command: 'pnpm test' }],
    ['is a plain tab', { backend: PLAIN_BACKEND }]
  ])('is not there for one that %s', (_, more) => {
    expect(endedConversation(ended(more))).toBeNull()
  })
})

const NONE: readonly PaneRef[] = []

describe('a resumed session', () => {
  const opened = [1, 3, 5].reduce((layout, id) => openTab(layout, { kind: 'session', id }), EMPTY_LAYOUT)
  const saved = toSaved(opened)
  const only = { onShow: true, others: [] }
  const tabs = (layout: typeof opened): unknown => layout.groups.map((group) => group.tabs)

  it('has the tab of the one it goes on from', () => {
    const placed = resumedInPlace(opened, only, 3, 9, LOCAL_HOST_KEY)
    expect(tabs(placed)).toEqual([[1, 9, 5].map((id) => ({ kind: 'session', id }))])
  })

  it('has a tab of its own where that was closed meanwhile', () => {
    const placed = resumedInPlace(opened, only, 4, 9, LOCAL_HOST_KEY)
    expect(tabs(placed)).toEqual([[1, 3, 5, 9].map((id) => ({ kind: 'session', id }))])
  })

  it('has no tab here where another arrangement had the ended one', () => {
    const other = openTab(EMPTY_LAYOUT, { kind: 'session', id: 4 })
    expect(resumedInPlace(opened, { onShow: true, others: [other] }, 4, 9, LOCAL_HOST_KEY)).toBe(opened)
    const placed = resumedInPlace(other, { onShow: false, others: [opened] }, 4, 9, LOCAL_HOST_KEY)
    expect(tabs(placed)).toEqual([[{ kind: 'session', id: 9 }]])
  })

  it('keeps that tab as the ended one is forgotten at once, before the window has drawn either', async () => {
    bridge.reset()
    bridge.answer('session:list', () => [1, 3, 5].map((id) => ended({ id })))
    bridge.answer('session:activity', () => [])
    bridge.answer('session:close', () => ({ closed: true }))
    const { result } = renderHook(() => {
      const state = useSessions(vi.fn())
      const { sessions } = state
      const keep = useCallback((ref: PaneRef) => ref.kind === 'session' && sessions.some((s) => s.id === ref.id), [sessions])
      const { onShow, commitHeld } = useArrangements({ saved, keep, extra: NONE })
      return { state, commitHeld, drawn: onShow }
    })
    await waitFor(() => expect(result.current.state.sessions).toHaveLength(3))
    const { state, commitHeld } = result.current
    await act(async () => {
      goOnInPlace(LOCAL_HOST_KEY, 3, ended({ id: 9, status: 'running' }), { adopt: state.adopt, commitHeld, close: state.close })
      await Promise.resolve()
    })
    expect(result.current.state.sessions.map((session) => session.id)).toEqual([1, 5, 9])
    expect(tabs(result.current.drawn)).toEqual([[1, 9, 5].map((id) => ({ kind: 'session', id }))])
  })
})
