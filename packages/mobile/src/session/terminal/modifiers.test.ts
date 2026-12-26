import { expect, it } from 'vitest'
import { FakeClock } from '../../runtime/testkit'
import { LOCKS_MS, Modifiers } from './modifiers'

const DOWN = { ctrl: true, alt: false, shift: false }

it('a tap holds a modifier for one key, and a second one lets go', async () => {
  const clock = new FakeClock()
  const modifiers = new Modifiers(clock)
  modifiers.tap('ctrl')
  expect(modifiers.take()).toEqual(DOWN)
  expect(modifiers.take()).toEqual({})
  modifiers.tap('ctrl')
  await clock.step(LOCKS_MS + 1)
  modifiers.tap('ctrl')
  expect(modifiers.take()).toEqual({})
})

it('one that is not there to be tapped is let go, locked or not', () => {
  const modifiers = new Modifiers(new FakeClock())
  modifiers.tap('ctrl')
  modifiers.tap('ctrl')
  modifiers.tap('alt')
  modifiers.keep(['ctrl', 'shift'])
  expect(modifiers.take()).toEqual(DOWN)
  modifiers.keep([])
  expect(modifiers.take()).toEqual({})
})

it('two quick taps lock it until the next', () => {
  const modifiers = new Modifiers(new FakeClock())
  modifiers.tap('ctrl')
  modifiers.tap('ctrl')
  expect([modifiers.take(), modifiers.take()]).toEqual([DOWN, DOWN])
  modifiers.tap('alt')
  expect(modifiers.take()).toEqual({ ...DOWN, alt: true })
  expect(modifiers.take()).toEqual(DOWN)
  modifiers.tap('ctrl')
  expect(modifiers.take()).toEqual({})
})
