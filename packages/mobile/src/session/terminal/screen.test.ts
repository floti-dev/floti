/// <reference types="node" />
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { FakeClock, settle } from '../../runtime/testkit'
import type { HostRuntime, StreamListener } from '../../runtime/types'
import { readFromPage, type ToPage } from './messages'
import { build, OUTPUT } from './page/build.mjs'
import { EDGE, endTop, openScale, wholeScale, within } from './page/place.js'
import { base64, Screen } from './screen'
import { RESIZED_MS } from './size'

function open(size: () => Promise<unknown> = async () => ({ cols: 100, rows: 30 }), refused = false) {
  const clock = new FakeClock()
  const streams: { params: unknown; listener: StreamListener; closed: boolean }[] = []
  const posted: ToPage[] = []
  const welcome = {}
  const host = {
    request: size,
    state: { get: () => ({ state: 'online', welcome }) },
    openStream: (_channel: string, params: unknown, listener: StreamListener) => {
      const stream = { params, listener, closed: false }
      streams.push(stream)
      listener.opened()
      if (refused) listener.ended('no such session')
      return { write: () => true, close: () => void (stream.closed = true) }
    }
  } as unknown as Pick<HostRuntime, 'request' | 'openStream' | 'state'>
  const screen = new Screen(host, { kind: 'session', id: 7 }, clock, (message) => posted.push(message))
  screen.open()
  const stream = () => {
    const last = streams.at(-1)
    if (!last) throw new Error('no stream was opened')
    return last
  }
  return { clock, streams, posted, screen, stream }
}

const bytes = (text: string) => new TextEncoder().encode(text)

describe('a session’s screen', () => {
  it('watches, and begins at the session’s size before its first bytes', async () => {
    const { posted, screen, stream } = open()
    void stream().listener.data(bytes('hi'))
    expect(screen.held.get()).toBeNull()
    await settle()
    expect(screen.held.get()).toEqual({ until: null })
    expect(stream().params).toEqual({ id: 7, watch: true })
    expect(posted).toEqual([
      { type: 'begin', cols: 100, rows: 30 },
      { type: 'data', id: 1, bytes: 'aGk=' }
    ])
  })

  it('begins at the desktop’s size when the host cannot say its own', async () => {
    const { posted, stream } = open(() => Promise.reject(new Error('no such channel')))
    void stream().listener.data(bytes(''))
    await settle()
    expect(posted.slice(0, 1)).toEqual([{ type: 'begin', cols: 120, rows: 32 }])
  })

  it('takes the next bytes once the page has drawn the last', async () => {
    const { screen, stream } = open()
    let settled = false
    void Promise.resolve(stream().listener.data(bytes('a'))).then(() => (settled = true))
    await settle()
    expect(settled).toBe(false)
    screen.drawn(1)
    await settle()
    expect(settled).toBe(true)
  })

  it('keeps its screen after a reconnect until the next one comes, and leaves nothing waiting', async () => {
    const { posted, stream } = open()
    const waiting = stream().listener.data(bytes('a'))
    await settle()
    stream().listener.opened()
    await waiting
    await settle()
    expect(posted.map(({ type }) => type)).toEqual(['begin', 'data'])
    void stream().listener.data(bytes('b'))
    await settle()
    expect(posted.map(({ type }) => type)).toEqual(['begin', 'data', 'begin', 'data'])
  })

  it('opens again at the new size when the session was resized', async () => {
    let cols = 100
    const { clock, streams, posted, stream } = open(async () => ({ cols, rows: 30 }))
    void stream().listener.data(bytes('a'))
    await settle()
    await clock.step(RESIZED_MS)
    expect(streams).toHaveLength(1)
    cols = 140
    void stream().listener.data(bytes('b'))
    await settle()
    await clock.step(RESIZED_MS)
    expect(streams.map(({ closed }) => closed)).toEqual([true, false])
    void stream().listener.data(bytes('c'))
    await settle()
    expect(posted.at(-2)).toEqual({ type: 'begin', cols: 140, rows: 30 })
  })

  it('closes its stream, draws nothing after and asks nothing more', async () => {
    const { clock, posted, screen, stream } = open()
    void stream().listener.data(bytes('a'))
    await settle()
    screen.close()
    void stream().listener.data(bytes('b'))
    await settle()
    expect(stream().closed).toBe(true)
    expect(posted).toHaveLength(2)
    expect(clock.waiting).toBe(0)
  })

  it('has no screen of a session that ended before it was looked at', async () => {
    const { posted, screen } = open(undefined, true)
    await settle()
    expect(screen.ended.get()).toBe(true)
    expect(screen.held.get()).toBeNull()
    expect(posted).toEqual([])
  })

  it('keeps the last screen of a session that ended, when it is left and looked at again', async () => {
    const { clock, posted, screen, stream } = open()
    // All of it before the size is known.
    void stream().listener.data(bytes('bye'))
    stream().listener.ended(null)
    await settle()
    expect(posted.map(({ type }) => type)).toEqual(['begin', 'data'])
    expect(screen.ended.get()).toBe(true)
    const left = clock.now()
    screen.close()
    await clock.step(5_000)
    screen.open()
    stream().listener.ended('no such session')
    await settle()
    expect(posted).toHaveLength(2)
    expect(screen.ended.get()).toBe(true)
    expect(screen.held.get()).toEqual({ until: left })
  })

  it('has none once the page that showed it went', async () => {
    const { screen, stream } = open()
    void stream().listener.data(bytes('a'))
    await settle()
    screen.lost()
    expect(screen.held.get()).toBeNull()
    expect(stream().closed).toBe(true)
  })
})

describe('the terminal’s page', () => {
  it('is the one its sources make', () => {
    expect(readFileSync(OUTPUT, 'utf8').replaceAll('\r\n', '\n')).toBe(build())
  })

  it('is believed only in the messages it has', () => {
    expect(readFromPage('{"type":"loaded","more":1}')).toEqual({ type: 'loaded' })
    expect(readFromPage('{"type":"drawn","id":3}')).toEqual({ type: 'drawn', id: 3 })
    expect(readFromPage('{"type":"room","cols":53,"rows":40}')).toEqual({ type: 'room', cols: 53, rows: 40 })
    const room = '{"type":"room","cols":53,"rows":0}'
    for (const other of ['', 'null', '[]', '{"type":"drawn","id":"3"}', '{"type":"open"}', room, '{"type":"arrows"}']) {
      expect(readFromPage(other), other).toBeNull()
    }
  })
})

describe('where the terminal is on the phone', () => {
  const view = { width: 411, height: 700 }
  const wide = { width: 900, height: 480 }

  it('opens with its text at its real size, and is never scaled down to fit', () => {
    expect(openScale(view, wide)).toBe(1)
    expect(wholeScale(view, wide)).toBeCloseTo(399 / 900)
    // One that is narrower than the phone grows into it.
    expect(openScale(view, { width: 350, height: 480 })).toBeCloseTo(399 / 350)
    expect(openScale(view, { width: 100, height: 480 })).toBe(1.5)
  })

  it('leaves no more than its edge empty wherever it is dragged', () => {
    expect(within(view, wide, 1, 50, 90)).toEqual({ x: EDGE, y: EDGE })
    expect(within(view, wide, 1, -2_000, -90)).toEqual({ x: 411 - 900 - EDGE, y: EDGE })
    expect(within(view, { width: 900, height: 1_000 }, 1, -100, -2_000)).toEqual({ x: -100, y: 700 - 1_000 - EDGE })
  })

  it('shows the last of what is written, and the top when all of it is in view', () => {
    expect(endTop(view, 900, 1)).toBe(700 - 900 - EDGE)
    expect(endTop(view, 900, 0.5)).toBe(EDGE)
  })
})

it('writes bytes as base64', () => {
  for (const text of ['', 'a', 'ab', 'abc', 'ÿ▲│']) {
    expect(base64(bytes(text))).toBe(Buffer.from(text).toString('base64'))
  }
})
