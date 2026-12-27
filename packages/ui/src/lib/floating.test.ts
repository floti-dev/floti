import { expect, it, vi } from 'vitest'
import { floatAt, floatsOver, subscribeFloating } from './floating'

const at = (x: number, width = 100) => ({ x, y: 0, width, height: 100 })

it('covers what it lies over, and a page in it only by what is above', () => {
  const low = floatAt(at(0), { level: 0, page: 7 })
  const high = floatAt(at(300), { level: 1, page: 8 })
  // A page among the tiled panels, and the two that float.
  expect([floatsOver(at(50), 1), floatsOver(at(150), 1), floatsOver(at(0), 7), floatsOver(at(300), 8)]).toEqual([true, false, false, false])
  high.move(at(50))
  expect([floatsOver(at(0), 7), floatsOver(at(50), 8)]).toEqual([true, false])
  high.move(at(50), 0)
  low.move(at(0), 1)
  expect([floatsOver(at(0), 7), floatsOver(at(50), 8)]).toEqual([false, true])
  low.remove()
  expect(floatsOver(at(50), 8)).toBe(false)
  const notice = floatAt(at(50))
  expect(floatsOver(at(50), 8)).toBe(true)
  notice.remove()
  high.remove()
  expect(floatsOver(at(50))).toBe(false)
})

it('tells who listens of each change, and nothing once it is gone', () => {
  const heard = vi.fn()
  const off = subscribeFloating(heard)
  const box = floatAt(at(0))
  box.move(at(10))
  box.remove()
  box.move(at(20))
  box.remove()
  off()
  expect(heard).toHaveBeenCalledTimes(3)
})
