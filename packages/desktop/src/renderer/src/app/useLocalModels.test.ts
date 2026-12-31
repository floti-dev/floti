import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { DEFAULT_SETTINGS, type LocalModelsState } from '@floti/core/types'
import type { DesktopBridge } from '../../../shared/ipc'
import { useLocalModels, type LocalModelsDeps } from './useLocalModels'

vi.mock('./bridge', () => ({ bridgeFor: vi.fn(), desktop: { invoke: vi.fn() } }))

const STATE = { models: [], folders: [], looking: false } as unknown as LocalModelsState

/** A bridge whose host says `told`, and refuses a download. */
function bridge(told: LocalModelsState | null) {
  const invoke = vi.fn((channel: string) =>
    channel === 'localModels:download' ? Promise.reject(new Error('There is no download for this computer.')) : Promise.resolve()
  )
  const made = {
    invoke,
    on: (_channel: string, listener: (state: LocalModelsState | null) => void) => {
      listener(told)
      return () => undefined
    }
  } as unknown as DesktopBridge
  return { invoke, bridges: () => made }
}

const deps = (patch: Partial<LocalModelsDeps>): LocalModelsDeps => ({ host: 'local', settings: DEFAULT_SETTINGS, write: vi.fn(async () => null), ...patch })

describe('useLocalModels', () => {
  it('is nothing while the host says nothing of local models, and asks nothing while off screen', () => {
    const old = bridge(null)
    expect(renderHook(() => useLocalModels(deps({ bridges: old.bridges }))).result.current).toBeUndefined()
    expect(renderHook(() => useLocalModels(deps({ host: null, bridges: old.bridges }))).result.current).toBeUndefined()
    expect(old.invoke).not.toHaveBeenCalled()
  })

  it('says why the host refused, and picks folders on this PC only', async () => {
    const host = bridge(STATE)
    const { result } = renderHook(() => useLocalModels(deps({ bridges: host.bridges })))
    await waitFor(() => expect(result.current?.state).toBe(STATE))
    expect(result.current!.onChooseFolder).toBeDefined()
    act(() => result.current!.onDownload())
    await waitFor(() => expect(result.current!.problem).toBe('There is no download for this computer.'))
    act(() => result.current!.onLook())
    await waitFor(() => expect(result.current!.problem).toBeNull())

    const other = renderHook(() => useLocalModels(deps({ host: 'h1', bridges: host.bridges })))
    await waitFor(() => expect(other.result.current?.state).toBe(STATE))
    expect(other.result.current!.onChooseFolder).toBeUndefined()
  })
})
