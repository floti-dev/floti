import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { useAgentViews } from './useAgentViews'

const section = (name: 'agents' | 'computers') => ({ view: 'section', section: name }) as const
const line = (at: number) => ({ view: 'line', host: 'local', path: '/a.ts', line: at }) as const

it('shows a view at once for a session on show, and for another once the user goes to it', () => {
  const show = vi.fn()
  const { result, rerender } = renderHook(
    ({ front }: { front: number }) => useAgentViews({ isOnShow: (_, session) => session === front, show }),
    { initialProps: { front: 1 } }
  )
  result.current(section('agents'), 'local', 1)
  expect(show.mock.calls).toEqual([[section('agents')]])

  result.current(section('agents'), 'local', 2)
  result.current(section('computers'), 'local', 2)
  result.current(line(7), 'local', 2)
  rerender({ front: 3 })
  expect(show).toHaveBeenCalledOnce()

  rerender({ front: 2 })
  rerender({ front: 1 })
  rerender({ front: 2 })
  expect(show.mock.calls.slice(1)).toEqual([[section('computers')], [line(7)]])
})
