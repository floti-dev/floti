import { act, renderHook } from '@testing-library/react'
import type { ServerShare, SessionRecord, SharesStatus } from '@floti/core/types'
import { expect, it, vi } from 'vitest'
import type { DesktopBridge } from '../../../shared/ipc'
import { serversOf, useShares } from './useShares'

vi.mock('./bridge', () => ({ bridgeFor: vi.fn() }))

const server = (session: number, port: number, phase: ServerShare['phase'] = 'shared'): ServerShare => ({
  session,
  port,
  phase,
  address: null
})
const status = (...servers: ServerShare[]): SharesStatus => ({ on: true, problem: null, servers, artifacts: [] })

it('keeps what each host says until it says nothing, or is not followed any more', () => {
  const tell = new Map<string, (status: SharesStatus | null) => void>()
  const bridges = (host: string): DesktopBridge =>
    ({
      on: (_channel: string, listener: (status: SharesStatus | null) => void) => {
        tell.set(host, listener)
        return () => tell.delete(host)
      }
    }) as unknown as DesktopBridge
  const { result, rerender } = renderHook(({ hosts }) => useShares(hosts, bridges), {
    initialProps: { hosts: ['local', 'build-box'] }
  })
  act(() => {
    tell.get('local')?.(status(server(1, 5173)))
    tell.get('build-box')?.(status())
  })
  expect([...result.current]).toEqual([
    ['local', status(server(1, 5173))],
    ['build-box', status()]
  ])
  act(() => tell.get('local')?.(null))
  expect([...result.current.keys()]).toEqual(['build-box'])
  rerender({ hosts: [] })
  expect(tell.size).toBe(0)
  expect(result.current.size).toBe(0)
})

it('finds the servers of a session and of those under it, and leaves a debugger out', () => {
  // A child is listed before its parent.
  const sessions = [
    { id: 3, parentId: 2 },
    { id: 2, parentId: 1 },
    { id: 1, parentId: null },
    { id: 4 }
  ] as SessionRecord[]
  const said = status(server(3, 9000, 'private'), server(1, 5173), server(1, 9229, 'debugger'), server(4, 80))
  expect(serversOf(said, sessions, 1).map(({ port }) => port)).toEqual([5173, 9000])
  expect(serversOf(said, sessions, 3).map(({ port }) => port)).toEqual([9000])
  expect(serversOf(undefined, sessions, 1)).toEqual([])
})
