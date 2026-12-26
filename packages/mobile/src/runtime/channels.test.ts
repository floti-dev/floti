import { expect, test } from 'vitest'
import { Channels } from './channels'
import { FakeLink, HOST } from './testkit'
import type { ChannelListener, EventChannel } from './types'

const link = () => new FakeLink(HOST, null, { loggedIn() {}, closed() {} }, { sshHostKey: null, code: null })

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
  channels.carryOver(first)
  first.subscriber('session:conversation').snapshot('one')
  channels.carryOver(null)
  first.subscriber('session:conversation').ended(null)
  channels.carryOver(second)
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
  channels.carryOver(link())
  expect(told).toEqual([])
  channels.carryOver(link())
  expect(told).toEqual(['missed'])
})

test('a refused channel is told once and not asked for again', () => {
  const channels = new Channels()
  const { told, heard } = listener()
  channels.follow('session:exit', null, heard)
  const [first, second] = [link(), link()]
  channels.carryOver(first)
  first.subscriber('session:exit').ended('not served')
  channels.carryOver(second)
  expect(told).toEqual([['refused', 'not served']])
  expect(second.followed).toEqual([])
})

test('unsubscribed, it is stopped, told nothing more and not begun again', () => {
  const channels = new Channels()
  const { told, heard } = listener()
  const following = channels.follow('session:exit', null, heard)
  const [first, second] = [link(), link()]
  channels.carryOver(first)
  following.unsubscribe()
  first.subscriber('session:exit').event('late')
  channels.carryOver(second)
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
  channels.carryOver(first)
  first.streams[0]?.reader.data(new Uint8Array([1]))
  expect(stream.write(new Uint8Array([7]))).toBe(true)
  channels.carryOver(null)
  first.streams[0]?.reader.ended({ by: 'connection' })
  expect(stream.write(new Uint8Array([8]))).toBe(false)
  channels.carryOver(second)
  first.streams[0]?.reader.data(new Uint8Array([9]))
  second.streams[0]?.reader.data(new Uint8Array([2]))
  second.streams[0]?.reader.ended({ by: 'host', reason: null })
  channels.carryOver(link())
  expect(first.streams[0]?.written).toEqual([7])
  expect(told).toEqual(['opened', [1], 'opened', [2], ['ended', null]])
})

test('one that ended writes nowhere, and holds nothing of the core’s', () => {
  const channels = new Channels()
  const listener = { opened: () => {}, shown: () => {}, wrote: () => {}, ended: () => {}, letGo: () => {} }
  const terminal = channels.readTerminal({ kind: 'session', id: 4 }, 'session:data', { id: 4 }, listener)
  const only = link()
  channels.carryOver(only)
  only.terminals[0]?.reader.ended({ by: 'host', reason: null })
  terminal.resize({ cols: 80, rows: 24 })
  expect(terminal.write(new Uint8Array([13]))).toBe(false)
  expect([only.terminals[0]?.sizes, only.terminals[0]?.written]).toEqual([[], []])
})

test('a terminal is read by the core on each connection, until it is let go', () => {
  const channels = new Channels()
  const told: unknown[] = []
  const terminal = channels.readTerminal({ kind: 'session', id: 4 }, 'session:data', { id: 4 }, {
    opened: () => told.push('opened'),
    shown: () => told.push('shown'),
    wrote: () => void told.push('wrote'),
    ended: (reason) => told.push(['ended', reason]),
    letGo: () => told.push('let go')
  })
  terminal.resize({ cols: 1, rows: 1 })
  const [first, second] = [link(), link()]
  channels.carryOver(first)
  terminal.resize({ cols: 80, rows: 24 })
  first.terminals[0]?.reader.shown()
  channels.carryOver(second)
  void first.terminals[0]?.reader.wrote()
  void second.terminals[0]?.reader.wrote()
  second.terminals[0]?.reader.letGo()
  channels.carryOver(link())
  expect(first.terminals[0]?.terminal).toEqual({ kind: 'session', id: 4 })
  expect(first.terminals[0]?.sizes).toEqual([{ cols: 80, rows: 24 }])
  expect(told).toEqual(['opened', 'shown', 'opened', 'wrote', 'let go'])
})
