import { act, renderHook } from '@testing-library/react'
import { DEFAULT_SETTINGS } from '@floti/core/types'
import { expect, it, vi } from 'vitest'
import type { DesktopBridge, RouteStatus } from '../../../shared/ipc'
import { useHostReach } from './useHostReach'

vi.mock('./bridge', () => ({ bridgeFor: vi.fn() }))

const LOCAL = 'local'
const BUILD_BOX = 'build-box'

it('gives each host that says how it stands its own switch, and sends a change to that host alone', async () => {
  const asked: unknown[][] = []
  const tell = new Map<string, (status: RouteStatus | null) => void>()
  const bridges = (host: string): DesktopBridge =>
    ({
      invoke: async (channel: string, payload?: unknown) => {
        asked.push([host, channel, payload])
        if (host === BUILD_BOX) throw new Error("Error invoking remote method 'settings:write': Error: refused there")
      },
      on: (_channel: string, listener: (status: RouteStatus | null) => void) => {
        tell.set(host, listener)
        return () => tell.delete(host)
      },
      send: () => undefined
    }) as unknown as DesktopBridge
  const settingsOf = (host: string) => (host === 'unread' ? null : { ...DEFAULT_SETTINGS, reachAnywhere: host === LOCAL })
  const { result, rerender } = renderHook(({ hosts }) => useHostReach(hosts, settingsOf, bridges), {
    initialProps: { hosts: [LOCAL, BUILD_BOX, 'unread'] }
  })
  expect(result.current.size).toBe(0)
  act(() => {
    for (const listener of tell.values()) listener({ on: true, joined: true, problem: null })
  })
  expect([...result.current.keys()]).toEqual([LOCAL, BUILD_BOX])
  expect(result.current.get(LOCAL)).toMatchObject({ anywhere: true, joined: true, sshPort: 22, relay: '' })

  await expect(result.current.get(LOCAL)?.onNewAddress()).resolves.toBeNull()
  await expect(result.current.get(BUILD_BOX)?.onChange({ reachAnywhere: true })).resolves.toBe('refused there')
  expect(asked).toEqual([
    [LOCAL, 'route:newAddress', undefined],
    [BUILD_BOX, 'settings:write', { reachAnywhere: true }]
  ])

  act(() => tell.get(LOCAL)?.(null))
  expect([...result.current.keys()]).toEqual([BUILD_BOX])
  rerender({ hosts: [] })
  expect(tell.size).toBe(0)
  expect(result.current.size).toBe(0)
})
