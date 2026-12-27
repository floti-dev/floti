import { expect, it, vi } from 'vitest'
import { createPanelDrag } from './panelDrag'

function dragged() {
  let press: (() => void) | null = null
  const keys = {
    register: vi.fn((_: string, pressed: () => void) => {
      press = pressed
      return true
    }),
    unregister: vi.fn(() => {
      press = null
    })
  }
  return { drag: createPanelDrag(keys), keys, isHeld: () => press !== null, escape: () => press?.() }
}

it('has Escape only while the pointer is outside, and for one press', () => {
  const { drag, isHeld, escape } = dragged()
  const held = (['start', 'outside', 'inside', 'outside', 'end'] as const).map((at) => {
    drag.follow(at)
    return isHeld()
  })
  expect(held).toEqual([false, true, false, true, false])
  drag.follow('outside')
  escape()
  expect(isHeld()).toBe(false)
})

it('says once that a drag was cancelled, and not of the next one', () => {
  const { drag, escape } = dragged()
  const out = (isCancelled: boolean): void => {
    drag.follow('start')
    drag.follow('outside')
    if (isCancelled) escape()
    drag.follow('end')
  }
  out(false)
  expect(drag.cancelled()).toBe(false)
  out(true)
  expect([drag.cancelled(), drag.cancelled()]).toEqual([true, false])
  out(true)
  out(false)
  expect(drag.cancelled()).toBe(false)
})
