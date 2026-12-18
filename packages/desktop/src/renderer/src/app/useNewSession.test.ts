import { act, renderHook, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { HistoryPage, HistoryProject, HistorySession, LaunchAgents, SessionRecord } from '@floti/core'
import type { LaunchedSession } from '../../../shared/ipc'
import { bridge, remoteBridge } from './bridge.testkit'
import { useNewSession } from './useNewSession'

vi.mock('./bridge', () => import('./bridge.testkit'))

const ALPHA = 'C:\\work\\Alpha'

function folder(project: string, lastAt: number): HistoryProject {
  return { project, name: project, sessions: 1, prompts: 1, lastAt, resumable: 1, exists: true }
}

const conversation = { sessionId: 'c1', project: ALPHA, title: 'fix the export' } as HistorySession
const session = { id: 7, name: 'Alpha', cwd: ALPHA } as SessionRecord

beforeEach(() => {
  bridge.reset()
  bridge.answer('history:projects', () => [folder(ALPHA, 500), folder('C:\\work\\beta', 300)])
  bridge.answer('history:sessions', (): HistoryPage => ({ sessions: [conversation], total: 1, tookMs: 1 }))
})

describe('useNewSession', () => {
  it('opens on a folder and reads when each folder was last used, keyed by lower-cased path', async () => {
    const { result } = renderHook(() => useNewSession())
    expect(result.current.open).toBe(false)

    act(() => result.current.show(ALPHA))
    expect(result.current.open).toBe(true)
    expect(result.current.initialPath).toBe(ALPHA)
    await waitFor(() =>
      expect([...result.current.recency]).toEqual([
        ['c:\\work\\alpha', 500],
        ['c:\\work\\beta', 300]
      ])
    )
  })

  it('reads a folder’s conversations once per opening, and again after the next one', async () => {
    const { result } = renderHook(() => useNewSession())
    act(() => result.current.show(null))
    act(() => {
      result.current.loadResumable([ALPHA])
      result.current.loadResumable([ALPHA.toUpperCase()])
    })
    await waitFor(() => expect(result.current.resumable.get('c:\\work\\alpha')).toEqual([conversation]))
    expect(bridge.invoked('history:sessions')).toEqual([{ project: ALPHA, resumableOnly: true, limit: 3 }])

    act(() => result.current.hide())
    act(() => result.current.show(null))
    expect(result.current.resumable.size).toBe(0)
    act(() => result.current.loadResumable([ALPHA]))
    await waitFor(() => expect(bridge.invoked('history:sessions')).toHaveLength(2))
  })

  it('reads the host’s agents when it opens, afresh each time showing the last answer meanwhile, and has none when they cannot be read', async () => {
    const agents: LaunchAgents = {
      agents: [],
      bad: [],
      backends: [{ id: 'claude-code', name: 'Claude Code', models: ['opus'], efforts: ['high'], auto: true }],
      folder: '',
      readOnly: null,
      shipped: []
    }
    bridge.answer('agents:list', () => agents)
    const { result } = renderHook(() => useNewSession())
    expect(result.current.agents).toBeNull()
    act(() => result.current.show(null))
    await waitFor(() => expect(result.current.agents).toEqual(agents))
    expect(bridge.invoked('agents:list')).toHaveLength(1)

    bridge.answer('agents:list', () => {
      throw new Error('The host cannot read its agents.')
    })
    act(() => result.current.hide())
    act(() => result.current.show(null))
    // The programs are listed as it opens: the last answer stands while the
    // host is asked again.
    expect(result.current.agents).toEqual(agents)
    await waitFor(() => expect(result.current.agents).toEqual({ agents: [], bad: [], backends: [], folder: '', readOnly: null, shipped: [] }))
    expect(bridge.invoked('agents:list')).toHaveLength(2)
    expect(result.current.error).toBeNull()
  })

  it('shows no other host’s agents, and reads them again when the host says they changed', async () => {
    const listing = (id: string): LaunchAgents => ({
      agents: [],
      bad: [],
      backends: [{ id, name: id, models: [], efforts: [], auto: false }],
      folder: '',
      readOnly: null,
      shipped: []
    })
    let answer = listing('claude-code')
    bridge.answer('agents:list', () => answer)
    remoteBridge('far').answer('agents:list', () => listing('other-agent'))
    const { result } = renderHook(() => useNewSession())
    act(() => result.current.show(null))
    await waitFor(() => expect(result.current.agents).toEqual(listing('claude-code')))

    // A read behind the opening found Codex installed: the open launcher shows it.
    answer = listing('codex')
    act(() => bridge.emit('agents:changed', { names: [] }))
    await waitFor(() => expect(result.current.agents).toEqual(listing('codex')))

    remoteBridge('far').answer('history:projects', () => [])
    act(() => result.current.setHost('far'))
    expect(result.current.agents).toBeNull()
    await waitFor(() => expect(result.current.agents).toEqual(listing('other-agent')))
  })

  it('launches at the pane’s grid, and says what could not be composed', async () => {
    const launched: LaunchedSession = {
      session,
      overlays: [],
      composedInstructions: false,
      warnings: ['Overlay skipped - C:\\gone is not there any more.']
    }
    bridge.answer('session:launch', () => launched)
    const { result } = renderHook(() => useNewSession())

    let answer: LaunchedSession | null = null
    await act(async () => {
      answer = await result.current.launch(
        { cwd: ALPHA, projectPath: ALPHA, profileId: 3, permissionMode: 'plan', resume: null },
        null
      )
    })
    expect(answer).toEqual(launched)
    expect(bridge.invoked('session:launch')).toEqual([
      expect.objectContaining({ cwd: ALPHA, profileId: 3, permissionMode: 'plan', resume: null, cols: expect.any(Number) })
    ])
    expect(result.current.warning).toBe('Overlay skipped - C:\\gone is not there any more.')
    expect(result.current.busy).toBe(false)
  })

  it('hands back the sentence main refused with, without the channel Electron puts on it', async () => {
    bridge.answer('session:launch', () => {
      throw new Error("Error invoking remote method 'session:launch': Error: That profile no longer exists.")
    })
    const { result } = renderHook(() => useNewSession())
    let answer: LaunchedSession | null = session as never
    await act(async () => {
      answer = await result.current.launch(
        { cwd: ALPHA, profileId: 9, permissionMode: null, resume: null },
        null
      )
    })
    expect(answer).toBeNull()
    expect(result.current.error).toBe('That profile no longer exists.')
    act(() => result.current.dismissError())
    expect(result.current.error).toBeNull()
  })

  it('opened on build-box, reads and starts through build-box’s bridge only, and switching reads this PC’s', async () => {
    const box = remoteBridge('h1')
    box.reset()
    box.answer('history:projects', () => [folder('/home/you/work/infra', 900)])
    box.answer('history:sessions', (): HistoryPage => ({ sessions: [], total: 0, tookMs: 1 }))
    const launched: LaunchedSession = {
      session: { ...session, cwd: '/home/you/work/infra' },
      overlays: [],
      composedInstructions: false,
      warnings: []
    }
    box.answer('session:launch', () => launched)
    bridge.clearRecords()
    const { result } = renderHook(() => useNewSession())

    act(() => result.current.show(null, 'h1'))
    expect(result.current.host).toBe('h1')
    await waitFor(() => expect([...result.current.recency]).toEqual([['/home/you/work/infra', 900]]))
    act(() => result.current.loadResumable(['/home/you/work/infra']))
    await waitFor(() => expect(box.invoked('history:sessions')).toHaveLength(1))
    await act(async () => {
      await result.current.launch(
        { cwd: '/home/you/work/infra', projectPath: '/home/you/work/infra', profileId: null, permissionMode: null, resume: null },
        null
      )
    })
    expect(box.invoked('session:launch')).toEqual([expect.objectContaining({ cwd: '/home/you/work/infra' })])
    // Nothing was read, started or written on this PC.
    expect(bridge.invocations).toEqual([])

    act(() => result.current.setHost('local'))
    expect(result.current.host).toBe('local')
    await waitFor(() => expect(result.current.recency.get('c:\\work\\alpha')).toBe(500))
    expect(box.invoked('history:projects')).toHaveLength(1)
  })
})
