import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { ELSEWHERE, NOT_SENT, useFirstTurn } from './useFirstTurn'

function launcher() {
  const send = vi.fn(() => Promise.resolve<string | null>(null))
  const view = renderHook(({ open }) => useFirstTurn(open, send), { initialProps: { open: false } })
  return { send, turn: () => view.result.current, open: (open: boolean) => view.rerender({ open }) }
}

it('gives the session the launcher starts the text, once', async () => {
  const { send, turn, open } = launcher()
  const sent = turn().hold('local', 'Sort by day.')
  open(true)
  turn().launched('local', 12)
  open(false)
  expect(await sent).toBeNull()
  turn().launched('local', 13)
  expect(send.mock.calls).toEqual([['local', 12, 'Sort by day.']])
})

it('sends nothing once the launcher is closed, or when the session is on another host', async () => {
  const { send, turn, open } = launcher()
  const closed = turn().hold('local', 'Sort by day.')
  open(true)
  open(false)
  expect(await closed).toBe(NOT_SENT)
  const moved = turn().hold('local', 'Sort by day.')
  open(true)
  turn().launched('build-box', 4)
  expect(await moved).toBe(ELSEWHERE)
  expect(send).not.toHaveBeenCalled()
})
