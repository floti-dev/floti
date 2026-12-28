import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { AgentChangeResult } from '@floti/core/types'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import { bridge, remoteBridge } from '../bridge.testkit'
import { restoreAgent, useAgentToast } from './useAgentToast'

vi.mock('../bridge', () => import('../bridge.testkit'))

const restored = (refusal: string | null): AgentChangeResult => ({
  changed: refusal === null,
  file: null,
  refusal,
  problems: [],
  conflict: null
})

beforeEach(() => {
  vi.useFakeTimers()
  bridge.reset()
  remoteBridge('buildbox').reset()
})
afterEach(() => vi.useRealTimers())

describe('a deleted agent’s toast', () => {
  it('stays until closed, and its Undo puts the agent back through agents:restore on its host', async () => {
    const there = remoteBridge('buildbox')
    there.answer('agents:restore', () => restored(null))
    const { result } = renderHook(() => useAgentToast())

    act(() => result.current.raise('Deleted triage', 'Undo puts it back.', restoreAgent('buildbox', 'triage')))
    await act(async () => void (await vi.advanceTimersByTimeAsync(60 * 60 * 1000)))
    expect(result.current.toasts.map(({ title }) => title)).toEqual(['Deleted triage'])

    await act(() => result.current.runUndo(result.current.toasts.at(-1)!.key))
    expect(there.invoked('agents:restore')).toEqual([{ name: 'triage' }])
    expect(bridge.invoked('agents:restore')).toEqual([])
    expect(result.current.toasts).toEqual([])
  })

  it('keeps the toast and says why when the host does not put it back', async () => {
    bridge.answer('agents:restore', () => restored('triage.md changed since it was deleted.'))
    const { result } = renderHook(() => useAgentToast())
    act(() => result.current.raise('Deleted triage', null, restoreAgent(LOCAL_HOST_KEY, 'triage')))

    await act(() => result.current.runUndo(result.current.toasts.at(-1)!.key))
    expect(result.current.toasts[0]).toMatchObject({ title: 'Deleted triage', undoing: false, error: 'triage.md changed since it was deleted.' })

    act(() => result.current.close(result.current.toasts.at(-1)!.key))
    expect(result.current.toasts).toEqual([])
  })

  it('stands beside the next change’s, each with its own Undo', async () => {
    bridge.answer('agents:restore', () => restored(null))
    const { result } = renderHook(() => useAgentToast())
    act(() => result.current.raise('Deleted triage', null, restoreAgent(LOCAL_HOST_KEY, 'triage')))
    act(() => result.current.raise('Deleted lead', null, restoreAgent(LOCAL_HOST_KEY, 'lead')))
    act(() => result.current.raise('Started a session', null, () => Promise.resolve(null), undefined, 'Show'))
    expect(result.current.toasts.map(({ title }) => title)).toEqual(['Deleted triage', 'Deleted lead', 'Started a session'])

    await act(() => result.current.runUndo(result.current.toasts[0]!.key))
    expect(bridge.invoked('agents:restore')).toEqual([{ name: 'triage' }])
    expect(result.current.toasts.map(({ title }) => title)).toEqual(['Deleted lead', 'Started a session'])
  })
})

it('is replaced only by the next with Show, or the next about the same, and says once that its Undo is gone', async () => {
  const { result } = renderHook(() => useAgentToast())
  const gone = new Map<string, number>()
  const raise = (title: string, action: 'Undo' | 'Show', about?: string): void =>
    act(() =>
      result.current.raise(title, null, () => Promise.resolve(null), () => gone.set(title, (gone.get(title) ?? 0) + 1), action, about)
    )
  raise('font 1', 'Undo', 'font')
  raise('other', 'Undo', 'colour')
  raise('show 1', 'Show')
  raise('plain', 'Undo')
  raise('font 2', 'Undo', 'font')
  raise('show 2', 'Show')
  expect(result.current.toasts.map(({ title }) => title)).toEqual(['other', 'plain', 'font 2', 'show 2'])
  expect([...gone]).toEqual([['font 1', 1], ['show 1', 1]])

  const [other, plain] = result.current.toasts
  await act(() => result.current.runUndo(other!.key))
  act(() => result.current.close(plain!.key))
  act(() => result.current.close(plain!.key))
  expect([...gone]).toEqual([['font 1', 1], ['show 1', 1], ['other', 1], ['plain', 1]])
})
