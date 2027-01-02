import { expect, test } from 'vitest'
import type { Timing } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { FakeLink, HOST, settle } from './testkit'
import { connectionTiming, MOST_TIMINGS, msOf, takesTimings, Timings, wayOf } from './timings'
import { RequestFailed } from './types'

const link = () => new FakeLink(HOST, null, { loggedIn: () => {}, closed: () => {} }, { sshHostKey: null, code: null })

/** One that is told apart by its bytes. */
const timing = (bytes: number): Timing => ({ kind: 'connection', made: true, steps: {}, bytes, way: 'ssh', network: 'wifi' })

const sent = ({ asked }: FakeLink) => asked.map(({ channel, payload }) => [channel, (payload as { timing: { bytes: number } }[] | null)?.map(({ timing }) => timing.bytes)])

/** Timings on a link whose host takes them, with `isQuiet` under the test's hand. */
function begin() {
  const only = link()
  const now = { isQuiet: true, at: 1_000 }
  const timings = new Timings(() => now.at, () => now.isQuiet)
  timings.carryOver(only, true)
  const add = async (...bytes: number[]) => {
    for (const each of bytes) timings.add(timing(each))
    timings.advance()
    await settle()
  }
  const answer = async (response: unknown) => {
    only.asked.shift()?.answer(response)
    await settle()
  }
  return { only, now, timings, add, answer }
}

test('nothing is asked or sent while the user waits for something, and then all goes at once', async () => {
  const { only, now, timings, add, answer } = begin()
  now.isQuiet = false
  await add(1)
  expect(only.asked).toEqual([])
  now.isQuiet = true
  await add(2)
  expect(sent(only)).toEqual([['timings:wanted', undefined]])
  now.isQuiet = false
  await answer(true)
  expect(only.asked).toEqual([])
  now.isQuiet = true
  timings.advance()
  // Still not by the call itself, which may be in the middle of something.
  expect(only.asked).toEqual([])
  await settle()
  expect(sent(only)).toEqual([['timings:add', [1, 2]]])
  // One at a time.
  await add(3)
  expect(only.asked).toHaveLength(1)
  await answer(true)
  expect(sent(only)).toEqual([['timings:add', [3]]])
})

test.each([
  ['says no', (asked: FakeLink['asked'][number]) => asked.answer(false)],
  ['refuses', (asked: FakeLink['asked'][number]) => asked.fail(new RequestFailed('refused', 'internal', 'no'))]
])('a host that %s is sent none, and is asked again on the next connection', async (_, answers) => {
  const { only, timings, add } = begin()
  await add(1)
  const asked = only.asked.shift()
  if (asked) answers(asked)
  await settle()
  await add(2)
  expect(only.asked).toEqual([])
  const next = link()
  timings.carryOver(next, true)
  await add(3)
  expect(sent(next)).toEqual([['timings:wanted', undefined]])
  next.asked.shift()?.answer(true)
  await settle()
  expect(sent(next)).toEqual([['timings:add', [3]]])
})

test('a host from before there were timings is asked nothing', async () => {
  expect(takesTimings({ protocol: { major: 4, minor: 50 } })).toBe(false)
  expect(takesTimings({ protocol: { major: 4, minor: 51 } })).toBe(true)
  expect(takesTimings({ protocol: { major: 5, minor: 0 } })).toBe(true)
  const { timings, add } = begin()
  const older = link()
  timings.carryOver(older, false)
  await add(1)
  expect(older.asked).toEqual([])
})

test('what waited while there was no connection goes on the next, whose own answer counts', async () => {
  const { only, timings, add } = begin()
  await add(1)
  const first = only.asked.shift()
  first?.fail(new RequestFailed('offline', null, 'the connection ended'))
  await settle()
  timings.carryOver(null, true)
  await add(2)
  const next = link()
  timings.carryOver(next, true)
  await add()
  next.asked.shift()?.answer(true)
  await settle()
  expect(sent(next)).toEqual([['timings:add', [1, 2]]])
})

test('what failed goes once more with the next, and then no more', async () => {
  const { only, add, answer } = begin()
  await add(1)
  await answer(true)
  const fail = async () => {
    only.asked.shift()?.fail(new RequestFailed('refused', 'internal', 'the disk is full'))
    await settle()
  }
  await fail()
  expect(only.asked).toEqual([])
  await add(2)
  expect(sent(only)).toEqual([['timings:add', [1, 2]]])
  await fail()
  await add(3)
  expect(sent(only)).toEqual([['timings:add', [2, 3]]])
})

test('a host that keeps none any more says so as it is sent some, and what waits is dropped', async () => {
  const { only, add, answer } = begin()
  await add(1)
  await answer(true)
  await add(2)
  await answer(false)
  await add(3)
  expect(only.asked).toEqual([])
})

test('each says how long ago it was as it is sent, one that failed by then too', async () => {
  const { only, now, add, answer } = begin()
  const ago = () => (only.asked[0]?.payload as { agoMs: number }[]).map(({ agoMs }) => agoMs)
  await add(1)
  now.at += 400
  await answer(true)
  expect(ago()).toEqual([400])
  only.asked.shift()?.fail(new RequestFailed('refused', 'internal', 'no'))
  await settle()
  now.at += 100
  await add(2)
  expect(ago()).toEqual([500, 0])
})

test('the newest hundred wait', async () => {
  const { only, now, add, answer } = begin()
  now.isQuiet = false
  await add(...Array.from({ length: MOST_TIMINGS + 5 }, (_, at) => at))
  now.isQuiet = true
  await add()
  await answer(true)
  const [[, bytes] = []] = sent(only)
  expect(bytes).toHaveLength(MOST_TIMINGS)
  expect(bytes?.[0]).toBe(5)
})

test('a connection is timed by its steps and the way there', () => {
  const by = link()
  by.bytes = 21_400
  by.goes = { byRoute: true, direct: [] }
  const tried = { connected: false, times: { lookup: undefined, tcp: 800.4, list: 2 ** 40 } }
  expect(connectionTiming(tried, by, 'mobile')).toEqual({
    made: false,
    steps: { tcp: 800, list: 2 ** 32 - 1 },
    bytes: 21_400,
    way: 'direct',
    network: 'mobile'
  })
  by.throughRelay = true
  expect(wayOf(by)).toBe('relayed')
  by.goes = { byRoute: false }
  expect(wayOf(by)).toBe('ssh')
  expect(wayOf(link())).toBe('unknown')
  expect(msOf(-3)).toBe(0)
})
