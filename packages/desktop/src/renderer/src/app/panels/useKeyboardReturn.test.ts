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
