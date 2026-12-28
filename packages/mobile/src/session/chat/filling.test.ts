import { describe, expect, it } from 'vitest'
import { FakeClock } from '../../../../core/src/chat/chat.testkit'
import { Filling, LAID_OUT, type Where } from './filling'

function open(first: Partial<Where>) {
  const clock = new FakeClock()
  const filling = new Filling(clock)
  const where: Where = { pinned: true, offset: 0, height: 800, content: 800, ...first }
  let asked = 0
  return {
    clock,
    filling,
    asked: () => asked,
    /** The list tells of another size. */
    size: (next: Partial<Where>) => {
      Object.assign(where, next)
      filling.changed(
        () => where,
        () => asked++
      )
    }
  }
}

describe('a chat that has to fill its list', () => {
  it('asks for more once the keyboard closes and it no longer does', async () => {
    const { clock, size, asked } = open({})
    size({ height: 400, content: 600 })
    await clock.step(LAID_OUT)
    expect(asked()).toBe(0)
    size({ height: 800 })
    await clock.step(LAID_OUT)
    expect(asked()).toBe(1)
  })

  it('asks for more once an open run closes and it no longer does', async () => {
    const { clock, size, asked } = open({})
    size({ content: 1500 })
    await clock.step(LAID_OUT)
    expect(asked()).toBe(0)
    size({ content: 500 })
    await clock.step(LAID_OUT)
    expect(asked()).toBe(1)
  })

  it('waits until a height that is changing has settled, and asks once', async () => {
    const { clock, size, asked } = open({ content: 700 })
    for (const height of [500, 600, 700, 800]) {
      size({ height })
      await clock.step(LAID_OUT - 1)
    }
    expect(asked()).toBe(0)
    await clock.step(1)
    expect(asked()).toBe(1)
  })

  it('asks near its start only for one who has scrolled up', async () => {
    const { clock, size, asked } = open({ content: 1500, offset: 700 })
    size({ pinned: true })
    await clock.step(LAID_OUT)
    expect(asked()).toBe(0)
    size({ pinned: false })
    await clock.step(LAID_OUT)
    expect(asked()).toBe(1)
  })

  it('asks for nothing before the list has a height, or once stopped', async () => {
    const { clock, size, asked, filling } = open({})
    size({ height: 0, content: 0 })
    await clock.step(LAID_OUT)
    size({ height: 800, content: 100 })
    filling.stop()
    await clock.step(LAID_OUT)
    expect(asked()).toBe(0)
  })
})
