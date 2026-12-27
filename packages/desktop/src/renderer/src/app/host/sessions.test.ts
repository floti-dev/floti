import { describe, expect, it, vi } from 'vitest'
import { FakeConnection, fakeReach, reconnectingReach, unusableReach } from '../../../../../test/fake-connection'
import { CLAUDE_CODE_BACKEND } from '../../../../shared/host/backend'
import { HostRefusedError, type HostConnection } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import {
  USED_EVERY_MS,
  type EventChannel,
  type EventPayload,
  type DesktopBridge,
  type RequestChannel,
  type RequestPayload,
  type RequestResult,
  type SendChannel,
  type SendPayload,
  type SessionConfirmRequest
} from '../../../../shared/ipc'
import type { HostAdapter } from './router'
import { HOST_UNUSABLE_FOR_ACTIONS } from './link'
import { createSessionsAdapters } from './sessions'

const UNREACHABLE = 'No local host answered on its socket.'

const ROW: P.SessionRecord = {
  id: 7,
  name: 'app',
  label: null,
  cwd: '/work dir/app',
  branch: 'main',
  projectPath: '/work dir/app',
  profileId: null,
  argv: ['claude', '-n', 'app'],
  conversationId: 'c0ffee00-0000-4000-8000-000000000001',
  backend: CLAUDE_CODE_BACKEND,
  status: 'running',
  startedAt: '2026-10-29T10:00:00.000Z',
  endedAt: null,
  durationMs: null,
  exitCode: null
}
const row = (overrides: Partial<P.SessionRecord> = {}): P.SessionRecord => ({ ...ROW, ...overrides })

/** Lets every promise already settled run its callbacks. */
async function settle(): Promise<void> {
  for (let i = 0; i < 20; i++) await Promise.resolve()
}

/** The preload's bridge as main would answer it: what the window sent, and events main pushes. */
function ownBridge() {
  const sent: Array<{ channel: string; payload: unknown }> = []
  const listeners = new Map<string, Set<(payload: unknown) => void>>()
  const own = {
    invoke: (channel: string) =>
      channel === 'windowSessions:lostLayout' ? Promise.resolve(null) : Promise.reject(new Error(`no ${channel}`)),
    send: (channel: string, payload: unknown) => {
      sent.push({ channel, payload })
    },
    on: (channel: string, listener: (payload: unknown) => void) => {
      const set = listeners.get(channel) ?? new Set()
      set.add(listener)
      listeners.set(channel, set)
      return () => set.delete(listener)
    }
  } as unknown as DesktopBridge
  const push = <K extends EventChannel>(channel: K, payload: EventPayload<K>): void => {
    for (const listener of listeners.get(channel) ?? []) listener(payload)
  }
  return { own, sent, push }
}

interface Shelf {
  text: string | null
}

function world(options: { connection?: FakeConnection | null; listed?: P.SessionRecord[]; shelf?: Shelf } = {}) {
  const connection = options.connection === undefined ? new FakeConnection() : options.connection
  connection?.answer('session:list', () => options.listed ?? []).answer('session:start', () => row())
  const link = fakeReach(connection, UNREACHABLE)
  const bridge = ownBridge()
  const front = { value: true, listeners: [] as Array<() => void> }
  const shelf = options.shelf ?? { text: null }
  const adapters = createSessionsAdapters({
    link,
    own: bridge.own,
    front: { focused: () => front.value, onChange: (listener) => front.listeners.push(listener) },
    shelf: {
      read: () => shelf.text,
      write: (text) => {
        shelf.text = text
      }
    }
  })
  const setFront = (value: boolean): void => {
    front.value = value
    for (const listener of front.listeners) listener()
  }
  return { connection: connection ?? new FakeConnection(), link, adapters, bridge, setFront, shelf }
}

function routeOf<T>(adapters: HostAdapter[], kind: 'requests' | 'sends' | 'events', channel: string): T {
  for (const adapter of adapters) {
    const route = (adapter[kind] as Record<string, unknown> | undefined)?.[channel]
    if (route !== undefined) return route as T
  }
  throw new Error(`no route for ${channel}`)
}

const ask = <K extends RequestChannel>(adapters: HostAdapter[], channel: K, payload?: RequestPayload<K>) =>
  routeOf<(payload: unknown) => Promise<RequestResult<K>>>(adapters, 'requests', channel)(payload)

const send = <K extends SendChannel>(adapters: HostAdapter[], channel: K, payload: SendPayload<K>): void => {
  routeOf<(payload: unknown) => void>(adapters, 'sends', channel)(payload)
}

function hear<K extends EventChannel>(adapters: HostAdapter[], channel: K): Array<EventPayload<K>> {
  const heard: Array<EventPayload<K>> = []
  routeOf<(listener: (payload: EventPayload<K>) => void) => () => void>(adapters, 'events', channel)((payload) =>
    heard.push(payload)
  )
  return heard
}

describe('sessions over the window’s own connection', () => {
  it('starts a session on the host, naming no backend so the host’s order picks it, and carries its terminal both ways on a stream of the window’s own', async () => {
    const { adapters, connection } = world()
    const data = hear(adapters, 'session:data')
    const started = await ask(adapters, 'session:start', { cwd: '/work dir/app', projectPath: '/work dir/app', cols: 100, rows: 30 })
    expect(started).toMatchObject({ id: 7, status: 'running' })
    expect(connection.payloads('session:start')).toEqual([
      expect.objectContaining({ cwd: '/work dir/app', backend: null, cols: 100, rows: 30 })
    ])
    const [stream] = connection.streamsFor('session:data', 7)
    stream?.send('hello ')
    stream?.send(new Uint8Array([0xe2, 0x9c]))
    stream?.send(new Uint8Array([0x93]))
    expect(data).toEqual([
      { id: 7, data: 'hello ' },
      { id: 7, data: '✓' }
    ])
    send(adapters, 'session:input', { id: 7, data: 'ls\r' })
    expect(stream?.text()).toBe('ls\r')
  })

  it('draws each running session with a tab in a page that has just loaded from a new stream, which starts with the host’s redraw', async () => {
    const { adapters, connection } = world({ listed: [row(), row({ id: 8, status: 'exited', exitCode: 0 })] })
    const data = hear(adapters, 'session:data')
    await expect(ask(adapters, 'session:list')).resolves.toEqual([
      expect.objectContaining({ id: 7, status: 'running' }),
      expect.objectContaining({ id: 8, status: 'exited' })
    ])
    adapters.show([7, 8])
    expect(connection.streamsFor('session:data', 7)).toHaveLength(1)
    expect(connection.streamsFor('session:data', 8)).toHaveLength(0)
    connection.streamsFor('session:data', 7)[0]?.send('\x1b[H\x1b[2Jscreen as it is')
    await settle()
    expect(data).toEqual([{ id: 7, data: '\x1b[H\x1b[2Jscreen as it is' }])
  })

  it('asks in the window before a running session’s tab closes, then tells the host to end it without asking again', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    const questions = hear(adapters, 'session:confirm')
    await ask(adapters, 'session:list')
    adapters.show([7])
    const closing = ask(adapters, 'session:close', { id: 7 })
    await settle()
    expect(questions).toEqual([
      expect.objectContaining({
        kind: 'close-session',
        message: '“app” is still running on this PC’s host.',
        detail: 'Ending it stops the Claude Code session in /work dir/app.',
        folder: '/work dir/app',
        sessionNames: ['app']
      })
    ])
    expect(connection.payloads('session:close')).toEqual([])
    send(adapters, 'session:confirmed', { id: (questions[0] as SessionConfirmRequest).id, agreed: true })
    await expect(closing).resolves.toEqual({ closed: true })
    expect(connection.payloads('session:close')).toEqual([{ id: 7, force: true }])
    expect(connection.streamsFor('session:data', 7)[0]?.closed).toBe(true)
  })

  it('follows the record’s backend, never assuming Claude Code, in the question before its tab closes', async () => {
    const { adapters } = world({ listed: [row({ backend: 'codex' })] })
    const questions = hear(adapters, 'session:confirm')
    await ask(adapters, 'session:list')
    adapters.show([7])
    void ask(adapters, 'session:close', { id: 7 })
    await settle()
    expect(questions).toEqual([
      expect.objectContaining({ detail: 'Ending it stops the Codex session in /work dir/app.' })
    ])
  })

  it('ends a session on a force close that keeps its record, asks nothing, and tells the window how it ended on the host’s exit', async () => {
    const { adapters, connection } = world({ listed: [row({ id: 8, name: 'reviewer', parentId: 7 })] })
    const questions = hear(adapters, 'session:confirm')
    const exits = hear(adapters, 'session:exit')
    await ask(adapters, 'session:list')
    adapters.show([8])
    await expect(ask(adapters, 'session:close', { id: 8, force: true, keep: true })).resolves.toEqual({ closed: true })
    expect(questions).toEqual([])
    expect(connection.payloads('session:close')).toEqual([{ id: 8, force: true }])

    // The record stays, and the host's finished row (which says it was stopped) replaces it.
    await expect(ask(adapters, 'session:list')).resolves.toEqual([expect.objectContaining({ id: 8, status: 'running' })])
    connection.push('session:exit', row({ id: 8, status: 'exited', exitCode: null, stopped: true, endedAt: '2026-10-29T10:05:00.000Z' }))
    expect(exits).toEqual([expect.objectContaining({ id: 8, status: 'exited', stopped: true })])
    await expect(ask(adapters, 'session:list')).resolves.toEqual([
      expect.objectContaining({ id: 8, status: 'exited', stopped: true })
    ])
  })

  it('tells the window of a command child that exited before it was listed, keeps it until closed, and says nothing of one it closed or of an agent it never listed', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    const exits = hear(adapters, 'session:exit')
    await ask(adapters, 'session:list')

    // The host lists running sessions only, so a command that exits at once is heard of here and nowhere else.
    const lint = row({ id: 9, command: 'pnpm lint', parentId: 7, status: 'exited', exitCode: 0 })
    connection.push('session:exit', lint)
    expect(exits).toEqual([expect.objectContaining({ id: 9, command: 'pnpm lint', exitCode: 0 })])
    await expect(ask(adapters, 'session:list')).resolves.toEqual([
      expect.objectContaining({ id: 7 }),
      expect.objectContaining({ id: 9 })
    ])

    // Closed, its exit heard again is not shown again.
    await ask(adapters, 'session:close', { id: 9 })
    exits.length = 0
    connection.push('session:exit', lint)
    expect(exits).toEqual([])
    await expect(ask(adapters, 'session:list')).resolves.toEqual([expect.objectContaining({ id: 7 })])

    // An agent session nobody listed has nobody to tell.
    connection.push('session:exit', row({ id: 12, status: 'exited', exitCode: 0 }))
    expect(exits).toEqual([])
  })

  it('asks before Stop on a child’s card ends it, says its parent is told, and keeps the session where it ended once agreed', async () => {
    const { adapters, connection } = world({
      listed: [row({ id: 7, name: 'lead' }), row({ id: 8, name: 'reviewer', parentId: 7 })]
    })
    const questions = hear(adapters, 'session:confirm')
    await ask(adapters, 'session:list')
    adapters.show([7, 8])
    const stopping = ask(adapters, 'session:close', { id: 8, keep: true })
    await settle()
    expect(questions).toEqual([
      expect.objectContaining({
        kind: 'close-session',
        message: '“reviewer” is still running on this PC’s host.',
        detail: 'Ending it stops the Claude Code session in /work dir/app.',
        folder: '/work dir/app'
      })
    ])
    expect(connection.payloads('session:close')).toEqual([])
    send(adapters, 'session:confirmed', { id: (questions[0] as SessionConfirmRequest).id, agreed: true })
    await expect(stopping).resolves.toEqual({ closed: true })
    expect(connection.payloads('session:close')).toEqual([{ id: 8, force: true }])
    await expect(ask(adapters, 'session:list')).resolves.toEqual([
      expect.objectContaining({ id: 7 }),
      expect.objectContaining({ id: 8, status: 'running' })
    ])
  })

  it('names the command, not a Claude Code session, when Stop on a command child asks', async () => {
    const { adapters } = world({
      listed: [row({ id: 7, name: 'lead' }), row({ id: 9, name: 'lint', parentId: 7, command: 'pnpm lint' })]
    })
    const questions = hear(adapters, 'session:confirm')
    await ask(adapters, 'session:list')
    adapters.show([7, 9])
    void ask(adapters, 'session:close', { id: 9, keep: true })
    await settle()
    expect(questions).toEqual([
      expect.objectContaining({
        message: '“lint” is still running on this PC’s host.',
        detail: 'Ending it stops the command running in /work dir/app.'
      })
    ])
  })

  it('keeps a child running when the user declines the Stop question, leaves its row as it was, and tells the host nothing', async () => {
    const { adapters, connection } = world({
      listed: [row({ id: 7, name: 'lead' }), row({ id: 8, name: 'reviewer', parentId: 7 })]
    })
    const questions = hear(adapters, 'session:confirm')
    await ask(adapters, 'session:list')
    adapters.show([7, 8])
    const stopping = ask(adapters, 'session:close', { id: 8, keep: true })
    await settle()
    send(adapters, 'session:confirmed', { id: (questions[0] as SessionConfirmRequest).id, agreed: false })
    await expect(stopping).resolves.toEqual({ closed: false })
    expect(connection.payloads('session:close')).toEqual([])
    expect(connection.streamsFor('session:data', 8)[0]?.closed).toBeFalsy()
    await expect(ask(adapters, 'session:list')).resolves.toEqual([
      expect.objectContaining({ id: 7, status: 'running' }),
      expect.objectContaining({ id: 8, status: 'running' })
    ])
  })

  describe('closing a parent', () => {
    /** Parent 7 with children 8 and 9 (which outlives it), 8's child 10, and 11, which already ended. */
    const family = [
      row({ id: 7, name: 'lead' }),
      row({ id: 8, name: 'worker', parentId: 7 }),
      row({ id: 9, name: 'watcher', parentId: 7, outlive: true }),
      row({ id: 10, name: 'tester', parentId: 8 }),
      row({ id: 11, name: 'old', parentId: 7, status: 'exited', exitCode: 0 })
    ]

    it('S18: names the children that end with it and the one that outlives it, counts what it ends on its button, and asks once', async () => {
      const { adapters, connection } = world({ listed: family })
      const questions = hear(adapters, 'session:confirm')
      await ask(adapters, 'session:list')
      adapters.show([7])
      const closing = ask(adapters, 'session:close', { id: 7 })
      await settle()
      expect(questions).toEqual([
        expect.objectContaining({
          kind: 'close-session',
          message: '“lead” is still running on this PC’s host.',
          confirmLabel: 'End 3 sessions',
          sessionNames: ['lead', 'worker', 'tester'],
          endingIds: [8, 10],
          outlivingIds: [9]
        })
      ])
      expect((questions[0] as SessionConfirmRequest).detail).toBe(
        'Ending it stops the Claude Code session in /work dir/app. It also ends the 2 sessions it started:'
      )
      expect(connection.payloads('session:close')).toEqual([])

      // S19: the host is told to end the parent, which ends what the question named and leaves the rest.
      send(adapters, 'session:confirmed', { id: (questions[0] as SessionConfirmRequest).id, agreed: true })
      await expect(closing).resolves.toEqual({ closed: true })
      expect(connection.payloads('session:close')).toEqual([{ id: 7, force: true }])
    })

    it('S18: counts only the parent when it started no one, and names no ids', async () => {
      const { adapters } = world({ listed: [family[0]!, family[4]!] })
      const questions = hear(adapters, 'session:confirm')
      await ask(adapters, 'session:list')
      const closing = ask(adapters, 'session:close', { id: 7 })
      await settle()
      expect(questions[0]).toEqual(expect.objectContaining({ confirmLabel: 'End session', sessionNames: ['lead'] }))
      expect(questions[0]).not.toHaveProperty('endingIds')
      send(adapters, 'session:confirmed', { id: (questions[0] as SessionConfirmRequest).id, agreed: false })
      await expect(closing).resolves.toEqual({ closed: false })
    })

    it('S19: reads the host’s own question for a parent another client closed with its ids, and answers it', async () => {
      const { adapters, connection } = world({ listed: family })
      const questions = hear(adapters, 'session:confirm')
      await ask(adapters, 'session:list')
      connection.push('session:confirm', {
        id: 40,
        kind: 'close-session',
        message: '“lead” is still running on this PC’s host.',
        detail: 'Ending it stops the Claude Code session in /work dir/app.',
        confirmLabel: 'End 3 sessions',
        sessionNames: ['lead', 'worker', 'tester'],
        endingIds: [8, 10],
        outlivingIds: [9]
      })
      expect(questions).toEqual([
        expect.objectContaining({ confirmLabel: 'End 3 sessions', endingIds: [8, 10], outlivingIds: [9] })
      ])
      send(adapters, 'session:confirmed', { id: (questions[0] as SessionConfirmRequest).id, agreed: true })
      await settle()
      expect(connection.payloads('session:confirmed')).toEqual([{ id: 40, agreed: true }])
    })
  })

  describe('a peek at a child', () => {
    it('S4: watches the child on a stream of its own that opens watch-only, and draws its screen and live output', async () => {
      const { adapters, connection } = world({ listed: [row({ id: 8, name: 'worker', parentId: 7 })] })
      await ask(adapters, 'session:list')
      const heard: string[] = []
      const ended: Array<string | null> = []
      adapters.peek(8, { data: (text) => heard.push(text), closed: (reason) => ended.push(reason) })
      await settle()
      const [stream] = connection.streamsFor('session:data', 8)
      expect(stream?.params).toEqual({ id: 8, watch: true })
      stream?.send('\x1b[H\x1b[2Jscreen as it is')
      stream?.send(new Uint8Array([0xe2, 0x9c]))
      stream?.send(new Uint8Array([0x93]))
      expect(heard).toEqual(['\x1b[H\x1b[2Jscreen as it is', '✓'])
      expect(ended).toEqual([])
    })

    it('S4: sends the child no keys and no size, and carries no terminal of the window’s for it', async () => {
      const { adapters, connection } = world({ listed: [row({ id: 8, name: 'worker', parentId: 7 })] })
      await ask(adapters, 'session:list')
      const stop = adapters.peek(8, { data: () => undefined, closed: () => undefined })
      await settle()
      expect(connection.streamsFor('session:data', 8)).toHaveLength(1)
      expect(connection.streamsFor('session:data', 8)[0]?.written).toEqual([])
      expect(connection.payloads('session:resize')).toEqual([])
      stop()
      expect(connection.streamsFor('session:data', 8)[0]?.written).toEqual([])
      expect(connection.payloads('session:resize')).toEqual([])
    })

    it('closes its stream from here without telling the peek, and tells it once when the host ends the stream', async () => {
      const { adapters, connection } = world({ listed: [row({ id: 8, name: 'worker', parentId: 7 })] })
      await ask(adapters, 'session:list')
      const ended: Array<string | null> = []
      const stop = adapters.peek(8, { data: () => undefined, closed: (reason) => ended.push(reason) })
      await settle()
      stop()
      expect(connection.streamsFor('session:data', 8)[0]?.closed).toBe(true)
      expect(ended).toEqual([])

      adapters.peek(8, { data: () => undefined, closed: (reason) => ended.push(reason) })
      await settle()
      connection.streamsFor('session:data', 8)[1]?.end(null)
      connection.streamsFor('session:data', 8)[1]?.end(null)
      expect(ended).toEqual([null])
    })

    it('S1: asks the child’s grid first and tells it before any data, and opens the stream telling no grid when the host cannot say', async () => {
      const { adapters, connection } = world({ listed: [row({ id: 8, name: 'worker', parentId: 7 })] })
      connection.answer('session:size', () => ({ cols: 100, rows: 30 }))
      await ask(adapters, 'session:list')
      const heard: string[] = []
      adapters.peek(8, {
        size: (grid) => heard.push(`${grid?.cols}x${grid?.rows}`),
        data: (text) => heard.push(text),
        closed: () => undefined
      })
      await settle()
      expect(connection.payloads('session:size')).toEqual([{ id: 8 }])
      connection.streamsFor('session:data', 8)[0]?.send('screen')
      expect(heard).toEqual(['100x30', 'screen'])

      // A host with no such channel: the stream opens, and the grid told is none.
      const { adapters: older, connection: old } = world({ listed: [row({ id: 8, name: 'worker', parentId: 7 })] })
      old.answer('session:size', () => {
        throw new Error('The host has no such channel.')
      })
      await ask(older, 'session:list')
      const sizes: string[] = []
      older.peek(8, { size: (grid) => sizes.push(String(grid?.cols ?? null)), data: () => undefined, closed: () => undefined })
      await settle()
      expect(old.streamsFor('session:data', 8)).toHaveLength(1)
      expect(sizes).toEqual(['null'])
    })

    it('draws the child’s screen afresh when another device gives it another size', async () => {
      const { adapters, connection } = world({
        connection: new FakeConnection(['terminal'], { major: 4, minor: 23 }),
        listed: [row({ id: 8, name: 'worker', parentId: 7 })]
      })
      await ask(adapters, 'session:list')
      const heard: string[] = []
      adapters.peek(8, {
        size: (grid) => heard.push(`${String(grid?.cols)}x${String(grid?.rows)}`),
        data: (text) => heard.push(text),
        closed: () => heard.push('closed')
      })
      const [first] = connection.streamsFor('session:data', 8)
      first?.state({ cols: 100, rows: 30, fill: { kind: 'whole', bytes: 4 } })
      first?.send('wide')
      first?.state({ cols: 45, rows: 50 })
      first?.send('late')
      const [, second] = connection.streamsFor('session:data', 8)
      second?.state({ cols: 45, rows: 50, fill: { kind: 'whole', bytes: 6 } })
      second?.send('narrow')
      expect(heard).toEqual(['100x30', 'wide', '45x50', 'narrow'])
    })

    it('reads what an ended command last printed, and none from a host that cannot say', async () => {
      const { adapters, connection } = world()
      connection.answer('session:lastLines', () => ({ lines: ['1 failed', 'exit 1'] }))
      expect(await adapters.lastLines(8)).toEqual(['1 failed', 'exit 1'])
      expect(connection.payloads('session:lastLines')).toEqual([{ hostSessionId: 8 }])

      const { adapters: older, connection: old } = world()
      old.answer('session:lastLines', () => {
        throw new Error('Floti protocol 4.23 has no channel `session:lastLines`.')
      })
      expect(await older.lastLines(8)).toEqual([])
    })

    it('says so when there is no connection to watch on, and opens no stream', async () => {
      const { adapters } = world({ connection: null })
      const ended: Array<string | null> = []
      adapters.peek(8, { data: () => undefined, closed: (reason) => ended.push(reason) })
      await settle()
      expect(ended).toEqual(['this PC’s host is not connected.'])
    })
  })

  it('tells the size a session’s screen was drawn for before the screen, and holds what comes sooner', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    let answer: (grid: { cols: number; rows: number }) => void = () => undefined
    connection.answer(
      'session:size',
      () => new Promise((resolve) => (answer = resolve)) as unknown as { cols: number; rows: number }
    )
    const heard: string[] = []
    adapters.onGrid((id, grid) => heard.push(`${String(id)} is ${String(grid.cols)}x${String(grid.rows)}`))
    routeOf<(listener: (payload: EventPayload<'session:data'>) => void) => void>(adapters, 'events', 'session:data')(
      ({ data }) => heard.push(data)
    )
    await ask(adapters, 'session:list')
    adapters.show([7])
    connection.streamsFor('session:data', 7)[0]?.send('screen')
    await settle()
    expect(heard).toEqual([])

    answer({ cols: 180, rows: 50 })
    await settle()
    connection.streamsFor('session:data', 7)[0]?.send('output')
    expect(heard).toEqual(['7 is 180x50', 'screen', 'output'])
  })

  it('takes a session’s size back from another device, and gives it back when its tab closes', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    await ask(adapters, 'session:list')
    adapters.show([7])
    send(adapters, 'session:takeSize', { id: 7, cols: 120, rows: 40 })
    expect(connection.payloads('session:takeSize')).toEqual([{ hostSessionId: 7, cols: 120, rows: 40 }])
    adapters.release(7)
    expect(connection.payloads('session:giveSize')).toEqual([{ hostSessionId: 7 }])
  })

  it('shows a session’s screen all the same when the host cannot say its size', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    connection.answer('session:size', () => {
      throw new Error('The host has no such channel.')
    })
    const heard = hear(adapters, 'session:data')
    await ask(adapters, 'session:list')
    adapters.show([7])
    connection.streamsFor('session:data', 7)[0]?.send('screen')
    await settle()
    expect(heard).toEqual([{ id: 7, data: 'screen' }])
  })

  it('keeps a session running when the user declines in the window, and tells the host nothing', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    const questions = hear(adapters, 'session:confirm')
    await ask(adapters, 'session:list')
    const closing = ask(adapters, 'session:close', { id: 7 })
    await settle()
    send(adapters, 'session:confirmed', { id: (questions[0] as SessionConfirmRequest).id, agreed: false })
    await expect(closing).resolves.toEqual({ closed: false })
    expect(connection.payloads('session:close')).toEqual([])
    await expect(ask(adapters, 'session:list')).resolves.toHaveLength(1)
  })

  it('tells a host from 4.3 what is on screen whether or not the window is in front, and whether it is', async () => {
    const { adapters, connection, setFront } = world({
      connection: new FakeConnection(['terminal', 'desktop'], { major: 4, minor: 3 }),
      listed: [row()]
    })
    await ask(adapters, 'session:list')
    adapters.show([7])
    send(adapters, 'session:focus', { ids: [7] })
    setFront(false)
    setFront(true)
    expect(connection.payloads('session:focus')).toEqual([
      { ids: [], active: true },
      { ids: [7], active: true },
      { ids: [7], active: false },
      { ids: [7], active: true }
    ])
  })

  it('tells a host from 4.21 that Floti is used here, and one before it nothing', async () => {
    for (const [minor, told] of [
      [21, [null]],
      [20, []]
    ] as const) {
      const { adapters, connection, bridge } = world({
        connection: new FakeConnection(['terminal', 'desktop'], { major: 4, minor })
      })
      await ask(adapters, 'session:list')
      bridge.push('window:used', null)
      expect(connection.payloads('client:used')).toEqual(told)
    }
  })

  it('tells a host that connects within a minute of a use, and none that connects later', async () => {
    const clock = vi.spyOn(Date, 'now')
    try {
      for (const [after, told] of [
        [USED_EVERY_MS - 1, [null]],
        [USED_EVERY_MS, []]
      ] as const) {
        const { adapters, connection, bridge } = world({
          connection: new FakeConnection(['terminal', 'desktop'], { major: 4, minor: 21 })
        })
        clock.mockReturnValue(1_000)
        bridge.push('window:used', null)
        clock.mockReturnValue(1_000 + after)
        await ask(adapters, 'session:list')
        expect(connection.payloads('client:used')).toEqual(told)
      }
    } finally {
      clock.mockRestore()
    }
  })

  it('tells the host what is on screen only while the window is in front, and hands main the host’s word on an exit nobody saw', async () => {
    const { adapters, connection, setFront, bridge } = world({ listed: [row()] })
    const exits = hear(adapters, 'session:exit')
    await ask(adapters, 'session:list')
    adapters.show([7])
    send(adapters, 'session:focus', { ids: [7] })
    setFront(false)
    setFront(true)
    expect(connection.payloads('session:focus')).toEqual([{ ids: [] }, { ids: [7] }, { ids: [] }, { ids: [7] }])

    const ended = row({ status: 'exited', exitCode: 1, endedAt: '2026-10-29T10:05:00.000Z' })
    connection.push('session:exit', ended)
    connection.push('session:notify', ended)
    expect(exits).toEqual([expect.objectContaining({ id: 7, status: 'exited', exitCode: 1 })])
    expect(bridge.sent).toEqual([
      { channel: 'windowSessions:notify', payload: expect.objectContaining({ id: 7, exitCode: 1 }) }
    ])
    expect(connection.streamsFor('session:data', 7)[0]?.closed).toBe(true)
  })

  it('brings a session’s tab forward when its notification is clicked, and when the host says so', async () => {
    const { adapters, connection, bridge } = world()
    const activated = hear(adapters, 'session:activate')
    await ask(adapters, 'session:list')
    bridge.push('windowSessions:activate', { id: 7 })
    connection.push('session:activate', { id: 9 })
    expect(activated).toEqual([{ id: 7 }, { id: 9 }])
  })

  it('asks main’s question before quitting in the window, and gives main the answer', async () => {
    const { adapters, bridge } = world()
    const questions = hear(adapters, 'session:confirm')
    const quitQuestion = (id: number): SessionConfirmRequest => ({
      id,
      kind: 'quit',
      message: 'Quitting Floti ends 2 sessions on this PC’s host.',
      detail: 'End sessions and quit stops them.',
      confirmLabel: 'End sessions and quit',
      keepLabel: 'Quit and keep sessions running',
      sessionNames: ['app', 'api']
    })
    bridge.push('windowSessions:quitConfirm', quitQuestion(41))
    bridge.push('windowSessions:quitConfirm', quitQuestion(42))
    bridge.push('windowSessions:quitConfirm', quitQuestion(43))
    expect(questions).toEqual([
      expect.objectContaining({ kind: 'quit', confirmLabel: 'End sessions and quit', keepLabel: 'Quit and keep sessions running' }),
      expect.anything(),
      expect.anything()
    ])
    const [end, keep, cancel] = questions as SessionConfirmRequest[]
    send(adapters, 'session:confirmed', { id: (end as SessionConfirmRequest).id, agreed: true })
    send(adapters, 'session:confirmed', { id: (keep as SessionConfirmRequest).id, agreed: false, keep: true })
    send(adapters, 'session:confirmed', { id: (cancel as SessionConfirmRequest).id, agreed: false })
    expect(bridge.sent).toEqual([
      { channel: 'windowSessions:quitConfirmed', payload: { id: 41, answer: 'end' } },
      { channel: 'windowSessions:quitConfirmed', payload: { id: 42, answer: 'keep' } },
      { channel: 'windowSessions:quitConfirmed', payload: { id: 43, answer: 'cancel' } }
    ])
  })

  it('lists a session started outside this window once the host’s activity moves, and carries none it has no tab for', async () => {
    const connection = new FakeConnection()
    const { adapters, bridge } = world({ connection })
    await ask(adapters, 'session:list')
    connection.answer('session:list', () => [row({ id: 12, name: 'from another device' })])
    connection.push('session:activity', [])
    await settle()
    await expect(ask(adapters, 'session:list')).resolves.toEqual([expect.objectContaining({ id: 12 })])
    expect(connection.streamsFor('session:data', 12)).toHaveLength(0)
    // Nobody here is watching it, so its exit is nobody's notification here.
    connection.push('session:notify', row({ id: 12, status: 'exited', exitCode: 0 }))
    expect(bridge.sent).toEqual([])
  })

  it('adopts what the host lists before the window hears the activity that names a new session, so the window’s own list finds it', async () => {
    const connection = new FakeConnection()
    const { adapters } = world({ connection })
    await ask(adapters, 'session:list')
    const heard = hear(adapters, 'session:activity')
    connection.answer('session:list', () => [row({ id: 12, name: 'reviewer' })])
    connection.push('session:activity', [])
    // The word is not out while the list is still being asked for.
    expect(heard).toEqual([])
    await settle()
    expect(heard).toHaveLength(1)
    await expect(ask(adapters, 'session:list')).resolves.toEqual([expect.objectContaining({ id: 12 })])
  })

  it('takes a child’s report from the host’s listing as it comes and goes, and leaves the rest of its row as the window has it', async () => {
    const connection = new FakeConnection()
    const child = { id: 12, name: 'mapper', parentId: 7, parentName: 'app' }
    const { adapters } = world({ connection, listed: [row(child)] })
    const listed = async () => (await ask(adapters, 'session:list')).find((each) => each.id === 12)
    const relisted = async (rows: P.SessionRecord[]) => {
      connection.answer('session:list', () => rows)
      connection.push('session:activity', [])
      await settle()
    }
    expect(await listed()).not.toHaveProperty('lastReport')

    const lastReport = { state: 'done', text: 'Two bugs in ledger.rs.', at: '2026-11-06T10:00:00.000Z' }
    await relisted([row({ ...child, lastReport })])
    expect(await listed()).toMatchObject({ id: 12, name: 'mapper', parentId: 7, lastReport })

    // The child's next turn started: the host lists it without the report.
    await relisted([row(child)])
    expect(await listed()).not.toHaveProperty('lastReport')
  })

  it('has the host keep what a phone is told of a session, answers with its row, and says why it was refused', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    await ask(adapters, 'session:list')
    const notify = { level: 'needsMe', isDefault: false, defaultLevel: 'every' } as const
    connection.answer('session:setNotify', () => row({ notify }))
    const chosen = await ask(adapters, 'session:setNotify', { session: 7, level: 'needsMe' })
    expect(chosen.notify).toEqual(notify)
    expect(connection.payloads('session:setNotify')).toEqual([{ session: 7, level: 'needsMe' }])
    expect((await ask(adapters, 'session:list'))[0]?.notify).toEqual(notify)

    connection.answer('session:setNotify', () => {
      throw new Error('This host does not know that session.')
    })
    await expect(ask(adapters, 'session:setNotify', { session: 7, level: null })).rejects.toThrow('does not know that session')
  })

  it('gives a session its next turn as the user wrote it, and says why the host refused', async () => {
    const { adapters, connection } = world({ listed: [row()] })
    connection.answer('session:enqueue', () => ({ messageId: 1 }))
    await ask(adapters, 'session:enqueue', { id: 7, text: 'Sort by day.' })
    expect(connection.payloads('session:enqueue')).toEqual([{ hostSessionId: 7, text: 'Sort by day.' }])
    connection.answer('session:enqueue', () => {
      throw new Error('This host does not know that session.')
    })
    await expect(ask(adapters, 'session:enqueue', { id: 8, text: 'x' })).rejects.toThrow('does not know that session')
  })

  it('keeps a stopped child kept while the host lists it so, and not once the host lists it no longer', async () => {
    const connection = new FakeConnection()
    const lead = row({ id: 7, name: 'app' })
    const stopped = {
      id: 12,
      name: 'mapper',
      parentId: 7,
      parentName: 'app',
      status: 'exited' as const,
      endedAt: '2026-11-06T10:00:00.000Z',
      exitCode: 0
    }
    const { adapters } = world({ connection, listed: [lead, row({ ...stopped, kept: true })] })
    const listed = async () => (await ask(adapters, 'session:list')).find((each) => each.id === 12)
    expect(await listed()).toMatchObject({ id: 12, status: 'exited', kept: true })

    // Another device removed it: the host lists its parent alone.
    connection.answer('session:list', () => [lead])
    connection.push('session:activity', [])
    await settle()
    const removed = await listed()
    expect(removed).toMatchObject({ id: 12, status: 'exited', name: 'mapper' })
    expect(removed).not.toHaveProperty('kept')
  })

  it('opens a session it had no tab for on a new stream that starts with its screen, and lets it go again when its tab closes and it keeps running', async () => {
    const { adapters, connection } = world({ listed: [row(), row({ id: 9, name: 'api' })] })
    const data = hear(adapters, 'session:data')
    await ask(adapters, 'session:list')
    adapters.show([7])
    expect(connection.streamsFor('session:data', 7)).toHaveLength(1)
    expect(connection.streamsFor('session:data', 9)).toHaveLength(0)

    adapters.show([7, 9])
    adapters.show([7, 9])
    expect(connection.streamsFor('session:data', 7)).toHaveLength(1)
    expect(connection.streamsFor('session:data', 9)).toHaveLength(1)
    connection.streamsFor('session:data', 9)[0]?.send('\x1b[H\x1b[2Japi as it is')
    await settle()
    expect(data).toEqual([{ id: 9, data: '\x1b[H\x1b[2Japi as it is' }])

    send(adapters, 'session:focus', { ids: [9] })
    adapters.release(9)
    expect(connection.streamsFor('session:data', 9)[0]?.closed).toBe(true)
    // Kept running: the host is not asked to end it, and it is still listed.
    expect(connection.payloads('session:close')).toEqual([])
    expect(connection.payloads('session:focus').at(-1)).toEqual({ ids: [] })
    await expect(ask(adapters, 'session:list')).resolves.toEqual([
      expect.objectContaining({ id: 7 }),
      expect.objectContaining({ id: 9, status: 'running' })
    ])

    // Opened here again, it is drawn afresh from a new stream.
    adapters.show([7, 9])
    expect(connection.streamsFor('session:data', 9)).toHaveLength(2)
  })

  it('lets go of a session the last show named and this one leaves out, ending nothing on the host', async () => {
    const { adapters, connection } = world({ listed: [row(), row({ id: 9, name: 'api' }), row({ id: 10, name: 'docs' })] })
    await ask(adapters, 'session:list')
    adapters.show([7, 9])
    send(adapters, 'session:focus', { ids: [9] })
    adapters.show([7, 10])
    expect(connection.streamsFor('session:data', 9)[0]?.closed).toBe(true)
    expect(connection.payloads('session:focus').at(-1)).toEqual({ ids: [] })
    expect(connection.streamsFor('session:data', 7)[0]?.closed).toBe(false)
    expect(connection.streamsFor('session:data', 10)).toHaveLength(1)

    // Shown again, it is drawn afresh from a new stream.
    adapters.show([7, 9])
    expect(connection.streamsFor('session:data', 9)).toHaveLength(2)
    expect(connection.streamsFor('session:data', 10)[0]?.closed).toBe(true)

    adapters.show([])
    expect(connection.streamsFor('session:data', 7)[0]?.closed).toBe(true)
    expect(connection.streamsFor('session:data', 9)[1]?.closed).toBe(true)
    expect(connection.payloads('session:close')).toEqual([])
  })

  it('carries a session this window started from the start, before the window has said it has a tab', async () => {
    const { adapters, connection } = world()
    await ask(adapters, 'session:start', { cwd: '/work dir/app', projectPath: '/work dir/app', cols: 100, rows: 30 })
    expect(connection.streamsFor('session:data', 7)).toHaveLength(1)
  })

  it('hands on a restore’s sessions already running, and an offered row’s unreadable title and profile', async () => {
    const { adapters, connection } = world()
    connection
      .answer('session:restore', () => ({ restored: [], failed: [], running: [{ from: 4, session: row({ id: 9 }) }] }))
      .answer('session:restorable', () => ({
        sessions: [
          {
            id: 4,
            name: 'app',
            cwd: '/work dir/app',
            branch: null,
            profile: null,
            profileGone: false,
            profileProblem: 'Floti could not read the profile this session was started with.',
            lastAt: null,
            blocked: null,
            titleUnreadable: true
          }
        ],
        elsewhere: 0
      }))
    const restored = await ask(adapters, 'session:restore', { sessions: [{ id: 4, cols: 80, rows: 24, withoutProfile: true }] })
    expect(restored.running?.map(({ from, session }) => [from, session.id])).toEqual([[4, 9]])
    // The running one is carried, so its tab draws it.
    expect(connection.streamsFor('session:data', 9)).toHaveLength(1)
    expect(connection.payloads('session:restore')).toEqual([{ sessions: [{ id: 4, cols: 80, rows: 24, withoutProfile: true }] }])

    const offer = await ask(adapters, 'session:restorable')
    expect(offer?.sessions[0]).toMatchObject({
      profileProblem: 'Floti could not read the profile this session was started with.',
      titleUnreadable: true
    })
    expect(offer?.sessions[0]?.title).toBeUndefined()
  })

  it('says the link’s sentence when the host cannot be reached, never no sessions, no processes or nothing to restore', async () => {
    const { adapters } = world({ connection: null })
    await expect(ask(adapters, 'session:list')).rejects.toThrow(UNREACHABLE)
    await expect(ask(adapters, 'sessions:resources')).rejects.toThrow(UNREACHABLE)
    await expect(ask(adapters, 'session:activity')).rejects.toThrow(UNREACHABLE)
    await expect(ask(adapters, 'session:restorable')).rejects.toThrow(UNREACHABLE)
  })

  it('opens each running session’s stream again on a new connection, so its screen is drawn afresh', async () => {
    const first = new FakeConnection().answer('session:list', () => [row()])
    const link = reconnectingReach(first)
    const { own } = ownBridge()
    const adapters = createSessionsAdapters({ link, own, front: { focused: () => true, onChange: () => undefined }, shelf: null })
    await ask(adapters, 'session:list')
    adapters.show([7])
    expect(first.streamsFor('session:data', 7)).toHaveLength(1)
    const second = new FakeConnection().answer('session:list', () => [row()])
    first.streamsFor('session:data', 7)[0]?.end('The connection to the host was closed.')
    await link.reconnect(second)
    await settle()
    expect(second.streamsFor('session:data', 7)).toHaveLength(1)
  })

  it('S9: a remote host’s link that drops while typing, starting a session and answering a prompt sends none of it again once it is back, and acts on nothing by itself', async () => {
    const first = new FakeConnection()
      .answer('session:list', () => [row({ id: 7 })])
      // A start the host has not answered when the link drops.
      .answer('session:start', () => new Promise<P.SessionRecord>(() => undefined) as unknown as P.SessionRecord)
    const link = reconnectingReach(first)
    const { own } = ownBridge()
    const adapters = createSessionsAdapters({
      link,
      own,
      front: { focused: () => true, onChange: () => undefined },
      shelf: null,
      hostName: () => 'build-box'
    })
    const questions = hear(adapters, 'session:confirm')
    await ask(adapters, 'session:list')
    adapters.show([7])
    const [before] = first.streamsFor('session:data', 7)
    send(adapters, 'session:input', { id: 7, data: 'ls' })
    void ask(adapters, 'session:start', { cwd: '/work dir/app', projectPath: '/work dir/app', cols: 100, rows: 30 }).catch(
      () => undefined
    )
    // The host asks; the user has not answered when the link drops.
    first.push('session:confirm', {
      id: 31,
      kind: 'close-session',
      message: '“app” is still running on build-box.',
      detail: 'Ending it stops the Claude Code session in /work dir/app.',
      confirmLabel: 'End session',
      sessionNames: ['app']
    })
    expect(questions).toHaveLength(1)

    link.lose({ planned: false, restarts: false })
    await settle()
    // Typed while the link is down: it reaches nothing and is not kept.
    send(adapters, 'session:input', { id: 7, data: 'rm -rf build\r' })
    expect(before!.text()).toBe('ls')

    const second = new FakeConnection().answer('session:list', () => [row({ id: 7 })])
    await link.reconnect(second)
    await settle()
    const [after] = second.streamsFor('session:data', 7)
    expect(after).toBeDefined()
    expect(after!.text()).toBe('')

    // The question asked over the dropped link is answered late: nothing reaches the host there now.
    send(adapters, 'session:confirmed', { id: questions[0]!.id, agreed: true })
    await settle()
    const acting = [
      'session:start',
      'session:launch',
      'profile:launch',
      'history:resume',
      'session:restore',
      'session:close',
      'session:confirmed',
      'host:stop',
      'host:quit'
    ]
    expect(second.sent.filter((request) => acting.includes(request.channel))).toEqual([])
    // Only what the window reads to show the host again went out.
    expect([...new Set(second.sent.map((request) => request.channel))].sort()).toEqual([
      'session:focus',
      'session:list',
      'session:size'
    ])

    send(adapters, 'session:input', { id: 7, data: 'y' })
    expect(after!.text()).toBe('y')
  })

  describe('when the host connection ends', () => {
    /** The window shows 7 and 9 running and 8 that ended, over a link the test ends. */
    async function shownWorld() {
      const first = new FakeConnection().answer('session:list', () => [
        row({ id: 7 }),
        row({
          id: 8,
          status: 'exited',
          exitCode: 0,
          endedAt: '2026-10-29T10:05:00.000Z',
          durationMs: 300_000
        }),
        row({ id: 9, cwd: '/work dir/api' })
      ])
      const link = reconnectingReach(first)
      const { own } = ownBridge()
      const adapters = createSessionsAdapters({
        link,
        own,
        front: { focused: () => true, onChange: () => undefined },
        shelf: null
      })
      const exits = hear(adapters, 'session:exit')
      await ask(adapters, 'session:list')
      adapters.show([7, 8, 9])
      const streams = [first.streamsFor('session:data', 7)[0]!, first.streamsFor('session:data', 9)[0]!]
      return { first, link, adapters, exits, streams }
    }

    it('keeps every session running with its keys going nowhere while the host is gone, and tells the window nothing yet', async () => {
      const w = await shownWorld()

      w.link.lose({ planned: false, restarts: true })
      await settle()

      // They may be running on in the session keeper: the next host says.
      expect(w.exits).toEqual([])
      const listed = await ask(w.adapters, 'session:list').catch(() => null)
      expect(listed?.map((record) => [record.id, record.status]) ?? null).toEqual([
        [7, 'running'],
        [8, 'exited'],
        [9, 'running']
      ])
      // Keys pressed meanwhile reach no session.
      send(w.adapters, 'session:input', { id: 7, data: 'yes\r' })
      expect(w.streams[0]!.text()).toBe('')
    })

    it('sends the new host the size each session’s terminal asked for while there was no host, once its stream is open again', async () => {
      const w = await shownWorld()
      send(w.adapters, 'session:resize', { id: 7, cols: 120, rows: 40 })
      expect(w.first.payloads('session:resize')).toEqual([{ id: 7, cols: 120, rows: 40 }])
      w.link.lose({ planned: false, restarts: true })
      await settle()

      // The window was made smaller while the host was gone: nothing carries it yet.
      send(w.adapters, 'session:resize', { id: 9, cols: 90, rows: 30 })
      const second = new FakeConnection().answer('session:list', () => [
        row({ id: 7 }),
        row({ id: 9, cwd: '/work dir/api' })
      ])
      await w.link.reconnect(second)
      await settle()

      // Each new stream is a new client, attached at the session's own size: the
      // window's sizes follow its streams, unasked, and once each.
      expect(second.streamsFor('session:data', 7)).toHaveLength(1)
      expect(second.streamsFor('session:data', 9)).toHaveLength(1)
      expect(second.payloads('session:resize')).toEqual([
        { id: 7, cols: 120, rows: 40 },
        { id: 9, cols: 90, rows: 30 }
      ])
      await ask(w.adapters, 'session:list')
      await settle()
      expect(second.payloads('session:resize')).toHaveLength(2)
    })

    it('takes back each session the new host lists running, on a new stream that starts with its screen and takes keys, and resumes nothing, when the killed host’s sessions survived', async () => {
      const w = await shownWorld()
      w.link.lose({ planned: false, restarts: true })
      await settle()

      // The new host took the keeper's sessions back with the same ids, and offers none of them.
      const second = new FakeConnection()
        .answer('session:list', () => [
          row({ id: 7 }),
          row({ id: 8, status: 'exited', exitCode: 0 }),
          row({ id: 9, cwd: '/work dir/api' })
        ])
        .answer('session:restorable', () => null)
      const data = hear(w.adapters, 'session:data')
      await w.link.reconnect(second)
      await settle()

      expect(w.exits).toEqual([])
      const listed = await ask(w.adapters, 'session:list')
      expect(listed.map((record) => [record.id, record.status])).toEqual([
        [7, 'running'],
        [8, 'exited'],
        [9, 'running']
      ])
      const seven = second.streamsFor('session:data', 7)
      expect(seven).toHaveLength(1)
      expect(second.streamsFor('session:data', 9)).toHaveLength(1)
      expect(second.streamsFor('session:data', 8)).toEqual([])
      // The host's redraw draws the screen as it is now, written while no host ran included.
      seven[0]!.send('\x1bcYou said: sketch\r\ntick 12')
      expect(data).toEqual([{ id: 7, data: '\x1bcYou said: sketch\r\ntick 12' }])
      send(w.adapters, 'session:input', { id: 7, data: 'carry on\r' })
      expect(seven[0]!.text()).toBe('carry on\r')
      // Nothing was resumed: the host offers nothing back, so the window has nothing to restore.
      await expect(ask(w.adapters, 'session:restorable')).resolves.toBeNull()
      expect(second.payloads('session:restore')).toEqual([])
      expect(second.payloads('session:launch')).toEqual([])
      expect(second.payloads('history:resume')).toEqual([])
    })

    it('tells the window each session the new host lists ended, and one it does not list at all as lost when the host cannot say how it ended', async () => {
      const w = await shownWorld()
      w.link.lose({ planned: false, restarts: true })
      await settle()

      // 7 exited while no host ran; 9 went with a keeper the new host could not use, and a host
      // before protocol 4.1 refuses the question.
      const second = new FakeConnection()
        .answer('session:list', () => [
          row({ id: 7, status: 'exited', exitCode: 5, endedAt: '2026-10-29T10:06:00.000Z', durationMs: 360_000 }),
          row({ id: 8, status: 'exited', exitCode: 0 })
        ])
        .answer('session:endings', () => {
          throw new Error('Floti protocol 4.0 has no channel `session:endings`.')
        })
      await w.link.reconnect(second)
      await settle()

      expect(second.payloads('session:endings')).toEqual([{ ids: [9] }])
      expect(w.exits.map((record) => [record.id, record.status, record.exitCode])).toEqual([
        [7, 'exited', 5],
        [9, 'lost', null]
      ])
      expect(second.streams).toEqual([])
    })

    it('asks the host how each running session its list no longer names ended, and tells one that exited or was stopped while the window was away as the host’s row says, never as lost', async () => {
      const w = await shownWorld()
      w.link.lose({ planned: false, restarts: false })
      await settle()

      // 7 exited by itself and its parent stopped 9 while the connection was down; the host lists running sessions only.
      const second = new FakeConnection()
        .answer('session:list', () => [row({ id: 8, status: 'exited', exitCode: 0 })])
        .answer('session:endings', ({ ids }) =>
          ids.map((id) =>
            id === 7
              ? {
                  id,
                  status: 'exited' as const,
                  endedAt: '2026-10-29T10:06:00.000Z',
                  durationMs: 360_000,
                  exitCode: 2,
                  endedBy: 'exited' as const
                }
              : {
                  id,
                  status: 'exited' as const,
                  endedAt: '2026-10-29T10:07:00.000Z',
                  durationMs: 420_000,
                  exitCode: null,
                  stopped: true,
                  endedBy: 'parent' as const
                }
          )
        )
      await w.link.reconnect(second)
      await settle()

      expect(second.payloads('session:endings')).toEqual([{ ids: [7, 9] }])
      expect(
        w.exits.map((record) => [record.id, record.status, record.exitCode, record.stopped === true, record.endedBy])
      ).toEqual([
        [7, 'exited', 2, false, 'exited'],
        [9, 'exited', null, true, 'parent']
      ])
      expect(w.exits.map((record) => [record.endedAt, record.durationMs, record.cwd])).toEqual([
        ['2026-10-29T10:06:00.000Z', 360_000, ROW.cwd],
        ['2026-10-29T10:07:00.000Z', 420_000, '/work dir/api']
      ])
      const listed = await ask(w.adapters, 'session:list')
      expect(listed.filter((record) => record.status === 'lost')).toEqual([])
      expect(second.streams).toEqual([])
    })

    it('tells a session the host no longer lists as lost only when its row says lost or the host holds no row for it', async () => {
      const w = await shownWorld()
      w.link.lose({ planned: false, restarts: true })
      await settle()

      // 9 went with a keeper the new host could not take back; the host has no row for 7.
      const second = new FakeConnection()
        .answer('session:list', () => [row({ id: 8, status: 'exited', exitCode: 0 })])
        .answer('session:endings', ({ ids }) =>
          ids.flatMap((id) =>
            id === 9 ? [{ id, status: 'lost' as const, endedAt: null, durationMs: null, exitCode: null }] : []
          )
        )
      await w.link.reconnect(second)
      await settle()
      expect(w.exits.map((record) => [record.id, record.status, record.exitCode])).toEqual([
        [7, 'lost', null],
        [9, 'lost', null]
      ])
    })

    it('leaves a session the host says still runs, though its list did not name it, for the next list to carry', async () => {
      const w = await shownWorld()
      w.link.lose({ planned: false, restarts: false })
      await settle()

      // 7 was listed late; 9 exited by itself.
      const second = new FakeConnection()
        .answer('session:list', () => [row({ id: 8, status: 'exited', exitCode: 0 })])
        .answer('session:endings', ({ ids }) =>
          ids.map((id) =>
            id === 7
              ? { id, status: 'running' as const, endedAt: null, durationMs: null, exitCode: null }
              : { id, status: 'exited' as const, endedAt: '2026-10-29T10:07:00.000Z', durationMs: 1, exitCode: 0 }
          )
        )
      await w.link.reconnect(second)
      await settle()

      expect(w.exits.map((record) => [record.id, record.status])).toEqual([[9, 'exited']])
      const listed = await ask(w.adapters, 'session:list')
      expect(listed.find((record) => record.id === 7)?.status).toBe('running')
    })

    it('shows a session lost when the host says so while it stays connected, its keeper gone', async () => {
      const w = await shownWorld()

      w.first.push('session:exit', row({ id: 9, cwd: '/work dir/api', status: 'lost' }))

      expect(w.exits.map((record) => [record.id, record.status, record.cwd])).toEqual([[9, 'lost', '/work dir/api']])
      expect(w.streams[1]!.closed).toBe(true)
      const listed = await ask(w.adapters, 'session:list')
      expect(listed.find((record) => record.id === 9)?.status).toBe('lost')
    })

    it('marks nothing lost when the host was stopped on purpose', async () => {
      const w = await shownWorld()

      w.link.lose({ planned: true, restarts: false })
      await settle()

      expect(w.exits).toEqual([])
      const listed = await ask(w.adapters, 'session:list')
      expect(listed.filter((record) => record.status === 'lost')).toEqual([])
    })

    /** How main's link says a Restart host to update ended the connection (`desktop.ts` `howEnded`). */
    const RESTART_END = { planned: true, restarts: true, restarting: true }

    it('S12: after Restart host to update, keeps every session running in its tab and takes it back from the new host on a new stream that starts with its screen, resuming nothing', async () => {
      const w = await shownWorld()
      w.link.lose(RESTART_END)
      await settle()
      // While the old host exits and the new one starts, nothing is said to have ended.
      expect(w.exits).toEqual([])

      // The carried floti's host took the keeper back: the same ids, still running.
      const second = new FakeConnection()
        .answer('session:list', () => [
          row({ id: 7 }),
          row({ id: 8, status: 'exited', exitCode: 0 }),
          row({ id: 9, cwd: '/work dir/api' })
        ])
        .answer('session:restorable', () => null)
      const data = hear(w.adapters, 'session:data')
      await w.link.reconnect(second)
      await settle()

      expect(w.exits).toEqual([])
      const seven = second.streamsFor('session:data', 7)
      const nine = second.streamsFor('session:data', 9)
      expect([seven.length, nine.length]).toEqual([1, 1])
      seven[0]!.send('\x1bcYou said: sketch\r\ntick 12')
      nine[0]!.send('\x1bcapi ready')
      expect(data).toEqual([
        { id: 7, data: '\x1bcYou said: sketch\r\ntick 12' },
        { id: 9, data: '\x1bcapi ready' }
      ])
      send(w.adapters, 'session:input', { id: 9, data: 'go\r' })
      expect(nine[0]!.text()).toBe('go\r')
      await expect(ask(w.adapters, 'session:restorable')).resolves.toBeNull()
      expect(second.payloads('session:restore')).toEqual([])
      expect(second.payloads('session:launch')).toEqual([])
      expect(second.payloads('history:resume')).toEqual([])
    })

    it('S13: after a confirmed Restart host to update whose keeper the new host could not take back, says each session ended as lost and hands the window the new host’s offer of them', async () => {
      const w = await shownWorld()
      w.link.lose(RESTART_END)
      await settle()

      // The new host ended the keeper it does not speak to, and offers its sessions back once.
      const lost = (id: number, cwd: string) => row({ id, cwd, status: 'lost' })
      const offered = (id: number, name: string, cwd: string): P.RestoreOffer['sessions'][number] => ({
        id,
        name,
        cwd,
        branch: 'main',
        profile: null,
        profileGone: false,
        lastAt: null,
        blocked: null
      })
      const second = new FakeConnection()
        .answer('session:list', () => [lost(7, '/work dir/app'), row({ id: 8, status: 'exited', exitCode: 0 }), lost(9, '/work dir/api')])
        .answer('session:restorable', () => ({
          sessions: [offered(7, 'app', '/work dir/app'), offered(9, 'app', '/work dir/api')],
          elsewhere: 0,
          lostAt: 1_761_560_100_000
        }))
      await w.link.reconnect(second)
      await settle()

      expect(w.exits.map((record) => [record.id, record.status])).toEqual([
        [7, 'lost'],
        [9, 'lost']
      ])
      expect(second.streams).toEqual([])
      const offer = await ask(w.adapters, 'session:restorable')
      expect(offer?.sessions.map((session) => [session.id, session.cwd])).toEqual([
        [7, '/work dir/app'],
        [9, '/work dir/api']
      ])
      // With the moment the host found them lost, which History's Stopped group is headed by.
      expect(offer?.lostAt).toBe(1_761_560_100_000)
      // Offered, not reopened: the user answers the offer.
      expect(second.payloads('session:restore')).toEqual([])
    })
  })

  describe('when this PC’s host refused the window and Restart host to update replaced it', () => {
    /**
     * A window that opened while a protocol-1.x host refused it, its saved
     * layout naming 7 and 9, and the link that connects once `carried` is
     * set: the carried floti's host, after the old one was ended.
     */
    function refusedWorld() {
      let carried: FakeConnection | null = null
      let attempt: Promise<HostConnection> | null = null
      const listeners: Array<(connection: HostConnection) => void> = []
      const link = {
        connection(): Promise<HostConnection> {
          const reached = carried
          if (reached === null) {
            return Promise.reject(
              new HostRefusedError('This client speaks Floti protocol 2.0 and the host speaks 1.4.', {
                host: { major: 1, minor: 4 },
                client: { major: 2, minor: 0 },
                update: 'host'
              })
            )
          }
          attempt ??= Promise.resolve().then(() => {
            for (const listener of listeners) listener(reached.asConnection())
            return reached.asConnection()
          })
          return attempt
        },
        onConnected: (listener: (connection: HostConnection) => void) => {
          listeners.push(listener)
        },
        onEnded: () => undefined
      }
      const { own } = ownBridge()
      const adapters = createSessionsAdapters({
        link,
        own,
        front: { focused: () => true, onChange: () => undefined },
        shelf: null
      })
      return {
        adapters,
        link,
        replace: async (next: FakeConnection) => {
          carried = next
          await link.connection()
          await settle()
        }
      }
    }

    it('S15: carries the terminal of each session its layout names on the carried host, with its screen, and resumes nothing, when that host took the keeper back', async () => {
      const w = refusedWorld()
      await expect(ask(w.adapters, 'session:list')).rejects.toThrow(/1\.4/)
      w.adapters.show([7, 9])
      await expect(ask(w.adapters, 'session:restorable')).rejects.toThrow(/1\.4/)

      const carried = new FakeConnection()
        .answer('session:list', () => [row({ id: 7 }), row({ id: 9, cwd: '/work dir/api' })])
        .answer('session:restorable', () => null)
      const data = hear(w.adapters, 'session:data')
      await w.replace(carried)

      const listed = await ask(w.adapters, 'session:list')
      expect(listed.map((record) => [record.id, record.status])).toEqual([
        [7, 'running'],
        [9, 'running']
      ])
      const seven = carried.streamsFor('session:data', 7)
      expect([seven.length, carried.streamsFor('session:data', 9).length]).toEqual([1, 1])
      seven[0]!.send('\x1bcYou said: sketch\r\ntick 12')
      expect(data).toEqual([{ id: 7, data: '\x1bcYou said: sketch\r\ntick 12' }])
      send(w.adapters, 'session:input', { id: 7, data: 'carry on\r' })
      expect(seven[0]!.text()).toBe('carry on\r')
      await expect(ask(w.adapters, 'session:restorable')).resolves.toBeNull()
      expect(carried.payloads('session:restore')).toEqual([])
      expect(carried.payloads('history:resume')).toEqual([])
    })

    it('S15: opens each shell its tabs asked for while refused on the carried host once it connects', async () => {
      const w = refusedWorld()
      const data = hear(w.adapters, 'pterm:data')
      // A folder's shell and a terminal tab's, mounted while the 1.x host refused the window.
      const folder = ask(w.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24 })
      const tab = ask(w.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })
      await settle()

      let next = 3
      const carried = new FakeConnection()
        .answer('session:list', () => [])
        .answer('pterm:open', () => ({ id: next++, shell: 'pwsh', requested: null, problem: null }))
      await w.replace(carried)
      await settle()

      await expect(folder).resolves.toEqual({ id: 3, shell: 'pwsh', requested: null, problem: null })
      await expect(tab).resolves.toEqual({ id: 4, shell: 'pwsh', requested: null, problem: null })
      expect(carried.payloads('pterm:open')).toEqual([
        { path: '/work dir/app', cols: 80, rows: 24, shell: null, separate: true },
        { path: '/work dir/app', cols: 80, rows: 24, shell: null, separate: true }
      ])
      const three = carried.streamsFor('pterm:data', 3)
      expect([three.length, carried.streamsFor('pterm:data', 4).length]).toEqual([1, 1])
      three[0]!.send('PS> ')
      expect(data).toEqual([{ id: 3, data: 'PS> ' }])
      send(w.adapters, 'pterm:input', { id: 3, data: '\r' })
      expect(three[0]!.text()).toBe('\r')
    })

    it('S15: hands the window the carried host’s offer of each session whose keeper it could not take back, and carries none of them', async () => {
      const w = refusedWorld()
      await expect(ask(w.adapters, 'session:list')).rejects.toThrow(/1\.4/)
      w.adapters.show([7, 9])

      const offered = (id: number, cwd: string): P.RestoreOffer['sessions'][number] => ({
        id,
        name: 'app',
        cwd,
        branch: 'main',
        profile: null,
        profileGone: false,
        lastAt: null,
        blocked: null
      })
      const carried = new FakeConnection()
        .answer('session:list', () => [
          row({ id: 7, status: 'lost' }),
          row({ id: 9, cwd: '/work dir/api', status: 'lost' })
        ])
        .answer('session:restorable', () => ({
          sessions: [offered(7, '/work dir/app'), offered(9, '/work dir/api')],
          elsewhere: 0
        }))
      await w.replace(carried)

      expect(carried.streams).toEqual([])
      const offer = await ask(w.adapters, 'session:restorable')
      expect(offer?.sessions.map((session) => [session.id, session.cwd])).toEqual([
        [7, '/work dir/app'],
        [9, '/work dir/api']
      ])
      // Offered, each to come back in its own tab when the user answers; never through History.
      expect(carried.payloads('session:restore')).toEqual([])
      expect(carried.payloads('history:resume')).toEqual([])
    })
  })
})

/** A host's plain terminal of this device's. */
const listed = (id: number, fields: Partial<P.PlainTerminal> = {}): P.PlainTerminal => ({
  id,
  folder: '/work dir/app',
  shell: 'bash',
  title: null,
  running: [],
  startedAtMs: 1000 + id,
  openedBy: { fingerprint: 'mine', name: 'Desk', phone: false },
  ...fields
})

describe('plain terminals over the window’s own connection', () => {
  it('opens a folder’s shell on the host, carries it, resizes it and closes it there', async () => {
    const connection = new FakeConnection().answer('pterm:open', () => ({ id: 3, shell: 'pwsh', requested: null, problem: null }))
    const { adapters } = world({ connection })
    const data = hear(adapters, 'pterm:data')
    await expect(ask(adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24 })).resolves.toEqual({
      id: 3,
      shell: 'pwsh',
      requested: null,
      problem: null
    })
    expect(connection.payloads('pterm:open')).toEqual([
      { path: '/work dir/app', cols: 80, rows: 24, shell: null, separate: true }
    ])
    connection.streamsFor('pterm:data', 3)[0]?.send('PS> ')
    expect(data).toEqual([{ id: 3, data: 'PS> ' }])
    send(adapters, 'pterm:resize', { id: 3, cols: 90, rows: 20 })
    await ask(adapters, 'pterm:close', { id: 3 })
    expect(connection.payloads('pterm:resize')).toEqual([{ id: 3, cols: 90, rows: 20 }])
    expect(connection.payloads('pterm:close')).toEqual([{ id: 3 }])
  })

  it('asks the host whether a typed shell path is a shell, and answers what it says', async () => {
    const alias = 'C:\\Users\\someone\\AppData\\Local\\Microsoft\\WindowsApps\\pwsh.exe'
    const kept = { path: alias, name: 'pwsh.exe', label: 'PowerShell 7', args: ['-NoLogo'] }
    const connection = new FakeConnection().answer('pterm:checkShell', ({ path }: { path: string }) =>
      path === alias ? { shell: kept, problem: null } : { shell: null, problem: `Nothing is at ${path}.` }
    )
    const { adapters } = world({ connection })

    await expect(ask(adapters, 'pterm:checkShell', { path: alias })).resolves.toEqual({ shell: kept, problem: null })
    await expect(ask(adapters, 'pterm:checkShell', { path: 'D:\\gone\\nu.exe' })).resolves.toEqual({
      shell: null,
      problem: 'Nothing is at D:\\gone\\nu.exe.'
    })
    expect(connection.payloads('pterm:checkShell')).toEqual([{ path: alias }, { path: 'D:\\gone\\nu.exe' }])
  })

  it('gives a page that has just loaded its terminal tabs’ shells back, one each, then opens new ones', async () => {
    let next = 20
    const opening = () => new FakeConnection().answer('pterm:open', () => ({ id: next++, shell: 'bash', requested: null, problem: null }))
    const shelf: Shelf = { text: null }
    const before = world({ connection: opening(), shelf })
    await ask(before.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })
    await ask(before.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })
    before.connection.snapshot('pterm:list', [listed(20), listed(21)])

    // The page reloads: a new adapter on a new connection, the same session storage.
    const after = world({ connection: opening(), shelf })
    await ask(after.adapters, 'session:list')
    after.connection.snapshot('pterm:list', [listed(20), listed(21)])
    const first = await ask(after.adapters, 'pterm:open', { path: '/WORK DIR/app', cols: 80, rows: 24, separate: true })
    const second = await ask(after.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })
    const third = await ask(after.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })
    expect([first.id, second.id, third.id]).toEqual([20, 21, 22])
    expect(after.connection.payloads('pterm:open')).toHaveLength(1)
    expect(after.connection.streamsFor('pterm:data', 20)).toHaveLength(1)
  })

  it('gives a page no shell that has its last one’s number after the host started anew', async () => {
    const opening = (id: number) => new FakeConnection().answer('pterm:open', () => ({ id, shell: 'bash', requested: null, problem: null }))
    const shelf: Shelf = { text: null }
    const before = world({ connection: opening(1), shelf })
    await ask(before.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })
    before.connection.snapshot('pterm:list', [listed(1)])

    const after = world({ connection: opening(2), shelf })
    await ask(after.adapters, 'session:list')
    after.connection.snapshot('pterm:list', [listed(1, { startedAtMs: 9000 })])
    await expect(ask(after.adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })).resolves.toMatchObject({ id: 2 })
    expect(after.connection.streamsFor('pterm:data', 1)).toHaveLength(0)
  })

  /** A host with one terminal a phone opened. */
  const theirs: P.PlainTerminal = {
    id: 9,
    folder: '/work dir/app',
    shell: 'bash',
    title: null,
    running: ['node'],
    startedAtMs: 1,
    openedBy: { fingerprint: 'phone', name: 'Pixel', phone: true }
  }

  it('joins a terminal another device opened, and leaves it running with the size it took given back', async () => {
    const { adapters, connection } = world()
    await ask(adapters, 'session:list')
    connection.snapshot('pterm:list', [theirs])
    expect(adapters.terminals()).toMatchObject({ open: [theirs], here: new Set() })

    await expect(ask(adapters, 'pterm:open', { path: theirs.folder, cols: 80, rows: 24, separate: true, join: { id: 9, startedAtMs: 1 } })).resolves.toMatchObject({ id: 9, shell: 'bash' })
    expect(connection.payloads('pterm:open')).toEqual([])
    expect(connection.streamsFor('pterm:data', 9)).toHaveLength(1)
    expect(adapters.terminals().here).toEqual(new Set([9]))

    send(adapters, 'pterm:takeSize', { id: 9, cols: 80, rows: 24 })
    await ask(adapters, 'pterm:close', { id: 9, keep: true })
    expect(connection.payloads('pterm:giveSize')).toEqual([{ id: 9 }])
    expect(connection.payloads('pterm:close')).toEqual([])
    expect(connection.streamsFor('pterm:data', 9)[0]?.closed).toBe(true)
    expect(adapters.terminals().here).toEqual(new Set())
  })

  it('waits for the host’s list before it joins, and joins none that has ended', async () => {
    const { adapters, connection } = world()
    const joining = ask(adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true, join: { id: 4, startedAtMs: 1 } })
    await settle()
    connection.snapshot('pterm:list', [theirs])
    await expect(joining).rejects.toThrow('has ended')
    expect(connection.streamsFor('pterm:data', 4)).toHaveLength(0)

    // The number is there, and is another terminal's: one that started since, or one with no start to tell by.
    for (const startedAtMs of [2, null]) {
      connection.snapshot('pterm:list', [{ ...theirs, startedAtMs }])
      const other = ask(adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true, join: { id: 9, startedAtMs: 1 } })
      await expect(other).rejects.toThrow('has ended')
    }
    expect(connection.streamsFor('pterm:data', 9)).toHaveLength(0)
  })

  it('gives the project’s page a shell this window opened for it, never the one a phone has in the folder', async () => {
    const { adapters, connection } = world()
    // Asked for the folder's, a host answers whichever shell is open there.
    connection.answer('pterm:open', ({ separate }) => ({ id: separate ? 10 : 9, shell: 'bash', requested: null, problem: null }))
    await ask(adapters, 'session:list')
    connection.snapshot('pterm:list', [theirs])
    const page = { path: theirs.folder, cols: 80, rows: 24 }
    await expect(ask(adapters, 'pterm:open', page)).resolves.toMatchObject({ id: 10 })
    expect(adapters.terminals().here).toEqual(new Set([10]))
    // Asked again, as for a page drawn anew, it is the same one.
    await expect(ask(adapters, 'pterm:open', page)).resolves.toMatchObject({ id: 10 })
    expect(connection.payloads('pterm:open')).toHaveLength(1)
  })

  it('joins a tab’s terminal on a host that is not connected yet once it is', async () => {
    const connection = new FakeConnection().answer('session:list', () => [])
    const listeners: Array<(connection: HostConnection) => void> = []
    let up = false
    const adapters = createSessionsAdapters({
      link: {
        connection: () => (up ? Promise.resolve(connection.asConnection()) : Promise.reject(new Error(UNREACHABLE))),
        onConnected: (listener) => listeners.push(listener)
      },
      own: ownBridge().own,
      front: { focused: () => true, onChange: () => undefined },
      shelf: null
    })
    const joining = ask(adapters, 'pterm:open', { path: theirs.folder, cols: 80, rows: 24, separate: true, join: { id: 9, startedAtMs: 1 } })
    await settle()
    up = true
    for (const listener of listeners) listener(connection.asConnection())
    await settle()
    connection.snapshot('pterm:list', [theirs])
    await expect(joining).resolves.toMatchObject({ id: 9 })
    expect(connection.streamsFor('pterm:data', 9)).toHaveLength(1)
  })

  it('tells the window when the host’s shell exits, and forgets it', async () => {
    const connection = new FakeConnection().answer('pterm:open', () => ({ id: 3, shell: 'pwsh', requested: null, problem: null }))
    const { adapters } = world({ connection })
    const exits = hear(adapters, 'pterm:exit')
    await ask(adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24 })
    connection.push('pterm:exit', { id: 3, exitCode: 0 })
    connection.push('pterm:exit', { id: 3, exitCode: 0 })
    expect(exits).toEqual([{ id: 3, exitCode: 0 }])
    expect(connection.streamsFor('pterm:data', 3)[0]?.closed).toBe(true)
  })

  describe('when the host connection ends', () => {
    /** A folder's shell and a terminal tab's shell, open over a link the test ends. */
    async function shellWorld() {
      let next = 3
      const first = new FakeConnection()
        .answer('session:list', () => [])
        .answer('pterm:open', () => ({ id: next++, shell: 'pwsh', requested: null, problem: null }))
      const link = reconnectingReach(first)
      const { own } = ownBridge()
      const shelf: Shelf = { text: null }
      const adapters = createSessionsAdapters({
        link,
        own,
        front: { focused: () => true, onChange: () => undefined },
        shelf: {
          read: () => shelf.text,
          write: (text) => {
            shelf.text = text
          }
        }
      })
      const exits = hear(adapters, 'pterm:exit')
      await ask(adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24 })
      await ask(adapters, 'pterm:open', { path: '/work dir/app', cols: 80, rows: 24, separate: true })
      first.snapshot('pterm:list', [listed(3), listed(4)])
      const streams = [first.streamsFor('pterm:data', 3)[0]!, first.streamsFor('pterm:data', 4)[0]!]
      return { first, link, adapters, exits, streams, shelf }
    }

    /** What a reload finds of both shells. */
    const both = {
      version: 1,
      shells: [
        { id: 3, path: '/work dir/app', shell: 'pwsh', separate: false, startedAtMs: 1003 },
        { id: 4, path: '/work dir/app', shell: 'pwsh', separate: true, startedAtMs: 1004 }
      ]
    }

    it('keeps every shell, for a reload as well, with keys going nowhere while the host is gone', async () => {
      const w = await shellWorld()

      w.link.lose({ planned: false, restarts: true })
      await settle()

      expect(w.exits).toEqual([])
      expect(JSON.parse(w.shelf.text ?? '{}')).toEqual(both)
      send(w.adapters, 'pterm:input', { id: 3, data: 'ls\r' })
      expect(w.streams[0]!.text()).toBe('')
    })

    it('reattaches each shell the new host still has, typed into and closed there, and says lost only of one it does not have', async () => {
      const w = await shellWorld()
      w.link.lose({ planned: false, restarts: true })
      await settle()

      const second = new FakeConnection().answer('session:list', () => [])
      await w.link.reconnect(second)
      await settle()
      second.snapshot('pterm:list', [listed(3), listed(4)])

      const three = second.streamsFor('pterm:data', 3)
      const four = second.streamsFor('pterm:data', 4)
      expect([three.length, four.length]).toEqual([1, 1])
      // 3 is still running in the keeper: its redraw comes, then it takes keys.
      three[0]!.send('\x1bcPS> ')
      send(w.adapters, 'pterm:input', { id: 3, data: 'ls\r' })
      expect(three[0]!.text()).toBe('ls\r')
      // 4 went as it was listed: the host refuses the stream, and the shell is lost.
      four[0]!.end('Terminal 4 is not open on this host.')
      expect(w.exits).toEqual([{ id: 4, exitCode: null, lost: true }])
      expect(JSON.parse(w.shelf.text ?? '{}')).toEqual({ version: 1, shells: [both.shells[0]] })

      await ask(w.adapters, 'pterm:close', { id: 3 })
      expect(second.payloads('pterm:close')).toEqual([{ id: 3 }])
      expect(second.payloads('pterm:open')).toEqual([])
    })

    it('touches no shell that has the number of one it had, and says its own are lost', async () => {
      const w = await shellWorld()
      w.link.lose({ planned: false, restarts: true })
      await settle()
      const second = new FakeConnection().answer('session:list', () => [])
      await w.link.reconnect(second)
      await settle()

      // Until the host says which shells it has, nothing reaches one by its number.
      send(w.adapters, 'pterm:input', { id: 4, data: 'rm notes\r' })
      send(w.adapters, 'pterm:resize', { id: 4, cols: 90, rows: 20 })
      send(w.adapters, 'pterm:takeSize', { id: 4, cols: 90, rows: 20 })
      const closing = ask(w.adapters, 'pterm:close', { id: 3 })
      expect(second.streams).toEqual([])
      second.snapshot('pterm:list', [listed(3, { startedAtMs: 9000 }), listed(4, { startedAtMs: 9001 })])
      await closing
      expect(w.exits).toEqual([{ id: 4, exitCode: null, lost: true }])
      expect(second.streams).toEqual([])
      for (const channel of ['pterm:close', 'pterm:resize', 'pterm:takeSize']) expect(second.payloads(channel)).toEqual([])
      expect(w.adapters.terminals().here).toEqual(new Set())
    })

    it('carries on a shell whose start an older keeper did not keep, and none in another folder or on a host that cannot say', async () => {
      const w = await shellWorld()
      w.link.lose({ planned: true, restarts: true, restarting: true })
      const second = new FakeConnection().answer('session:list', () => [])
      await w.link.reconnect(second)
      await settle()
      second.snapshot('pterm:list', [listed(3, { startedAtMs: null }), listed(4, { startedAtMs: null, folder: '/other' })])
      expect(second.streams.map((stream) => (stream.params as { id: number }).id)).toEqual([3])
      expect(w.exits).toEqual([{ id: 4, exitCode: null, lost: true }])

      const old = new FakeConnection().answer('session:list', () => [])
      await w.link.reconnect(old)
      await settle()
      old.subscriptions.get('pterm:list')?.error?.(new Error('This host has no pterm:list.'))
      expect(old.streams).toEqual([])
      expect(w.exits).toHaveLength(2)
    })

    it('sends the new host the size each shell’s terminal asked for while there was no host, as its stream opens again', async () => {
      const w = await shellWorld()
      send(w.adapters, 'pterm:resize', { id: 3, cols: 100, rows: 30 })
      w.link.lose({ planned: false, restarts: true })
      await settle()

      send(w.adapters, 'pterm:resize', { id: 4, cols: 132, rows: 50 })
      expect(w.first.payloads('pterm:resize')).toEqual([{ id: 3, cols: 100, rows: 30 }])
      const second = new FakeConnection().answer('session:list', () => [])
      await w.link.reconnect(second)
      await settle()
      second.snapshot('pterm:list', [listed(3), listed(4)])

      expect(second.streamsFor('pterm:data', 3)).toHaveLength(1)
      expect(second.streamsFor('pterm:data', 4)).toHaveLength(1)
      expect(second.payloads('pterm:resize')).toEqual([
        { id: 3, cols: 100, rows: 30 },
        { id: 4, cols: 132, rows: 50 }
      ])
    })

    it('ends no shell when the host was stopped on purpose', async () => {
      const w = await shellWorld()

      w.link.lose({ planned: true, restarts: false })
      await settle()

      expect(w.exits).toEqual([])
    })

    it('S12: after Restart host to update, reattaches each shell the new host took back from the keeper, with its screen, and ends none', async () => {
      const w = await shellWorld()
      w.link.lose({ planned: true, restarts: true, restarting: true })
      await settle()
      expect(w.exits).toEqual([])

      const second = new FakeConnection().answer('session:list', () => [])
      const data = hear(w.adapters, 'pterm:data')
      await w.link.reconnect(second)
      await settle()
      second.snapshot('pterm:list', [listed(3), listed(4)])

      const three = second.streamsFor('pterm:data', 3)
      const four = second.streamsFor('pterm:data', 4)
      expect([three.length, four.length]).toEqual([1, 1])
      three[0]!.send('\x1bcPS> ls')
      four[0]!.send('\x1bcPS> ')
      expect(data).toEqual([
        { id: 3, data: '\x1bcPS> ls' },
        { id: 4, data: '\x1bcPS> ' }
      ])
      send(w.adapters, 'pterm:input', { id: 4, data: 'git status\r' })
      expect(four[0]!.text()).toBe('git status\r')
      expect(w.exits).toEqual([])
      expect(JSON.parse(w.shelf.text ?? '{}')).toEqual(both)
      expect(second.payloads('pterm:open')).toEqual([])
    })
  })
})

describe('actions while this PC’s host cannot be used', () => {
  function unusableWorld() {
    const connection = new FakeConnection()
      .answer('session:list', () => [])
      .answer('session:start', () => row())
      .answer('session:restore', () => ({ restored: [], failed: [] }))
    const link = unusableReach(connection, HOST_UNUSABLE_FOR_ACTIONS)
    const bridge = ownBridge()
    const adapters = createSessionsAdapters({
      link,
      own: bridge.own,
      front: { focused: () => true, onChange: () => undefined },
      shelf: null
    })
    return { connection, link, adapters }
  }

  it('a launch fails at once with the short sentence, sends nothing, and launches once the host can be used', async () => {
    const w = unusableWorld()
    await expect(ask(w.adapters, 'session:start', { cwd: '/work dir/alpha', cols: 80, rows: 24 })).rejects.toThrow(
      HOST_UNUSABLE_FOR_ACTIONS
    )
    expect(w.connection.payloads('session:start')).toEqual([])
    w.link.makeUsable()
    await expect(ask(w.adapters, 'session:start', { cwd: '/work dir/alpha', cols: 80, rows: 24 })).resolves.toMatchObject({
      id: row().id
    })
  })

  it('a Restore pressed fails at once with the short sentence, and restores once the host can be used', async () => {
    const w = unusableWorld()
    await expect(ask(w.adapters, 'session:restore', { sessions: [{ id: 4, cols: 80, rows: 24 }] })).rejects.toThrow(
      HOST_UNUSABLE_FOR_ACTIONS
    )
    expect(w.connection.payloads('session:restore')).toEqual([])
    w.link.makeUsable()
    await expect(ask(w.adapters, 'session:restore', { sessions: [{ id: 4, cols: 80, rows: 24 }] })).resolves.toEqual({
      restored: [],
      failed: []
    })
  })
})
