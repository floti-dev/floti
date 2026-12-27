import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { LineToast, TOLD_MS } from './LineToast'

beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())
const pass = (ms: number) => act(() => void vi.advanceTimersByTime(ms))

it('goes by itself when it only tells something, and not under the pointer', () => {
  const onDismiss = vi.fn()
  render(<LineToast text="Resumed 5 sessions." failed={false} onDismiss={onDismiss} />)
  fireEvent.pointerEnter(screen.getByRole('status'))
  pass(TOLD_MS * 2)
  expect(onDismiss).not.toHaveBeenCalled()
  fireEvent.pointerLeave(screen.getByRole('status'))
  pass(TOLD_MS - 1)
  expect(onDismiss).not.toHaveBeenCalled()
  pass(1)
  expect(onDismiss).toHaveBeenCalledOnce()
})

it('stays until it is closed when something failed', () => {
  const onDismiss = vi.fn()
  render(<LineToast text="The path could not be copied." failed onDismiss={onDismiss} />)
  pass(TOLD_MS * 10)
  expect(onDismiss).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
  expect(onDismiss).toHaveBeenCalledOnce()
})
