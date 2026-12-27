import { act, renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { useResourceWatch } from './useResourceWatch'

it('has a host look while anything here shows its sessions, and no other host', () => {
  const local = vi.fn()
  const away = vi.fn()
  const { result, unmount } = renderHook(() => useResourceWatch(local, away))
  expect(local).not.toHaveBeenCalled()
  act(() => result.current('local', true))
  act(() => result.current('local', true))
  expect(local.mock.calls).toEqual([[true]])
  expect(away).not.toHaveBeenCalled()
  act(() => result.current('box', true))
  expect(away.mock.calls).toEqual([['box', true]])
  act(() => result.current('local', false))
  expect(local.mock.calls).toEqual([[true]])
  act(() => result.current('local', false))
  expect(local.mock.calls).toEqual([[true], [false]])
  unmount()
  expect(away.mock.calls).toEqual([['box', true], ['box', false]])
})
