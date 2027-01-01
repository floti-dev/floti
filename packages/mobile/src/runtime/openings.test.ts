import { expect, test } from 'vitest'
import type { OpeningTiming } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Channels } from './channels'
import { Openings } from './openings'
import { FakeLink, HOST } from './testkit'

const CHAT = 'session:conversation'

/** The chats of a phone that is connected, each followed as its page is there. */
function begin() {
  const at = { now: 1_000 }
  const timings: (OpeningTiming | null)[] = []
  const openings = new Openings(() => at.now, () => 'wifi', (timing) => timings.push(timing))
  const channels = new Channels(() => at.now, () => {}, openings)
  const connect = () => {
    const link = new FakeLink(HOST, null, { loggedIn: () => {}, closed: () => {} }, { sshHostKey: null, code: null })
    link.goes = { byRoute: true }
    channels.carryOver(link)
    channels.listing()
    channels.listed()
    return link
  }
  const follow = (session: number) => channels.follow(CHAT, { hostSessionId: session }, { event: () => {} })
  const pass = (ms: number) => void (at.now += ms)
  return { openings, channels, timings, connect, follow, pass }
}

const WIFI = { way: 'direct', network: 'wifi' } as const

test('a chat is timed from the tap until it is drawn, its message by when the core had it', () => {
  const { openings, channels, timings, connect, follow, pass } = begin()
  const link = connect()
  link.bytes = 30_000
  openings.tapped(4)
  expect(openings.waits).toBe(true)
  pass(50)
  channels.show(4)
  pass(10)
  follow(4)
  pass(400)
  link.bytes += 46_000
  link.subscriber(CHAT).snapshot({ tookMs: 12 }, () => ({ first: 300, whole: 100 }))
  // What comes again is no second answer.
  link.subscriber(CHAT).snapshot({ tookMs: 99 })
  pass(80)
  openings.drawn(4)
  openings.drawn(4)
  expect(timings).toEqual([
    { connected: true, had: false, askedMs: 60, firstMs: 160, wholeMs: 360, drawnMs: 540, hostMs: 12, bytes: 46_000, ...WIFI }
  ])
  expect(openings.waits).toBe(false)
})

test('one that is left says so with the steps it got to', () => {
  const { openings, channels, timings, connect, follow, pass } = begin()
  connect()
  const leave = channels.show(4)
  follow(4)
  pass(700)
  leave()
  openings.drawn(4)
  channels.show(5)
  pass(30)
  openings.left(5)
  channels.show(6)
  pass(40)
  openings.away()
  const left = { connected: true, had: false, ...WIFI }
  expect(timings).toEqual([{ ...left, askedMs: 0, leftMs: 700 }, { ...left, leftMs: 30 }, { ...left, leftMs: 40 }])
})

test('one opened with no connection waits for it, and is timed by the one it came on', () => {
  const { openings, channels, timings, connect, follow, pass } = begin()
  channels.show(4)
  follow(4)
  pass(2_000)
  const first = connect()
  first.bytes = 9_000
  pass(1_000)
  channels.carryOver(null)
  pass(500)
  const second = connect()
  pass(100)
  second.bytes = 5_000
  second.subscriber(CHAT).snapshot({})
  openings.drawn(4)
  expect(timings).toEqual([
    { connected: false, had: false, askedMs: 3_500, firstMs: 3_600, wholeMs: 3_600, drawnMs: 3_600, bytes: 5_000, ...WIFI }
  ])
})

test('a chat that was here already says so, and coming back to it from a sheet opens nothing', () => {
  const { openings, channels, timings, connect, follow, pass } = begin()
  const link = connect()
  const beside = follow(5)
  const leave = channels.show(5)
  link.subscriber(CHAT).snapshot({})
  openings.drawn(5)
  leave()
  channels.show(5)
  expect(openings.waits).toBe(false)
  // Its page went, and it is opened anew with what was kept of it.
  channels.show(6)
  beside.unsubscribe()
  channels.show(5)
  pass(20)
  openings.drawn(5)
  const was = { connected: true, had: true, drawnMs: 20, ...WIFI }
  expect(timings).toEqual([
    { connected: true, had: false, askedMs: 0, firstMs: 0, wholeMs: 0, drawnMs: 0, bytes: 0, ...WIFI },
    { connected: true, had: false, leftMs: 0, ...WIFI },
    was
  ])
  // One the page beside had.
  follow(7)
  link.followed.at(-1)?.subscriber.snapshot({})
  channels.show(7)
  pass(20)
  openings.drawn(7)
  expect(timings.at(-1)).toEqual(was)
})

test('what is no chat is not timed, and one the host refuses was not here', () => {
  const { openings, channels, timings, connect, follow } = begin()
  const link = connect()
  channels.show(4)
  openings.none(4)
  expect(timings).toEqual([null])
  channels.show(5)
  follow(5)
  link.followed.at(-1)?.subscriber.ended('There is no session 5.')
  openings.drawn(5)
  expect(timings.at(-1)).toMatchObject({ had: false, drawnMs: 0 })
})
