import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { useKeyboardReturn } from './useKeyboardReturn'

it('gives the keyboard back to what had it, and to the panel in focus once that is gone', async () => {
  const toPanel = vi.fn()
  const { result } = renderHook(() => useKeyboardReturn(toPanel))
  const field = document.body.appendChild(document.createElement('input'))
  field.focus()
  result.current.note()
  field.blur()
  result.current.end(false)
  result.current.end(true)
  expect(toPanel).toHaveBeenCalledOnce()

  field.focus()
  result.current.note()
  field.blur()
  result.current.end(true)
  await vi.waitFor(() => expect(document.activeElement).toBe(field))

  result.current.note()
  field.remove()
  result.current.end(true)
  expect(toPanel).toHaveBeenCalledTimes(2)
})

it('gives it to what a panel shows when only the panel had it, as while its web page does, and leaves a field in one alone', async () => {
  const toPanel = vi.fn()
  const { result } = renderHook(() => useKeyboardReturn(toPanel))
  const panel = document.body.appendChild(document.createElement('section'))
  panel.dataset['panel'] = 'browser:3'
  panel.tabIndex = -1
  const address = panel.appendChild(document.createElement('input'))
  address.focus()
  result.current.note()
  address.blur()
  result.current.end(true)
  await vi.waitFor(() => expect(document.activeElement).toBe(address))
  expect(toPanel).not.toHaveBeenCalled()

  panel.focus()
  result.current.note()
  panel.blur()
  result.current.end(true)
  await vi.waitFor(() => expect(toPanel).toHaveBeenCalledOnce())
  panel.remove()
})
