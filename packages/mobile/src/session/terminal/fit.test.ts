import { describe, expect, it } from 'vitest'
import { FakeClock, settle } from '../../runtime/testkit'
import { type HostRuntime, RequestFailed, type StreamListener } from '../../runtime/types'
import { bytesOf } from './keys'
import type { ToPage } from './messages'
import { EDGE, gridFor, openScale } from './page/place.js'
import { Screen } from './screen'
import { type Grid, RESIZED_MS } from './size'

const DESKTOP = { cols: 160, rows: 45 }
const PHONE = { cols: 53, rows: 40 }

/** A host that sizes a session as the protocol says it does. */
class FakeHost {
  size: Grid = DESKTOP
  /** Everything asked of it that changes something, in order. */
  readonly did: string[] = []
  readonly streams: { watch: boolean; listener: StreamListener; closed: boolean }[] = []
  online = true
  serves = true
  connection = {}
  /** Set to hold the next answer to a request for a size, until it is called. */
  held: (() => void) | null = null
  hold = false
  readonly state = { get: () => (this.online ? { state: 'online', welcome: this.connection } : { state: 'waiting' }) }

  async request(channel: string, payload: Grid): Promise<unknown> {
    if (!this.online) throw new RequestFailed('offline', null, 'away')
    if (channel === 'session:size') return this.size
    if (!this.serves) throw new RequestFailed('refused', 'unknownChannel', 'not served')
    if (channel === 'session:takeSize') {
      if (this.hold) {
        this.hold = false
        const { connection } = this
        await new Promise<void>((go) => (this.held = go))
        if (connection !== this.connection) throw new RequestFailed('offline', null, 'the connection ended')
      }
      this.size = { cols: payload.cols, rows: payload.rows }
      this.did.push(`take ${payload.cols}`)
    } else {
      this.size = DESKTOP
      this.did.push('give')
    }
    return null
  }

  openStream(_channel: string, params: { watch?: boolean }, listener: StreamListener) {
    const stream = { watch: params.watch === true, listener, closed: false }
    this.streams.push(stream)
    this.did.push(stream.watch ? 'watch' : 'attach')
    if (this.online) listener.opened()
    return {
      write: (bytes: Uint8Array) => {
        if (!this.online || stream.watch) return false
        this.did.push(`type ${new TextDecoder().decode(bytes)}`)
        return true
      },
      close: () => {
        stream.closed = true
      }
    }
  }

  /** The connection ends, and another begins, as fast as the runtime puts one in the other's place. */
  reconnect(): void {
    this.online = true
    this.connection = {}
    this.size = DESKTOP
    this.did.push('reconnected')
    for (const { closed, listener } of [...this.streams]) if (!closed) listener.opened()
  }

  takeDid(): string[] {
    return this.did.splice(0)
  }
}

async function open(change?: (host: FakeHost) => void) {
  const host = new FakeHost()
  change?.(host)
  const clock = new FakeClock()
  const posted: ToPage[] = []
  const screen: Screen = new Screen(host as unknown as HostRuntime, { kind: 'session', id: 7 }, clock, (message) => {
    posted.push(message)
    if (message.type === 'data') screen.drawn(message.id)
  })
  screen.open()
  screen.roomFor(PHONE)
  await settle()
  const write = async () => {
    void host.streams.at(-1)?.listener.data(new Uint8Array([65]))
    await settle()
  }
  const begun = () => posted.flatMap((message) => (message.type === 'begin' ? [message.cols] : []))
  return { host, clock, screen, write, begun }
}

const ONE = bytesOf('1', false)

describe('a session laid out for the phone', () => {
  it('has the desktop’s size until the user asks, then the phone’s, then the desktop’s again', async () => {
    const { host, screen, write, begun } = await open()
    await write()
    expect(host.takeDid()).toEqual(['watch'])
    screen.fit(true)
    await settle()
    await write()
    expect(host.takeDid()).toEqual(['take 53', 'watch'])
    screen.fit(false)
    await settle()
    await write()
    expect(host.takeDid()).toEqual(['give', 'watch'])
    expect(begun()).toEqual([160, 53, 160])
  })

  it('is asked for before its screen is opened, once the room is known', async () => {
    const { host, screen } = await open()
    screen.close()
    screen.fit(true)
    await settle()
    host.takeDid()
    screen.open()
    await settle()
    expect(host.takeDid()).toEqual(['take 53', 'watch'])
    screen.roomFor(PHONE)
    screen.roomFor({ cols: 90, rows: 20 })
    await settle()
    expect(host.takeDid()).toEqual(['take 90', 'watch'])
  })

  it('gets its size back when the user leaves, also while the host has not answered', async () => {
    const { host, screen } = await open()
    host.takeDid()
    screen.fit(true)
    screen.close()
    await settle()
    expect(host.takeDid()).toEqual(['take 53', 'give'])
    expect(host.size).toEqual(DESKTOP)
    // It was given back, and is not again.
    screen.close()
    await settle()
    expect(host.takeDid()).toEqual([])
    expect(screen.fits.get()).toBe(true)
  })

  it('is no longer once someone types at the computer', async () => {
    const { host, clock, screen, write, begun } = await open()
    screen.fit(true)
    await settle()
    await write()
    await clock.step(RESIZED_MS)
    expect(screen.fits.get()).toBe(true)
    host.takeDid()
    host.size = DESKTOP
    await write()
    await clock.step(RESIZED_MS)
    await settle()
    await write()
    expect(screen.fits.get()).toBe(false)
    expect(host.takeDid()).toEqual(['watch'])
    expect(begun().at(-1)).toBe(160)
  })

  it('is asked for again on another connection', async () => {
    const { host, screen } = await open()
    screen.fit(true)
    await settle()
    host.takeDid()
    host.reconnect()
    await settle()
    expect(host.takeDid()).toEqual(['reconnected', 'take 53', 'watch'])
  })

  it('is asked for on the connection that took the place of a dead one before it answered', async () => {
    const { host, screen } = await open()
    screen.close()
    screen.fit(true)
    await settle()
    host.takeDid()
    // The app comes back to the front on a connection that is dead.
    host.hold = true
    screen.open()
    screen.press(ONE)
    host.reconnect()
    host.held?.()
    await settle()
    expect(host.takeDid()).toEqual(['reconnected', 'take 53', 'attach', 'type 1'])
    expect(host.size).toEqual(PHONE)
  })

  it('is asked for once on a connection that gives no answer, and types nothing at another size', async () => {
    const { host, screen } = await open()
    const { request } = host
    host.request = (channel, payload) =>
      channel === 'session:takeSize'
        ? Promise.reject(new RequestFailed('offline', null, 'ending'))
        : request.call(host, channel, payload)
    host.takeDid()
    screen.press(ONE)
    await settle()
    expect(host.takeDid()).toEqual(['attach'])
    host.request = request
    screen.press(bytesOf('2', false))
    await settle()
    expect(host.takeDid()).toEqual(['take 53', 'attach', 'type 2'])
  })

  it('is given back while another page is over it, and is not asked for until it is come back to', async () => {
    const { host, screen } = await open()
    screen.fit(true)
    await settle()
    host.takeDid()
    // What a page over it does, as a child's opened from the strip.
    screen.close()
    await settle()
    host.reconnect()
    await settle()
    expect(host.takeDid()).toEqual(['give', 'reconnected'])
    expect(host.streams.every(({ closed }) => closed)).toBe(true)
    screen.open()
    await settle()
    expect(host.takeDid()).toEqual(['take 53', 'watch'])
  })

  it('stays the desktop’s on a host that cannot, which is asked once', async () => {
    const { host, screen } = await open((host) => (host.serves = false))
    screen.fit(true)
    await settle()
    expect([screen.fits.get(), screen.canFit.get()]).toEqual([false, false])
    screen.fit(true)
    expect(screen.fits.get()).toBe(false)
    expect(host.takeDid()).toEqual(['watch', 'watch'])
  })
})

describe('the keys under the terminal', () => {
  it('lay the session out for the phone first, and are typed once each in order', async () => {
    const { host, screen } = await open()
    host.takeDid()
    screen.press(ONE)
    screen.press(bytesOf('enter', false))
    await settle()
    screen.press(bytesOf('2', false))
    expect(host.takeDid()).toEqual(['take 53', 'attach', 'type 1', 'type \r', 'type 2'])
    expect(screen.fits.get()).toBe(true)
  })

  it('take the size again after someone typed at the computer', async () => {
    const { host, clock, screen, write } = await open()
    screen.press(ONE)
    await settle()
    host.size = DESKTOP
    await write()
    await clock.step(RESIZED_MS)
    await settle()
    host.takeDid()
    screen.press(ONE)
    await settle()
    expect(host.takeDid()).toEqual(['take 53', 'attach', 'type 1'])
  })

  it('are typed on a host that cannot lay it out', async () => {
    const { host, screen } = await open((host) => (host.serves = false))
    host.takeDid()
    screen.press(ONE)
    await settle()
    screen.press(ONE)
    expect(host.takeDid()).toEqual(['attach', 'type 1', 'type 1'])
  })

  it('are not kept for later when the host is away or the user has left', async () => {
    const { host, screen } = await open()
    host.takeDid()
    host.online = false
    screen.press(ONE)
    await settle()
    host.reconnect()
    await settle()
    expect(host.takeDid()).toEqual(['attach', 'reconnected', 'take 53', 'attach'])
    screen.fit(false)
    screen.press(ONE)
    screen.close()
    await settle()
    screen.press(ONE)
    screen.open()
    await settle()
    expect(host.takeDid().filter((did) => did.startsWith('type'))).toEqual([])
  })

  it('type what the program reads, arrows the way it asked for them', () => {
    const typed = (...args: Parameters<typeof bytesOf>) => new TextDecoder().decode(bytesOf(...args))
    expect([typed('3', false), typed('escape', false), typed('interrupt', true)]).toEqual(['3', '\x1b', '\x03'])
    expect([typed('up', false), typed('up', true), typed('backtab', true)]).toEqual(['\x1b[A', '\x1bOA', '\x1b[Z'])
  })
})

it('makes a screen that fits with nothing to drag', () => {
  const cell = { width: 7.5, height: 17 }
  for (const view of [
    { width: 411, height: 640 },
    { width: 360, height: 517 }
  ]) {
    const { cols, rows } = gridFor(view, cell)
    const screen = { width: cols * cell.width, height: rows * cell.height }
    const scale = openScale(view, screen)
    expect(scale).toBeGreaterThanOrEqual(1)
    expect(screen.width * scale).toBeLessThanOrEqual(view.width - 2 * EDGE + 0.01)
    expect(screen.height * scale).toBeLessThanOrEqual(view.height - 2 * EDGE)
    expect((cols + 1) * cell.width).toBeGreaterThan(view.width - 2 * EDGE)
  }
})
