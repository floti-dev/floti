import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { arrangementOf, sessionRef } from '@floti/core/types'
import { useSplitPlace } from '../panels/useSplitPlace'
import { useStartBeside } from './useStartBeside'

function show() {
  const open = vi.fn()
  const alone = vi.fn()
  const onShow = arrangementOf(sessionRef(1))
  const { result, rerender } = renderHook(
    ({ launcherOpen }) => {
      const split = useSplitPlace(onShow, open)
      const start = useStartBeside({
        launcherOpen,
        hold: split.hold,
        clear: split.next,
        place: (id, beside, host = 'local') => (beside === true ? split.open(sessionRef(id, host), { host }) : alone(id, host))
      })
      return { split, start }
    },
    { initialProps: { launcherOpen: false } }
  )
  const fromPicker = (): void => {
    result.current.split.next('bottom')
    result.current.start.ask()
    rerender({ launcherOpen: true })
  }
  return { open, alone, result, rerender, fromPicker }
}
const BELOW = { host: 'local', at: { beside: 'session:1', edge: 'bottom' } }

it('puts a session started from a row where the picker was asked from, though the launcher closed before it came', () => {
  const { open, alone, result, rerender, fromPicker } = show()
  fromPicker()
  const place = result.current.start.take()
  rerender({ launcherOpen: false })
  place(7)
  expect(open).toHaveBeenCalledExactlyOnceWith(sessionRef(7), BELOW)
  expect(alone).not.toHaveBeenCalled()
})

it('forgets the side once the launcher closed with nothing started, and for the start after', () => {
  const { open, alone, result, rerender, fromPicker } = show()
  fromPicker()
  rerender({ launcherOpen: false })
  rerender({ launcherOpen: true })
  result.current.start.take()(8)
  expect(alone).toHaveBeenCalledExactlyOnceWith(8, 'local')
  // Start's own choice of beside has no side to go to.
  result.current.start.take()(9, true)
  expect(open).toHaveBeenCalledExactlyOnceWith(sessionRef(9), { host: 'local' })
})
