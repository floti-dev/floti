import { act, renderHook } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { DEFAULT_SETTINGS } from '@floti/core/types'
import type { AgentSetup } from '../../../shared/ipc'
import { bridge } from './bridge.testkit'
import { useSetup } from './useSetup'
import { PATIENCE } from '../../../../../../test/patience'

vi.mock('./bridge', () => import('./bridge.testkit'))

const CLAUDE: AgentSetup = {
  id: 'claude-code',
  name: 'Claude Code',
  installed: true,
  path: '/bin/claude',
  source: 'discovered',
  version: '2.1.225',
  semver: '2.1.225',
  tested: true,
  testedRange: { min: '2.1.0', max: '2.2.0' },
  configDir: '/home/you/.claude',
  configDirExists: true,
  auth: 'authenticated',
  authSignal: 'credentials present',
  error: null
}
const ANSWER: AgentSetup[] = [CLAUDE, { ...CLAUDE, id: 'other-agent', name: 'Other agent', installed: false, path: null }]

beforeEach(() => {
  bridge.reset()
  bridge.whenUnanswered('pending')
})

describe('useSetup status', () => {
  it('keeps status null, with the reason, when the first read fails', async () => {
    bridge.answer('setup:status', () => {
      throw new Error('This PC’s host can’t be used right now; see the notice above.')
    })
    const { result } = renderHook(() => useSetup(DEFAULT_SETTINGS, vi.fn()))
    await vi.waitFor(() => expect(result.current.statusError).toMatch(/can’t be used/), { timeout: PATIENCE })
    expect(result.current.agents).toBeNull()
  })

  it('keeps the last answered status when a later read fails, and clears the failure on the next answer', async () => {
    let reply: () => AgentSetup[] = () => ANSWER
    bridge.answer('setup:status', () => reply())
    const { result } = renderHook(() => useSetup(DEFAULT_SETTINGS, vi.fn()))
    await vi.waitFor(() => expect(result.current.agents).toEqual(ANSWER), { timeout: PATIENCE })

    reply = () => {
      throw new Error('host gone')
    }
    act(() => result.current.recheck())
    await vi.waitFor(() => expect(result.current.statusError).toBe('host gone'), { timeout: PATIENCE })
    expect(result.current.agents).toEqual(ANSWER)

    reply = () => ANSWER
    act(() => result.current.recheck())
    await vi.waitFor(() => expect(result.current.statusError).toBeNull(), { timeout: PATIENCE })
  })

  it('does not turn a refused Locate into a missing agent', async () => {
    bridge.answer('setup:status', () => ANSWER)
    bridge.answer('setup:locateBackend', () => {
      throw new Error('This PC’s host can’t be used right now; see the notice above.')
    })
    const { result } = renderHook(() => useSetup(DEFAULT_SETTINGS, vi.fn()))
    await vi.waitFor(() => expect(result.current.agents).toEqual(ANSWER), { timeout: PATIENCE })

    act(() => result.current.locateAgent('claude-code'))
    await vi.waitFor(() => expect(result.current.statusError).toMatch(/can’t be used/), { timeout: PATIENCE })
    expect(result.current.agents).toEqual(ANSWER)
  })

  it('puts the agent a Locate kept in its place among the others', async () => {
    bridge.answer('setup:status', () => ANSWER)
    const picked: AgentSetup = { ...ANSWER[1]!, installed: true, path: '/opt/other', source: 'setting' }
    bridge.answer('setup:locateBackend', ({ backend }: { backend: string }) => {
      expect(backend).toBe('other-agent')
      return picked
    })
    const { result } = renderHook(() => useSetup(DEFAULT_SETTINGS, vi.fn()))
    await vi.waitFor(() => expect(result.current.agents).toEqual(ANSWER), { timeout: PATIENCE })

    act(() => result.current.locateAgent('other-agent'))
    await vi.waitFor(() => expect(result.current.agents).toEqual([CLAUDE, picked]), { timeout: PATIENCE })
  })
})
