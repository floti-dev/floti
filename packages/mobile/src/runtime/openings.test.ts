import { expect, test } from 'vitest'
import type { OpeningTiming } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Channels } from './channels'
import { Openings } from './openings'
import { FakeClock, FakeLink, HOST } from './testkit'

const CHAT = 'session:conversation'

/** The chats of a phone that is connected, each followed as its page is there. */
function begin() {
  const clock = new FakeClock()
  const timings: (OpeningTiming | null)[] = []
  const openings = new Openings(clock, () => 'wifi', (timing) => timings.push(timing))
  const channels = new Channels(() => clock.now(), () => {}, openings)
  const connect = () => {
    const link = new FakeLink(HOST, null, { loggedIn: () => {}, closed: () => {} }, { sshHostKey: null, code: null })
    link.goes = { byRoute: true }
    channels.carryOver(link)
    channels.listing()
    channels.listed()
    return link
  }
  const follow = (session: number) => channels.follow(CHAT, { hostSessionId: session }, { event: () => {} })
  const pass = (ms: number) => clock.step(ms)
  /** When a message came that began to so long ago, and was here whole so long ago. */
  const ago = (first: number, whole: number, bytes: number) => ({ firstAt: clock.now() - first, wholeAt: clock.now() - whole, bytes })
  return { ago, openings, channels, timings, connect, follow, pass }
}

const WIFI = { way: 'direct', network: 'wifi' } as const

test('a chat is timed from the tap until it is drawn, its message by when the core had it', async () => {
  const { openings, channels, timings, connect, follow, pass, ago } = begin()
  const link = connect()
  openings.tapped(4)
  expect(openings.waits).toBe(true)
  await pass(50)
  channels.show(4)
  await pass(10)
  follow(4)
  await pass(400)
  link.subscriber(CHAT).snapshot({ tookMs: 12 }, ago(300, 100, 46_000))
  // What comes again is no second answer.
  link.subscriber(CHAT).snapshot({ tookMs: 99 }, ago(0, 0, 9))
  await pass(80)
  openings.drawn(4)
  openings.drawn(4)
  expect(timings).toEqual([
    { connected: true, had: false, askedMs: 60, firstMs: 160, wholeMs: 360, drawnMs: 540, hostMs: 12, bytes: 46_000, ...WIFI }
  ])
  expect(openings.waits).toBe(false)
})

test('one that is left says so with the steps it got to', async () => {
  const { openings, channels, timings, connect, follow, pass } = begin()
  connect()
  const leave = channels.show(4)
  follow(4)
  await pass(700)
  leave()
  openings.drawn(4)
  channels.show(5)
  await pass(30)
  openings.left(5)
  channels.show(6)
  await pass(40)
  openings.away()
  const left = { connected: true, had: false, ...WIFI }
  expect(timings).toEqual([{ ...left, askedMs: 0, leftMs: 700 }, { ...left, leftMs: 30 }, { ...left, leftMs: 40 }])
})

test('one opened with no connection waits for it, and is timed by the one it came on', async () => {
  const { openings, channels, timings, connect, follow, pass, ago } = begin()
  channels.show(4)
  follow(4)
  await pass(2_000)
  connect()
  await pass(1_000)
  channels.carryOver(null)
  await pass(500)
  const second = connect()
  await pass(100)
  second.subscriber(CHAT).snapshot({}, ago(30, 0, 5_000))
  openings.drawn(4)
  expect(timings).toEqual([
    { connected: false, had: false, askedMs: 3_500, firstMs: 3_570, wholeMs: 3_600, drawnMs: 3_600, bytes: 5_000, ...WIFI }
  ])
})

test('an answer that came stays the opening’s when the connection ends before it is drawn', async () => {
  const { openings, channels, timings, connect, follow, pass, ago } = begin()
  const first = connect()
  channels.show(4)
  follow(4)
  await pass(200)
  first.subscriber(CHAT).snapshot({ tookMs: 12 }, ago(50, 0, 46_000))
  channels.carryOver(null)
  await pass(300)
  const second = connect()
  await pass(100)
  second.subscriber(CHAT).snapshot({ tookMs: 99 }, ago(0, 0, 9))
  openings.drawn(4)
  expect(timings).toEqual([
    { connected: true, had: false, askedMs: 0, firstMs: 150, wholeMs: 200, drawnMs: 600, hostMs: 12, bytes: 46_000, ...WIFI }
  ])
})

test('a tap whose page does not come within 5 s holds nothing up, and is not what a later opening counts from', async () => {
  const { openings, channels, timings, connect, pass } = begin()
  connect()
  openings.tapped(4)
  await pass(4_999)
  expect(openings.waits).toBe(true)
  await pass(1)
  expect(openings.waits).toBe(false)
  // What waited for it is to look again.
  expect(timings).toEqual([null])
  await pass(60_000)
  channels.show(4)
  await pass(20)
  openings.drawn(4)
  expect(timings.at(-1)).toMatchObject({ drawnMs: 20 })
})

test('a chat that was here already says so, and coming back to it from a sheet opens nothing', async () => {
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
  await pass(20)
  openings.drawn(5)
  const was = { connected: true, had: true, drawnMs: 20, ...WIFI }
  expect(timings).toEqual([
    // The core did not say when it came.
    { connected: true, had: false, askedMs: 0, drawnMs: 0, ...WIFI },
    { connected: true, had: false, leftMs: 0, ...WIFI },
    was
  ])
  // One the page beside had.
  follow(7)
  link.followed.at(-1)?.subscriber.snapshot({})
  channels.show(7)
  await pass(20)
  openings.drawn(7)
  expect(timings.at(-1)).toEqual(was)
})

test('what is no chat is not timed, and one the host refuses was not here', async () => {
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
