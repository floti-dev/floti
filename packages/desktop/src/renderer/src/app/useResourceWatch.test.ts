import { act, renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { useResourceWatch } from './useResourceWatch'

it('looks while the sessions pane or any chat does, and only at the hosts in question', () => {
  const local = vi.fn()
  const away = vi.fn()
  const { result, rerender } = renderHook(({ pane }) => useResourceWatch(pane, local, away), { initialProps: { pane: false } })
  expect(local).not.toHaveBeenCalled()
  act(() => result.current('local', true))
  act(() => result.current('local', true))
  expect(local.mock.calls).toEqual([[true]])
  expect(away).not.toHaveBeenCalled()
  act(() => result.current('local', false))
  rerender({ pane: true })
  expect(away.mock.calls).toEqual([[true]])
  act(() => result.current('local', false))
  expect(local.mock.calls).toEqual([[true]])
  rerender({ pane: false })
  expect(local.mock.calls).toEqual([[true], [false]])
  expect(away.mock.calls).toEqual([[true], [false]])
})
