import { expect, test } from 'vitest'
import { Channels } from './channels'
import { FakeLink, HOST } from './testkit'
import type { ChannelListener, EventChannel } from './types'

const link = () => new FakeLink(HOST, null, { loggedIn() {}, closed() {} }, { sshHostKey: null, code: null })

/** Moves `channels` to a link whose session list has come. */
function carryOver(channels: Channels, to: FakeLink): void {
  channels.carryOver(to)
  channels.listed()
}

function listener() {
  const told: unknown[] = []
  const heard: ChannelListener<EventChannel> = {
    snapshot: (state) => told.push(['snapshot', state]),
    event: (event) => told.push(['event', event]),
    missed: () => told.push('missed'),
    refused: (reason) => told.push(['refused', reason])
  }
  return { told, heard }
}

test('what is followed offline begins with a connection, and again with the next', () => {
  const channels = new Channels()
  const { told, heard } = listener()
  channels.follow('session:conversation', { hostSessionId: 4 }, heard)
  const [first, second] = [link(), link()]
  carryOver(channels, first)
  first.subscriber('session:conversation').snapshot('one')
  channels.carryOver(null)
  first.subscriber('session:conversation').ended(null)
  carryOver(channels, second)
  first.subscriber('session:conversation').event('late')
  second.subscriber('session:conversation').snapshot('two')
  expect(second.followed[0]?.key).toEqual({ hostSessionId: 4 })
  expect(told).toEqual([
    ['snapshot', 'one'],
    ['snapshot', 'two']
  ])
})

test('a channel without a state says it missed events after a reconnect', () => {
  const channels = new Channels()
  const { told, heard } = listener()
  channels.follow('session:exit', null, heard)
  carryOver(channels, link())
  expect(told).toEqual([])
  carryOver(channels, link())
  expect(told).toEqual(['missed'])
})

test('a refused channel is told once and not asked for again', () => {
  const channels = new Channels()
  const { told, heard } = listener()
  channels.follow('session:exit', null, heard)
  const [first, second] = [link(), link()]
  carryOver(channels, first)
  first.subscriber('session:exit').ended('not served')
  carryOver(channels, second)
  expect(told).toEqual([['refused', 'not served']])
  expect(second.followed).toEqual([])
})

test('unsubscribed, it is stopped, told nothing more and not begun again', () => {
  const channels = new Channels()
  const { told, heard } = listener()
  const following = channels.follow('session:exit', null, heard)
  const [first, second] = [link(), link()]
  carryOver(channels, first)
  following.unsubscribe()
  first.subscriber('session:exit').event('late')
  carryOver(channels, second)
  expect(first.followed[0]?.stopped).toBe(true)
  expect(second.followed).toEqual([])
  expect(told).toEqual([])
})

test('a stream opens again after a reconnect, before its first bytes', () => {
  const channels = new Channels()
  const told: unknown[] = []
  const stream = channels.read('session:data', { id: 4 }, {
    opened: () => told.push('opened'),
    data: (bytes) => void told.push([...bytes]),
    ended: (reason) => told.push(['ended', reason])
  })
  expect(stream.write(new Uint8Array([1]))).toBe(false)
  const [first, second] = [link(), link()]
  carryOver(channels, first)
  first.streams[0]?.reader.data(new Uint8Array([1]))
  expect(stream.write(new Uint8Array([7]))).toBe(true)
  channels.carryOver(null)
  first.streams[0]?.reader.ended({ by: 'connection' })
  expect(stream.write(new Uint8Array([8]))).toBe(false)
  carryOver(channels, second)
  first.streams[0]?.reader.data(new Uint8Array([9]))
  second.streams[0]?.reader.data(new Uint8Array([2]))
  second.streams[0]?.reader.ended({ by: 'host', reason: null })
  carryOver(channels, link())
  expect(first.streams[0]?.written).toEqual([7])
  expect(told).toEqual(['opened', [1], 'opened', [2], ['ended', null]])
})

test('one that ended writes nowhere, and holds nothing of the core’s', () => {
  const channels = new Channels()
  const listener = { opened: () => {}, shown: () => {}, ready: () => {}, sized: () => {}, ended: () => {}, letGo: () => {} }
  const terminal = channels.readTerminal({ kind: 'session', id: 4 }, 'session:data', { id: 4 }, listener)
  const only = link()
  carryOver(channels, only)
  only.terminals[0]?.reader.ended({ by: 'host', reason: null })
  expect(terminal.write(new Uint8Array([13]))).toBe(false)
  expect(only.terminals[0]?.written).toEqual([])
})

test('a terminal is read by the core on each connection, until it is let go', () => {
  const channels = new Channels()
  const told: unknown[] = []
  channels.readTerminal({ kind: 'session', id: 4 }, 'session:data', { id: 4 }, {
    opened: () => told.push('opened'),
    shown: () => told.push('shown'),
    ready: () => told.push('ready'),
    sized: ({ cols }) => told.push(cols),
    ended: (reason) => told.push(['ended', reason]),
    letGo: () => told.push('let go')
  })
  const [first, second] = [link(), link()]
  carryOver(channels, first)
  first.terminals[0]?.reader.shown()
  carryOver(channels, second)
  first.terminals[0]?.reader.sized({ cols: 80, rows: 24 })
  second.terminals[0]?.reader.sized({ cols: 50, rows: 40 })
  second.terminals[0]?.reader.letGo()
  carryOver(channels, link())
  expect(first.terminals[0]?.terminal).toEqual({ kind: 'session', id: 4 })
  expect(told).toEqual(['opened', 'shown', 'opened', 50, 'let go'])
})

const CHAT = 'session:conversation'
const topics = ({ followed }: FakeLink) => followed.map(({ channel, key }) => (key ? `${channel} ${(key as { hostSessionId: number }).hostSessionId}` : channel))
const quiet: ChannelListener<EventChannel> = { event: () => {} }

test('a link carries the list first, then the page on show, those beside it, and last what no page shows', () => {
  const channels = new Channels()
  channels.follow('plugins:changed', null, quiet)
  for (const session of [3, 4, 5]) {
    channels.follow(CHAT, { hostSessionId: session }, quiet)
    channels.follow('session:tasks', { hostSessionId: session }, quiet)
  }
  channels.show(4)
  const only = link()
  channels.carryOver(only)
  channels.follow('session:activity', null, quiet, true)
  expect(topics(only)).toEqual(['session:activity'])
  channels.listed()
  const shown = ['session:activity', `${CHAT} 4`, 'session:tasks 4']
  expect(topics(only)).toEqual(shown)
  only.followed[1]?.subscriber.snapshot({})
  const beside = [...shown, `${CHAT} 3`, 'session:tasks 3', `${CHAT} 5`, 'session:tasks 5']
  expect(topics(only)).toEqual(beside)
  only.followed[3]?.subscriber.snapshot({})
  expect(topics(only)).toEqual(beside)
  only.followed[5]?.subscriber.ended('it cannot be read')
  expect(topics(only)).toEqual([...beside, 'plugins:changed'])
})

test('the chat on show goes beside the list, once, and nothing else before the list has come', () => {
  const channels = new Channels()
  for (const session of [3, 4]) {
    channels.follow(CHAT, { hostSessionId: session }, quiet)
    channels.follow('session:tasks', { hostSessionId: session }, quiet)
  }
  channels.read('pterm:data', { id: 1 }, { opened: () => {}, data: () => {}, ended: () => {} })
  channels.show(4)
  const only = link()
  channels.carryOver(only)
  expect(topics(only)).toEqual([])
  channels.listing()
  expect(topics(only)).toEqual([`${CHAT} 4`])
  only.followed[0]?.subscriber.snapshot({})
  expect(topics(only)).toEqual([`${CHAT} 4`])
  expect(only.streams).toEqual([])
  channels.listed()
  expect(topics(only)).toEqual([`${CHAT} 4`, 'session:tasks 4', `${CHAT} 3`, 'session:tasks 3'])
  expect(only.streams).toHaveLength(1)
})

test('a chat that was refused before the list came is told so once and not asked for again', () => {
  const channels = new Channels()
  const { told, heard } = listener()
  channels.follow(CHAT, { hostSessionId: 4 }, heard)
  channels.show(4)
  const only = link()
  channels.carryOver(only)
  channels.listing()
  only.subscriber(CHAT).ended('There is no session 4.')
  channels.listed()
  carryOver(channels, link())
  expect(topics(only)).toEqual([`${CHAT} 4`])
  expect(told).toEqual([['refused', 'There is no session 4.']])
})

test('a page on show that is no session’s has all it may use before the chats of the pages beside it', () => {
  const channels = new Channels()
  for (const session of [3, 5]) channels.follow(CHAT, { hostSessionId: session }, quiet)
  for (const channel of ['plugins:changed', 'pterm:list']) channels.follow(channel, null, quiet)
  const only = link()
  let before: string[] = []
  const reader = { opened: () => (before = topics(only)), data: () => {}, ended: () => {} }
  channels.read('pterm:data', { id: 1 }, reader)
  carryOver(channels, only)
  expect(before).toEqual(['plugins:changed', 'pterm:list'])
  expect(only.streams).toHaveLength(1)
  expect(topics(only)).toEqual(['plugins:changed', 'pterm:list', `${CHAT} 3`, `${CHAT} 5`])
})

test('a page that comes on show has its turn at once, and one that goes makes way', () => {
  const channels = new Channels()
  const only = link()
  carryOver(channels, only)
  const leave = channels.show(4)
  const following = channels.follow(CHAT, { hostSessionId: 4 }, quiet)
  channels.follow(CHAT, { hostSessionId: 5 }, quiet)
  channels.follow(CHAT, { hostSessionId: 6 }, quiet)
  expect(topics(only)).toEqual([`${CHAT} 4`])
  channels.show(5)
  // Who was on show before has no say any more.
  leave()
  expect(topics(only)).toEqual([`${CHAT} 4`, `${CHAT} 5`])
  only.followed[1]?.subscriber.snapshot({})
  expect(topics(only)).toEqual([`${CHAT} 4`, `${CHAT} 5`, `${CHAT} 6`])
  following.unsubscribe()
  expect(only.followed[0]?.stopped).toBe(true)
})

test('a chat says how long it took from the tap and what came meanwhile, the first time alone', () => {
  let now = 1_000
  const loads: unknown[] = []
  const channels = new Channels(() => now, (load) => loads.push(load))
  const [first, second] = [link(), link()]
  first.bytes = 30_000
  carryOver(channels, first)
  channels.show(4)
  channels.follow(CHAT, { hostSessionId: 4 }, quiet)
  channels.follow(CHAT, { hostSessionId: 5 }, quiet)
  now += 2_200
  first.bytes += 46_000
  first.followed[0]?.subscriber.snapshot({})
  first.followed[1]?.subscriber.snapshot({})
  carryOver(channels, second)
  second.followed[0]?.subscriber.snapshot({})
  expect(loads).toEqual([{ ms: 2_200, bytes: 46_000 }])
})
