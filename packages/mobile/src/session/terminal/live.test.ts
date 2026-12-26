import { describe, expect, it, vi } from 'vitest'
import { FakeClock, settle } from '../../runtime/testkit'
import { type HostRuntime, RequestFailed, type TerminalListener } from '../../runtime/types'
import { leaveTerminals, LiveTerminal, returnToTerminals } from './live'
import { type Grid, RESIZED_MS } from './size'

const PHONE = { cols: 50, rows: 40 }
const ENTER = [13]

/** A session of 100 by 30 on a host that is there, whose requests are answered at once. */
function open() {
  const clock = new FakeClock()
  const streams: { listener: TerminalListener; sizes: Grid[]; written: number[]; closed: boolean }[] = []
  /** What the host was asked, and what opened and closed, in order. */
  const told: string[] = []
  const core = { isHeld: vi.fn(() => true), modes: () => ({ applicationArrows: false, bracketedPaste: true }) }
  const session = { size: { cols: 100, rows: 30 } as Grid, refuses: null as Error | null }
  /** While it is there, sizes are asked for and not answered. */
  let holding: Promise<void> | null = null
  let connection: object | null = {}
  const host = {
    state: { get: () => (connection ? { state: 'online', welcome: connection } : { state: 'offline' }) },
    request: async (channel: string, payload: Grid) => {
      if (channel === 'session:size') return session.size
      told.push(channel)
      if (holding) await holding
      if (session.refuses) throw session.refuses
      session.size = channel === 'session:takeSize' ? { cols: payload.cols, rows: payload.rows } : { cols: 100, rows: 30 }
      return null
    },
    openTerminal: (_terminal: unknown, _channel: string, _params: unknown, listener: TerminalListener) => {
      const stream = { listener, sizes: [] as Grid[], written: [] as number[], closed: false }
      streams.push(stream)
      told.push('open')
      if (connection) listener.opened()
      return {
        write: (bytes: Uint8Array) => {
          stream.written.push(...bytes)
          return connection !== null
        },
        resize: (size: Grid) => void stream.sizes.push(size),
        close: () => {
          stream.closed = true
          told.push('close')
        }
      }
    }
  } as unknown as Pick<HostRuntime, 'request' | 'openTerminal' | 'state'>
  const terminal = new LiveTerminal(host, 7, clock, core)
  const stream = () => {
    const last = streams.at(-1)
    if (!last) throw new Error('no stream was opened')
    return last
  }
  return {
    clock,
    core,
    session,
    streams,
    stream,
    terminal,
    told,
    /** Leaves what is asked from here on without an answer, until what it answers is called. */
    hold: () => {
      const { promise, resolve } = Promise.withResolvers<void>()
      holding = promise
      return () => {
        holding = null
        resolve()
      }
    },
    disconnect: () => {
      connection = null
    },
    connect: () => {
      connection = {}
      if (!stream().closed) stream().listener.opened()
    }
  }
}

/** One that is looked at and has a screen. */
async function shown() {
  const all = open()
  all.terminal.look(true)
  await settle()
  all.stream().listener.shown()
  all.terminal.roomFor(PHONE)
  return all
}

describe('a session’s terminal', () => {
  it('is read at the session’s own size, and stays followed when it is left', async () => {
    const { streams, stream, terminal, told } = await shown()
    expect(stream().sizes).toEqual([{ cols: 100, rows: 30 }])
    expect(terminal.held.get()).toEqual({ until: null })
    terminal.look(false)
    terminal.look(true)
    await settle()
    expect(streams).toHaveLength(1)
    expect(told).toEqual(['open'])
  })

  it('takes the first key without opening again, once the session has the phone’s size', async () => {
    const { session, streams, stream, terminal, told } = await shown()
    terminal.type({ key: 'enter' })
    expect(stream().sizes.at(-1)).toEqual(PHONE)
    expect(stream().written).toEqual([])
    await settle()
    expect(session.size).toEqual(PHONE)
    expect(terminal.fits.get()).toBe(true)
    terminal.type({ key: 'enter' })
    expect(stream().written).toEqual([...ENTER, ...ENTER])
    expect(streams).toHaveLength(1)
    expect(told).toEqual(['open', 'session:takeSize'])
  })

  it('types keys, words and what is pasted in the order they came', async () => {
    const { stream, terminal } = await shown()
    terminal.type({ text: 'é' })
    terminal.type({ key: 'left', times: 2 })
    terminal.paste('a\nb')
    terminal.paste('')
    await settle()
    expect(new TextDecoder().decode(new Uint8Array(stream().written))).toBe('é\x1b[D\x1b[D\x1b[200~a\rb\x1b[201~')
  })

  it('gives the size back when it is left, and is there again behind its last screen', async () => {
    const { stream, streams, terminal, told } = await shown()
    terminal.type({ key: 'enter' })
    await settle()
    terminal.look(false)
    await settle()
    expect(told.slice(2)).toEqual(['close', 'session:giveSize', 'open'])
    expect(streams[0]?.closed).toBe(true)
    expect(stream().sizes).toEqual([{ cols: 100, rows: 30 }])
    expect(terminal.held.get()).not.toBeNull()
    // It was typed in from here last, so it is the phone's again.
    terminal.look(true)
    await settle()
    expect(told.slice(5)).toEqual(['session:takeSize'])
    expect(stream().sizes.at(-1)).toEqual(PHONE)
  })

  it('is laid out for the phone before it is read, when the user wants that', async () => {
    const { stream, terminal, told } = open()
    terminal.fit(true)
    terminal.look(true)
    expect(told).toEqual([])
    terminal.roomFor(PHONE)
    await settle()
    expect(told).toEqual(['session:takeSize', 'open'])
    expect(stream().sizes).toEqual([PHONE])
    terminal.roomFor({ cols: 40, rows: 40 })
    await settle()
    expect(told.slice(2)).toEqual(['session:takeSize'])
    expect(stream().sizes.at(-1)).toEqual({ cols: 40, rows: 40 })
  })

  it('types at the session’s size on a host that cannot change it', async () => {
    const { session, stream, terminal } = await shown()
    session.refuses = new RequestFailed('refused', 'unknownChannel', 'no such channel')
    terminal.type({ key: 'enter' })
    await settle()
    expect([terminal.canFit.get(), terminal.fits.get()]).toEqual([false, false])
    expect(stream().written).toEqual(ENTER)
    expect(stream().sizes).toEqual([{ cols: 100, rows: 30 }])
  })

  it('begins again at the size it has once someone typed at the computer', async () => {
    const { clock, session, stream, streams, terminal } = await shown()
    terminal.type({ key: 'enter' })
    await settle()
    session.size = { cols: 140, rows: 50 }
    void stream().listener.wrote()
    await clock.step(RESIZED_MS)
    expect(terminal.fits.get()).toBe(false)
    expect(streams.map(({ closed }) => closed)).toEqual([true, false])
    expect(stream().sizes).toEqual([{ cols: 140, rows: 50 }])
  })

  it('asks for the size once for each time it was told of more', async () => {
    const { clock, stream, streams } = await shown()
    let settled = false
    void Promise.resolve(stream().listener.wrote()).then(() => (settled = true))
    await settle()
    expect(settled).toBe(false)
    await clock.step(RESIZED_MS)
    expect(settled).toBe(true)
    expect(streams).toHaveLength(1)
    expect(clock.waiting).toBe(0)
  })

  it('follows nothing in the background, and goes on where it was', async () => {
    const { clock, stream, streams, terminal, told } = await shown()
    terminal.type({ key: 'enter' })
    void stream().listener.wrote()
    await settle()
    const left = clock.now()
    leaveTerminals()
    await settle()
    expect(told.slice(2)).toEqual(['close', 'session:giveSize'])
    expect(terminal.held.get()).toEqual({ until: left })
    expect(clock.waiting).toBe(0)
    returnToTerminals()
    await settle()
    expect(streams).toHaveLength(2)
    expect(told.slice(4)).toEqual(['session:takeSize', 'open'])
    terminal.look(false)
    leaveTerminals()
  })

  it('takes the size on the next connection before it reads, and waits there until it is looked at', async () => {
    const { connect, disconnect, streams, terminal, told } = await shown()
    terminal.type({ key: 'enter' })
    await settle()
    disconnect()
    connect()
    await settle()
    expect(told.slice(2)).toEqual(['close', 'session:takeSize', 'open'])
    terminal.look(false)
    await settle()
    disconnect()
    connect()
    await settle()
    expect(streams.at(-1)?.closed).toBe(true)
    const before = streams.length
    terminal.look(true)
    await settle()
    expect(streams).toHaveLength(before + 1)
  })

  it('keeps no key for a connection that comes later', async () => {
    const { connect, disconnect, stream, terminal } = await shown()
    disconnect()
    terminal.type({ key: 'enter' })
    connect()
    await settle()
    expect(stream().written).toEqual([])
  })

  it('sends no key on another connection than it was pressed for', async () => {
    const { connect, disconnect, hold, streams, terminal } = await shown()
    const answer = hold()
    terminal.type({ key: 'enter' })
    disconnect()
    connect()
    terminal.type({ key: 'escape' })
    answer()
    await settle()
    expect(streams.flatMap(({ written }) => written)).toEqual([27])
  })

  it('has no screen once the core let go of it', async () => {
    const { core, stream, streams, terminal } = await shown()
    terminal.look(false)
    stream().listener.letGo()
    expect(terminal.held.get()).toBeNull()
    terminal.look(true)
    await settle()
    expect(streams).toHaveLength(2)
    stream().listener.shown()
    terminal.look(false)
    // Its stream was closed, so nobody said so.
    core.isHeld.mockReturnValue(false)
    terminal.look(true)
    expect(terminal.held.get()).toBeNull()
  })

  it('keeps the last screen of a session that ended', async () => {
    const { stream, streams, terminal } = await shown()
    stream().listener.ended(null)
    terminal.look(false)
    terminal.look(true)
    await settle()
    expect(terminal.ended.get()).toBe(true)
    expect(terminal.held.get()).not.toBeNull()
    terminal.type({ key: 'enter' })
    terminal.fit(true)
    await settle()
    expect(streams).toHaveLength(1)
    expect(stream().written).toEqual([])
    // It may have been started again meanwhile.
    leaveTerminals()
    returnToTerminals()
    await settle()
    expect(streams).toHaveLength(2)
    terminal.look(false)
    leaveTerminals()
  })
})
