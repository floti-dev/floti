import { expect, it } from 'vitest'
import { FakeClock } from '../../runtime/testkit'
import { type Direction, Stick } from './stick'

function held() {
  const clock = new FakeClock()
  const steps: Direction[] = []
  return { clock, steps, stick: new Stick(clock, (step) => steps.push(step)) }
}

it('a tap is no arrow, and a flick is one', () => {
  const { clock, steps, stick } = held()
  stick.move(3, 4)
  stick.end()
  expect(steps).toEqual([])
  stick.move(2, -20)
  stick.move(3, -60)
  stick.end()
  expect(steps).toEqual(['up'])
  expect(clock.waiting).toBe(0)
})

it('one that is held repeats after a while, faster the further it is', async () => {
  const { clock, steps, stick } = held()
  stick.move(0, 20)
  await clock.step(299)
  expect(steps).toHaveLength(1)
  await clock.step(1)
  expect(steps).toHaveLength(2)
  await clock.step(1_000)
  const near = steps.length
  stick.move(0, 100)
  await clock.step(1_000)
  expect(steps.length - near).toBeGreaterThan(near)
  expect(new Set(steps)).toEqual(new Set(['down']))
  stick.end()
})

it('a finger that wobbles near a diagonal or eases back goes on, and one that turns turns', async () => {
  const { clock, steps, stick } = held()
  stick.move(0, 20)
  stick.move(24, 20)
  stick.move(8, 4)
  await clock.step(300)
  expect(steps).toEqual(['down', 'down'])
  stick.move(40, 20)
  expect(steps.at(-1)).toBe('right')
  // Over the middle it is another at once, with a delay of its own.
  stick.move(-20, 0)
  expect(steps.at(-1)).toBe('left')
  const before = steps.length
  stick.move(2, 0)
  await clock.step(1_000)
  expect(steps).toHaveLength(before)
})
