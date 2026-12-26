import { describe, expect, it } from 'vitest'
import { FakeConnection } from '../../../test/host-connection'
import { createTerminalStreams, type TerminalChannel } from './streams'

function world(connection: FakeConnection | null = new FakeConnection()) {
  const delivered: Array<{ channel: TerminalChannel; id: number; data: string }> = []
  const closed: Array<{ channel: TerminalChannel; id: number; reason: string | null }> = []
  const streams = createTerminalStreams({
    connection: () => connection?.asConnection() ?? null,
    deliver: (channel, id, data) => delivered.push({ channel, id, data }),
    closed: (channel, id, reason) => closed.push({ channel, id, reason }),
    log: () => undefined
  })
  const text = (id: number): string =>
    delivered
      .filter((chunk) => chunk.id === id)
      .map((chunk) => chunk.data)
      .join('')
  return { connection: connection ?? new FakeConnection(), streams, delivered, closed, text }
}

describe('terminal streams to the local host', () => {
  it('decodes a character split across chunks once, whole', () => {
    const w = world()
    w.streams.open('session:data', 1)
    const [stream] = w.connection.streamsFor('session:data', 1)
    const bytes = new TextEncoder().encode('a€😀b')
    // Split inside the euro sign and inside the emoji.
    for (const part of [bytes.slice(0, 2), bytes.slice(2, 3), bytes.slice(3, 6), bytes.slice(6)]) stream?.send(part)

    expect(w.text(1)).toBe('a€😀b')
    expect(w.delivered.every((chunk) => !chunk.data.includes('�'))).toBe(true)
  })

  it('carries input to the host as bytes, in order', () => {
    const w = world()
    w.streams.open('pterm:data', 4)
    for (const key of ['l', 's', ' ', 'é', '\r']) w.streams.write('pterm:data', 4, key)

    expect(w.connection.streamsFor('pterm:data', 4)[0]?.text()).toBe('ls é\r')
  })

  it('opens every stream again when the window reloads, and the old one says nothing more', () => {
    const w = world()
    w.streams.open('session:data', 1)
    w.streams.open('pterm:data', 2)
    const [oldSession] = w.connection.streamsFor('session:data', 1)
    oldSession?.send('before\r\n')

    w.streams.suspend()
    expect(oldSession?.closed).toBe(true)
    // Bytes already in flight on the old stream reach nobody.
    oldSession?.send('late\r\n')
    w.streams.write('session:data', 1, 'dropped')

    w.streams.resume()
    const [, newSession] = w.connection.streamsFor('session:data', 1)
    const [, newTerminal] = w.connection.streamsFor('pterm:data', 2)
    expect(newSession).toBeDefined()
    expect(newTerminal).toBeDefined()
    newSession?.send('\x1b[H\x1b[2Jredrawn')

    expect(w.text(1)).toBe('before\r\n\x1b[H\x1b[2Jredrawn')
    expect(oldSession?.written).toEqual([])
  })

  it('opens nothing again for a terminal the host has ended', () => {
    const w = world()
    w.streams.open('session:data', 1)
    w.connection.streamsFor('session:data', 1)[0]?.end('Session 1 has exited.')

    expect(w.closed).toEqual([{ channel: 'session:data', id: 1, reason: 'Session 1 has exited.' }])
    w.streams.suspend()
    w.streams.resume()
    expect(w.connection.streamsFor('session:data', 1)).toHaveLength(1)
  })

  it('opens a stream only once for one terminal, and closes it when asked', () => {
    const w = world()
    w.streams.open('session:data', 1)
    w.streams.open('session:data', 1)
    w.streams.close('session:data', 1)

    expect(w.connection.streamsFor('session:data', 1)).toHaveLength(1)
    expect(w.connection.streamsFor('session:data', 1)[0]?.closed).toBe(true)
  })
})

describe('a terminal whose host says its size in order', () => {
  function following(minor = 23) {
    const connection = new FakeConnection(['terminal'], { major: 4, minor })
    const heard: string[] = []
    const asked: number[] = []
    const streams = createTerminalStreams({
      connection: () => connection.asConnection(),
      deliver: (_channel, _id, data) => heard.push(data),
      sized: (_channel, _id, { cols, rows, follow }) =>
        heard.push(`${String(cols)}x${String(rows)}${follow?.fresh === true ? ' fresh' : ''}${follow?.answers === true ? ' answers' : ''}`),
      grid: (_connection, _channel, id) => {
        asked.push(id)
        return Promise.resolve({ cols: 1, rows: 1 })
      },
      closed: () => undefined,
      log: () => undefined
    })
    streams.open('session:data', 1)
    return { heard, asked, stream: connection.streamsFor('session:data', 1)[0]! }
  }

  it('is told each size where it changes among the output, and answers nothing in a redraw', () => {
    const { heard, asked, stream } = following()
    expect(stream.params).toEqual({ id: 1, follow: {} })
    stream.state({ cols: 100, rows: 30, fill: { kind: 'whole', bytes: 6 } })
    stream.send('red')
    // The redraw ends inside a chunk that goes on with what the program wrote since.
    stream.send('rawlive')
    stream.state({ cols: 45, rows: 50 })
    stream.send('narrow')
    stream.state({ cols: 45, rows: 50, answers: false })
    expect(heard).toEqual(['100x30 fresh', 'red', 'raw', '100x30 answers', 'live', '45x50 answers', 'narrow', '45x50'])
    expect(asked).toEqual([])
  })

  it('begins a character anew with a redraw that cuts one short', () => {
    const { heard, stream } = following()
    stream.state({ cols: 100, rows: 30 })
    stream.send(new Uint8Array([0xe2, 0x82]))
    stream.state({ cols: 100, rows: 30, fill: { kind: 'whole', bytes: 2 } })
    stream.send('ok')
    expect(heard.join('|')).not.toContain('\ufffd')
  })

  it('is asked its size once by a host that says none', async () => {
    const { asked, stream } = following(22)
    expect(stream.params).toEqual({ id: 1 })
    expect(asked).toEqual([1])
    await Promise.resolve()
  })
})
