import { expect, test } from 'vitest'
import { FakeClock } from '../runtime/testkit'
import type { HostProblem, HostState } from '../runtime/types'
import { Retrying } from './retrying'

test('Try again is there only once nothing has been under way for a second, and goes as it is pressed', async () => {
  const problem: HostProblem = { kind: 'unreachable', reason: 'timed out' }
  const offline: HostState = { state: 'offline', problem, retries: true }
  const connecting: HostState = { state: 'connecting', step: 'reaching', after: problem }
  const clock = new FakeClock()
  const retrying = new Retrying(offline, clock)
  const offered = () => !retrying.trying.get()
  // A page opened during a wait has it from the start.
  expect(offered()).toBe(true)
  retrying.follow(connecting)
  expect(offered()).toBe(false)
  await clock.step(20_000)
  expect(offered()).toBe(false)

  // A wait shorter than a second shows nothing.
  retrying.follow(offline)
  await clock.step(999)
  retrying.follow(connecting)
  await clock.step(5_000)
  expect(offered()).toBe(false)
  retrying.follow(offline)
  await clock.step(1_000)
  expect(offered()).toBe(true)

  // Pressed, it goes at once, also where the try ends as soon as it begins.
  retrying.pressed()
  retrying.follow(offline)
  expect(offered()).toBe(false)
  await clock.step(1_000)
  expect(offered()).toBe(true)
})
