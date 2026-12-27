import { describe, expect, it, vi } from 'vitest'
import { FakeClock, settle } from '../../runtime/testkit'
import { type HostRuntime, RequestFailed, type TerminalListener } from '../../runtime/types'
import { DRAINS_MS, FOLLOWED_BESIDE, forgetTerminal, leaveTerminals, LiveTerminal, returnToTerminals, terminalOf } from './live'
import type { Grid } from './size'

const PHONE = { cols: 50, rows: 40 }
const ENTER = [13]

/** A session of 100 by 30 on a host that is there, whose requests are answered at once. */
function open() {
  const clock = new FakeClock()
  const streams: { listener: TerminalListener; written: number[]; closed: boolean }[] = []
  /** What the host was asked, and what opened and closed, in order. */
  const told: string[] = []
  const modes = { applicationArrows: false, bracketedPaste: true, wheel: 'sgr' as const }
  const core = { isHeld: vi.fn(() => true), modes: () => modes }
  const session = {
    size: { cols: 100, rows: 30 } as Grid,
    refuses: null as Error | null,
    /** Whether a stream fills the terminal as soon as it is opened. */
    fills: true,
    /** What a closed stream still has to send. */
    drains: Promise.resolve(),
    /** Gives it another size, which its open stream says. */
    resize: (size: Grid) => {
      session.size = size
      const last = streams.at(-1)
      if (last && !last.closed) last.listener.sized(size)
    }
  }
  /** While it is there, sizes are asked for and not answered. */
  let holding: Promise<void> | null = null
  let connection: object | null = {}
  /** It is there, and is being asked whether it still answers. */
  let unsure = false
  const listeners = new Set<() => void>()
  const changed = () => {
    for (const each of listeners) each()
  }
  const host = {
    state: {
      get: () => (connection && !unsure ? { state: 'online', welcome: connection } : { state: 'connecting' }),
      subscribe: (listener: () => void) => {
        listeners.add(listener)
        return () => listeners.delete(listener)
      }
    },
    request: async (channel: string, payload: Grid) => {
      told.push(channel)
      if (holding) await holding
      if (session.refuses) throw session.refuses
      session.resize(channel === 'session:takeSize' ? { cols: payload.cols, rows: payload.rows } : { cols: 100, rows: 30 })
      return null
    },
    openTerminal: (_terminal: unknown, _channel: string, _params: unknown, listener: TerminalListener) => {
      const stream = { listener, written: [] as number[], closed: false }
      streams.push(stream)
      told.push('open')
      if (streams.length > 50) throw new Error('it opens without end')
      if (connection) {
        listener.opened()
        if (session.fills) listener.ready()
      }
      return {
        write: (bytes: Uint8Array) => {
          stream.written.push(...bytes)
          return connection !== null
        },
        close: () => {
          stream.closed = true
          told.push('close')
        },
        closed: () => session.drains
      }
    }
  } as unknown as Pick<HostRuntime, 'request' | 'openTerminal' | 'state'>
  const terminal = new LiveTerminal(host, { kind: 'session', id: 7 }, clock, core)
  const stream = () => {
    const last = streams.at(-1)
    if (!last) throw new Error('no stream was opened')
    return last
  }
  return {
    clock,
    core,
    modes,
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
      changed()
    },
    /** The connection is asked whether it still answers, or has. */
    doubt: (now: boolean) => {
      unsure = now
      changed()
    },
    connect: () => {
      connection = {}
      changed()
      const last = stream()
      if (last.closed) return
      last.listener.opened()
      last.listener.ready()
    }
  }
}

/** One that is looked at, laid out for the phone, and has a screen. */
async function shown() {
  const all = open()
  all.terminal.look(true)
  all.terminal.roomFor(PHONE)
  await settle()
  all.stream().listener.sized(all.session.size)
  all.stream().listener.shown()
  all.told.length = 0
  return all
}

describe('a session’s terminal', () => {
  it('has the phone’s size before it is read, and gives it back when it is left', async () => {
    const { session, terminal, told } = open()
    terminal.look(true)
    expect(told).toEqual([])
    terminal.roomFor(PHONE)
    await settle()
    expect(told).toEqual(['session:takeSize', 'open'])
    expect(terminal.fits.get()).toBe(true)
    terminal.roomFor({ cols: 40, rows: 40 })
    await settle()
    expect(told.splice(0)).toEqual(['session:takeSize', 'open', 'session:takeSize'])
    expect(session.size).toEqual({ cols: 40, rows: 40 })
    terminal.look(false)
    await settle()
    // It is followed on.
    expect(told.splice(0)).toEqual(['session:giveSize'])
    expect(session.size).toEqual({ cols: 100, rows: 30 })
    terminal.look(true)
    await settle()
    expect(told).toEqual(['session:takeSize'])
  })

  it('takes the first key at once', async () => {
    const { stream, terminal, told } = await shown()
    terminal.type({ key: 'enter' })
    expect(stream().written).toEqual(ENTER)
    expect(told).toEqual([])
  })

  it('gives the size back by a new stream once it was typed in', async () => {
    const { terminal, told } = await shown()
    terminal.type({ key: 'enter' })
    terminal.look(false)
    await settle()
    // The host leaves the size to whoever typed last while that one is there.
    expect(told).toEqual(['close', 'session:giveSize', 'open'])
  })

  it('scrolls a full-screen program without taking the size of whoever types', async () => {
    const { session, stream, terminal, told } = await shown()
    terminal.wheel({ steps: 1, col: 5, row: 7 })
    expect(new TextDecoder().decode(new Uint8Array(stream().written))).toBe('\x1b[<64;5;7M')
    session.resize({ cols: 140, rows: 50 })
    terminal.wheel({ steps: -1, col: 5, row: 7 })
    await settle()
    expect(new TextDecoder().decode(new Uint8Array(stream().written))).toBe('\x1b[<64;5;7M\x1b[<65;5;7M')
    expect(told).toEqual([])
    terminal.type({ key: 'enter' })
    expect(told).toEqual(['session:takeSize'])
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

  it('keeps the place of a paste that is still read from the clipboard, on the connection it was asked on', async () => {
    const { connect, disconnect, stream, streams, terminal } = await shown()
    const text = () => new TextDecoder().decode(new Uint8Array(streams.flatMap(({ written }) => written)))
    const [first, second] = [Promise.withResolvers<string>(), Promise.withResolvers<string>()]
    terminal.paste(first.promise)
    terminal.type({ key: 'enter' })
    await settle()
    expect(stream().written).toEqual([])
    first.resolve('one')
    await settle()
    expect(text()).toBe('\x1b[200~one\x1b[201~\r')
    // One that cannot be read holds nothing back.
    terminal.typeLater(Promise.reject(new Error('gone')))
    terminal.type({ text: 'x' })
    await settle()
    expect(text()).toBe('\x1b[200~one\x1b[201~\rx')
    terminal.paste(second.promise)
    disconnect()
    connect()
    second.resolve('two')
    await settle()
    expect(text()).toBe('\x1b[200~one\x1b[201~\rx')
  })

  it('types nothing before it is known how the program takes it', async () => {
    const { modes, session, stream, terminal } = open()
    session.fills = false
    modes.bracketedPaste = false
    terminal.look(true)
    terminal.roomFor(PHONE)
    await settle()
    terminal.paste('a\nb')
    terminal.type({ key: 'up' })
    await settle()
    expect(stream().written).toEqual([])
    Object.assign(modes, { bracketedPaste: true, applicationArrows: true })
    stream().listener.ready()
    expect(new TextDecoder().decode(new Uint8Array(stream().written))).toBe('\x1b[200~a\rb\x1b[201~\x1bOA')
  })

  it('sends all that was typed before the size is given back, but waits for no program that reads none', async () => {
    const { clock, session, terminal, told } = await shown()
    const sent = Promise.withResolvers<void>()
    session.drains = sent.promise
    terminal.paste('long')
    terminal.look(false)
    terminal.look(true)
    await settle()
    expect(told).toEqual(['close'])
    sent.resolve()
    await settle()
    expect(told.splice(0)).toEqual(['close', 'session:giveSize', 'session:takeSize', 'open'])
    session.drains = new Promise(() => {})
    terminal.type({ key: 'enter' })
    await settle()
    terminal.look(false)
    await clock.step(DRAINS_MS)
    expect(told).toEqual(['close', 'session:giveSize', 'open'])
  })

  it('gives back the size it asked for, with another computer’s over it', async () => {
    const { session, terminal, told } = await shown()
    session.resize({ cols: 140, rows: 50 })
    expect(terminal.fits.get()).toBe(false)
    session.resize(PHONE)
    expect(terminal.fits.get()).toBe(true)
    session.resize({ cols: 140, rows: 50 })
    terminal.look(false)
    await settle()
    expect(told).toEqual(['session:giveSize'])
  })

  it('gives the size back, and takes it, on a connection that is asked whether it still answers', async () => {
    const { doubt, terminal, told } = await shown()
    doubt(true)
    terminal.look(false)
    await settle()
    expect(told.splice(0)).toEqual(['session:giveSize'])
    leaveTerminals()
    terminal.look(true)
    await settle()
    expect(told.splice(0)).toEqual(['close', 'open'])
    doubt(false)
    await settle()
    expect(told).toEqual(['session:takeSize'])
  })

  it('types at the session’s size on a host that cannot change it', async () => {
    const { session, stream, terminal } = open()
    session.refuses = new RequestFailed('refused', 'unknownChannel', 'no such channel')
    terminal.look(true)
    terminal.roomFor(PHONE)
    await settle()
    terminal.type({ key: 'enter' })
    expect(terminal.fits.get()).toBe(false)
    expect(stream().written).toEqual(ENTER)
  })

  it('leaves the size to whoever types at the computer, until it is typed in here', async () => {
    const { hold, session, streams, terminal, told } = await shown()
    const answer = hold()
    terminal.roomFor({ cols: 40, rows: 40 })
    // On its way from before the phone asked.
    session.resize(PHONE)
    answer()
    await settle()
    expect(terminal.fits.get()).toBe(true)
    session.resize({ cols: 140, rows: 50 })
    expect(terminal.fits.get()).toBe(false)
    terminal.type({ key: 'enter' })
    await settle()
    expect(terminal.fits.get()).toBe(true)
    expect(told).toEqual(['session:takeSize', 'session:takeSize'])
    expect(streams.map(({ written }) => written)).toEqual([ENTER])
  })

  it('follows nothing in the background, and goes on where it was', async () => {
    const { clock, streams, terminal, told } = await shown()
    const left = clock.now()
    leaveTerminals()
    await settle()
    expect(told).toEqual(['close', 'session:giveSize'])
    expect(terminal.held.get()).toEqual({ until: left })
    returnToTerminals()
    await settle()
    expect(streams).toHaveLength(2)
    expect(told.slice(2)).toEqual(['session:takeSize', 'open'])
    terminal.look(false)
    leaveTerminals()
  })

  it('follows the last few that were looked at, and those before again once they are', async () => {
    const all = Array.from({ length: FOLLOWED_BESIDE + 1 }, open)
    for (const { terminal } of all) {
      terminal.look(true)
      terminal.roomFor(PHONE)
      await settle()
      terminal.look(false)
      await settle()
    }
    expect(all.map(({ stream }) => stream().closed)).toEqual([true, ...Array<boolean>(FOLLOWED_BESIDE).fill(false)])
    all[0]?.terminal.look(true)
    await settle()
    expect(all.map(({ stream }) => stream().closed)).not.toContain(true)
    all[0]?.terminal.look(false)
    leaveTerminals()
  })

  it('takes the size on the next connection before it reads, and waits there until it is looked at', async () => {
    const { connect, disconnect, streams, terminal, told } = await shown()
    disconnect()
    connect()
    await settle()
    expect(told).toEqual(['close', 'session:takeSize', 'open'])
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

  it('comes back at the size it had, whatever took room while it was away', async () => {
    const { connect, disconnect, session, terminal, told } = await shown()
    disconnect()
    terminal.roomFor({ ...PHONE, rows: PHONE.rows - 4 })
    connect()
    terminal.roomFor(PHONE)
    await settle()
    expect(told).toEqual(['close', 'session:takeSize', 'open'])
    expect(session.size).toEqual(PHONE)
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
    terminal.roomFor({ cols: 40, rows: 40 })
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
    await settle()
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

it('is one for each kind and number until it is forgotten', () => {
  const { clock, core } = open()
  const host = { state: { get: () => ({ state: 'connecting' }), subscribe: () => () => {} } } as unknown as HostRuntime
  const of = (kind: 'session' | 'plain') => terminalOf(host, { kind, id: 3 }, clock, core)
  const plain = of('plain')
  expect(of('plain')).toBe(plain)
  expect(of('session')).not.toBe(plain)
  forgetTerminal(host, { kind: 'plain', id: 3 })
  expect(of('plain')).not.toBe(plain)
})
