/// <reference types="node" />
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { FakeClock, settle } from '../../runtime/testkit'
import type { HostRuntime, StreamListener } from '../../runtime/types'
import { readFromPage, type ToPage } from './messages'
import { build, OUTPUT } from './page/build.mjs'
import { base64, RESIZED_MS, Screen } from './screen'

function open(size: () => Promise<unknown> = async () => ({ cols: 100, rows: 30 })) {
  const clock = new FakeClock()
  const streams: { params: unknown; listener: StreamListener; closed: boolean }[] = []
  const posted: ToPage[] = []
  const host = {
    request: size,
    openStream: (_channel: string, params: unknown, listener: StreamListener) => {
      const stream = { params, listener, closed: false }
      streams.push(stream)
      listener.opened()
      return { write: () => true, close: () => void (stream.closed = true) }
    }
  } as unknown as Pick<HostRuntime, 'request' | 'openStream'>
  const screen = new Screen(host, 7, clock, (message) => posted.push(message))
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
    expect(screen.begun.get()).toBe(false)
    await settle()
    expect(screen.begun.get()).toBe(true)
    expect(stream().params).toEqual({ id: 7, watch: true })
    expect(posted).toEqual([
      { type: 'begin', cols: 100, rows: 30 },
      { type: 'data', id: 1, bytes: 'aGk=' }
    ])
  })

  it('begins at the desktop’s size when the host cannot say its own', async () => {
    const { posted } = open(() => Promise.reject(new Error('no such session')))
    await settle()
    expect(posted).toEqual([{ type: 'begin', cols: 120, rows: 32 }])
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

  it('begins again after a reconnect, and leaves nothing waiting', async () => {
    const { posted, stream } = open()
    const waiting = stream().listener.data(bytes('a'))
    await settle()
    stream().listener.opened()
    await waiting
    await settle()
    expect(posted.map(({ type }) => type)).toEqual(['begin', 'data', 'begin'])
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
    expect(posted.at(-1)).toEqual({ type: 'begin', cols: 140, rows: 30 })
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

  it('says the host ended it', () => {
    const { screen, stream } = open()
    stream().listener.ended(null)
    expect(screen.ended.get()).toBe(true)
  })
})

describe('the terminal’s page', () => {
  it('is the one its sources make', () => {
    expect(readFileSync(OUTPUT, 'utf8').replaceAll('\r\n', '\n')).toBe(build())
  })

  it('is believed only in the messages it has', () => {
    expect(readFromPage('{"type":"loaded","more":1}')).toEqual({ type: 'loaded' })
    expect(readFromPage('{"type":"drawn","id":3}')).toEqual({ type: 'drawn', id: 3 })
    expect(readFromPage('{"type":"zoomed","on":true}')).toEqual({ type: 'zoomed', on: true })
    for (const other of ['', 'null', '[]', '{"type":"drawn","id":"3"}', '{"type":"open"}', '{"type":"zoomed"}']) {
      expect(readFromPage(other), other).toBeNull()
    }
  })
})

it('writes bytes as base64', () => {
  for (const text of ['', 'a', 'ab', 'abc', 'ÿ▲│']) {
    expect(base64(bytes(text))).toBe(Buffer.from(text).toString('base64'))
  }
})
