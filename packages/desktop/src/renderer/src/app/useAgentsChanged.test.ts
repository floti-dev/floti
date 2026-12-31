import { act, renderHook, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { LaunchAgents } from '@floti/core/types'
import { bridge, remoteBridge } from './bridge.testkit'
import { useInstalledBackends } from './useInstalledBackends'
import { useLaunchBackends } from './useLaunchBackends'

vi.mock('./bridge', () => import('./bridge.testkit'))

/** What a host answers with OpenCode's `models`: none until it has read them. */
function listing(...models: string[]): LaunchAgents {
  return {
    agents: [],
    bad: [],
    backends: [{ id: 'opencode', name: 'OpenCode', models, efforts: [], auto: false }],
    folder: '',
    readOnly: null,
    shipped: []
  }
}

beforeEach(() => {
  bridge.reset()
  remoteBridge('far').reset()
})

describe('a host that read a program’s models after it first answered', () => {
  it('fills what the + menu and Start offer on that host, while they are up', async () => {
    let far = listing()
    bridge.answer('agents:list', () => listing('here/one'))
    remoteBridge('far').answer('agents:list', () => far)
    const hosts = ['local', 'far']
    const { result } = renderHook(() => useLaunchBackends(hosts, ''))
    await waitFor(() => expect(result.current.get('far')?.backends[0]?.models).toEqual([]))

    far = listing('there/two')
    act(() => remoteBridge('far').emit('agents:changed', { names: [] }))
    await waitFor(() => expect(result.current.get('far')?.backends[0]?.models).toEqual(['there/two']))
    expect(result.current.get('local')?.backends[0]?.models).toEqual(['here/one'])
  })

  it('fills the profile editor’s pickers while it is open, and asks nothing once it is shut', async () => {
    let answer = listing()
    bridge.answer('agents:list', () => answer)
    const { result, rerender } = renderHook(({ asking }) => useInstalledBackends('local', asking), {
      initialProps: { asking: true }
    })
    await waitFor(() => expect(result.current?.[0]?.models).toEqual([]))

    answer = listing('here/one')
    act(() => bridge.emit('agents:changed', { names: [] }))
    await waitFor(() => expect(result.current?.[0]?.models).toEqual(['here/one']))

    rerender({ asking: false })
    bridge.clearRecords()
    act(() => bridge.emit('agents:changed', { names: [] }))
    expect(bridge.invoked('agents:list')).toEqual([])
  })
})
