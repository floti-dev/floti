import { useCallback, useLayoutEffect, useRef, useState } from 'react'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import type { SessionRecord } from '@floti/core'
import { EMPTY_LAYOUT, LOCAL_HOST_KEY, openTab, type PaneLayout, type PaneRef, PLAIN_BACKEND, reconcile } from '@floti/core/types'
import { bridge } from './bridge.testkit'
import { endedConversation, goOnInPlace, resumedInPlace } from './resumeEnded'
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

describe('a resumed session', () => {
  const opened = [1, 3, 5].reduce((layout, id) => openTab(layout, { kind: 'session', id }), EMPTY_LAYOUT)
  const tabs = (layout: typeof opened): unknown => layout.groups.map((group) => group.tabs)

  it('has the tab of the one it goes on from', () => {
    const placed = resumedInPlace(opened, 3, 9, LOCAL_HOST_KEY)
    expect(tabs(placed)).toEqual([[1, 9, 5].map((id) => ({ kind: 'session', id }))])
  })

  it('has a tab of its own where that was closed meanwhile', () => {
    const placed = resumedInPlace(opened, 4, 9, LOCAL_HOST_KEY)
    expect(tabs(placed)).toEqual([[1, 3, 5, 9].map((id) => ({ kind: 'session', id }))])
  })

  it('keeps that tab as the ended one is forgotten at once, before the window has drawn either', async () => {
    bridge.reset()
    bridge.answer('session:list', () => [1, 3, 5].map((id) => ended({ id })))
    bridge.answer('session:activity', () => [])
    bridge.answer('session:close', () => ({ closed: true }))
    // The window's panes: a change is measured against the sessions it drew last.
    const { result } = renderHook(() => {
      const state = useSessions(vi.fn())
      const [layout, setLayout] = useState(opened)
      const { sessions } = state
      const keep = useCallback((ref: PaneRef) => ref.kind === 'session' && sessions.some((s) => s.id === ref.id), [sessions])
      const latest = useRef(keep)
      useLayoutEffect(() => {
        latest.current = keep
      }, [keep])
      const commit = useCallback(
        (op: (current: PaneLayout) => PaneLayout) => setLayout((current) => op(reconcile(current, latest.current, []))),
        []
      )
      return { state, commit, drawn: reconcile(layout, keep, []) }
    })
    await waitFor(() => expect(result.current.state.sessions).toHaveLength(3))
    const { state, commit } = result.current
    await act(async () => {
      goOnInPlace(LOCAL_HOST_KEY, 3, ended({ id: 9, status: 'running' }), { adopt: state.adopt, commit, close: state.close })
      await Promise.resolve()
    })
    expect(result.current.state.sessions.map((session) => session.id)).toEqual([1, 5, 9])
    expect(tabs(result.current.drawn)).toEqual([[1, 9, 5].map((id) => ({ kind: 'session', id }))])
  })
})
