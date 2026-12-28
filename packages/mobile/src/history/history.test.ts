import { expect, test, vi } from 'vitest'
import type { HistoryQuery, HistorySession } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../runtime/store'
import { FakeClock, LOST, settle, START, UNREACHABLE } from '../runtime/testkit'
import { type ChannelListener, type HostRuntime, type HostSessions, type HostState, RequestFailed } from '../runtime/types'
import { Conversation } from '../../../core/src/chat/conversation'
import { HistoryList, PAUSE, STEPS } from './list'
import { agoOf, byDay, dayOf, type PastSession, pastOf, piecesOf } from './past'
import { readPast } from './reading'

const recorded = (id: string, lastAt: number, more: Partial<HistorySession> = {}) =>
  ({ sessionId: id, backend: 'codex', project: '/work/site', lastAt, title: `Session ${id}`, label: null, match: null, ...more }) as HistorySession

/** `count` sessions a second apart, the newest first and at `from`. */
const many = (name: string, count: number, from: number, step = 1_000) =>
  Array.from({ length: count }, (_, index) => recorded(`${name}${index}`, from - index * step))

const online = (): HostState => ({ state: 'online', welcome: {} }) as unknown as HostState

/** One host, whose every answer the test gives. */
class FakeHost {
  readonly state = new Cell<HostState>(online())
  readonly sessions = new Cell<HostSessions>({ list: [], asOf: null })
  readonly asked: { query: HistoryQuery; reply: (response: unknown) => Promise<void>; answer: (sessions: HistorySession[], total?: number) => Promise<void>; fail: (error: Error) => Promise<void> }[] = []
  behind = 0
  listener: ChannelListener<'history:changed'> | null = null

  constructor(readonly id: string) {}

  ahead = () => this.behind

  request = (_channel: string, query: HistoryQuery) =>
    new Promise((resolve, reject) =>
      this.asked.push({
        query,
        answer: (sessions, total = sessions.length) => {
          resolve({ sessions, total, tookMs: 1 })
          return settle()
        },
        reply: (response) => {
          resolve(response)
          return settle()
        },
        fail: (error) => {
          reject(error)
          return settle()
        }
      })
    )

  subscribe = (_channel: string, _key: null, listener: ChannelListener<'history:changed'>) => {
    this.listener = listener
    return { unsubscribe: () => (this.listener = null) }
  }

  running(...conversations: string[]): void {
    this.sessions.set({ list: conversations.map((conversationId) => ({ conversationId })), asOf: START } as unknown as HostSessions)
  }

  /** The oldest request that has no answer yet. */
  next() {
    const next = this.asked.shift()
    if (!next) throw new Error(`${this.id} was asked for nothing`)
    return next
  }
}

function opened(...ids: string[]) {
  const hosts = ids.map((id) => new FakeHost(id))
  const clock = new FakeClock()
  const list = new HistoryList(new Cell(hosts as unknown as HostRuntime[]), clock)
  const close = list.open()
  const ids_ = () => list.view.get().sessions.map(({ conversationId }) => conversationId)
  const [first, second] = hosts
  return { list, clock, close, shown: ids_, first: first as FakeHost, second: second as FakeHost }
}

const offline = () => new RequestFailed('offline', null, 'gone')
const refused = () => new RequestFailed('refused', 'internal', 'the store is busy')

test('the list asks for a screenful of what can be resumed, and shows every host’s as one, the newest first', async () => {
  const { list, first, second, shown } = opened('juniper', 'kestrel')
  const { query, answer } = first.next()
  expect(query).toMatchObject({ resumableOnly: true, topLevel: true, limit: STEPS[0], search: null })
  expect(list.view.get().loading).toBe(true)
  await answer([recorded('a', 50), recorded('b', 20)])
  expect(shown()).toEqual(['a', 'b'])
  expect(list.view.get().loading).toBe(true)
  // Its clock is behind the phone's.
  second.behind = 10
  await second.next().answer([recorded('c', 30)])
  expect(shown()).toEqual(['a', 'c', 'b'])
  expect(list.view.get()).toMatchObject({ loading: false, failed: [], away: [] })
})

test('a running session is left out, and asked for beyond the screenful', async () => {
  const { list, first, shown } = opened('juniper')
  await first.next().answer([recorded('a', 50), recorded('b', 20)])
  first.running('B')
  expect(shown()).toEqual(['a'])
  first.running('a', 'b')
  first.listener?.event({} as never)
  expect(first.next().query.limit).toBe(STEPS[0] + 2)
  first.running()
  expect(shown()).toEqual(['a', 'b'])
  expect(list.view.get().loading).toBe(false)
})

test('at the end of the list only the host whose sessions come next is asked for more, up to the last step', async () => {
  const { list, first, second, shown } = opened('juniper', 'kestrel')
  // One was busy today, and the other's go far back.
  await first.next().answer(many('j', 20, 1_000_000), 500)
  await second.next().answer(many('k', 20, 1_000_000, 40_000), 25)
  // Older ones of the first may belong between the second's.
  expect(shown().filter((id) => id.startsWith('k'))).toEqual(['k0'])
  list.more()
  list.more()
  expect(second.asked).toEqual([])
  expect(list.view.get().loadingMore).toBe(true)
  const { query, answer } = first.next()
  expect(query.limit).toBe(STEPS[1])
  expect(first.asked).toEqual([])
  await answer(many('j', 60, 1_000_000), 500)
  expect(list.view.get().loadingMore).toBe(false)
  list.more()
  await first.next().answer(many('j', 200, 1_000_000), 500)
  // The first has no more to give here, and the second's follow.
  list.more()
  expect(first.asked).toEqual([])
  expect(second.next().query.limit).toBe(STEPS[1])
})

test('a search waits for a pause, asks what was said and what is called so, and drops a stale answer', async () => {
  const { list, clock, first, shown } = opened('juniper')
  await first.next().answer([recorded('a', 50), recorded('b', 20)])
  list.type('tim')
  await clock.step(PAUSE - 1)
  list.type('time')
  await clock.step(PAUSE - 1)
  expect(first.asked).toEqual([])
  await clock.step(1)
  const stale = [first.next(), first.next()]
  expect(stale.map(({ query }) => [query.search, query.scope])).toEqual([['time', 'messages'], ['time', 'prompts']])
  expect(list.view.get()).toMatchObject({ search: 'time', sessions: [], loading: true })
  list.type(' timeout ')
  await clock.step(PAUSE)
  const [said, called] = [first.next(), first.next()]
  await stale[0]?.answer([recorded('x', 90)])
  expect(shown()).toEqual([])
  await called.answer([recorded('b', 20, { match: 'typed timeout' }), recorded('c', 10)])
  await said.answer([recorded('b', 20, { matches: [{ uuid: 'u', at: 1, text: 'a timeout' }] })])
  expect(list.view.get().sessions.map(({ conversationId, line }) => [conversationId, line])).toEqual([['b', 'a timeout'], ['c', null]])
  // The list is there at once when the search is emptied.
  list.type('')
  expect(shown()).toEqual(['a', 'b'])
  expect(first.asked).toEqual([])
})

test('a host that could not look is said, and asked again', async () => {
  const { list, first, second, shown } = opened('juniper', 'kestrel')
  await first.next().fail(refused())
  await second.next().answer([])
  expect(list.view.get()).toMatchObject({ sessions: [], failed: ['juniper'], loading: false })
  list.retry()
  expect(second.asked).toEqual([])
  await first.next().answer([recorded('a', 50)])
  expect(shown()).toEqual(['a'])
  expect(list.view.get().failed).toEqual([])
})

test('the sessions of a host that is away are not in the list, and are asked for once it is back', async () => {
  const { list, first, second, shown } = opened('juniper', 'kestrel')
  await first.next().answer([recorded('a', 50)])
  const lost = second.next()
  await lost.fail(offline())
  // The connection that ended is not asked again.
  expect(second.asked).toEqual([])
  second.state.set({ state: 'connecting', step: 'reaching', after: LOST })
  expect(list.view.get()).toMatchObject({ loading: true, away: [] })
  second.state.set({ state: 'offline', problem: UNREACHABLE, retries: true })
  expect(list.view.get()).toMatchObject({ loading: false, away: ['kestrel'], failed: [] })
  second.state.set(online())
  await second.next().answer([recorded('b', 60)])
  expect(shown()).toEqual(['b', 'a'])
  second.state.set({ state: 'offline', problem: UNREACHABLE, retries: true })
  expect(shown()).toEqual(['a'])
})

test('a change of the history is read again once the list is looked at, and nothing after it is closed', async () => {
  const { list, close, first, shown } = opened('juniper')
  await first.next().answer([recorded('a', 50)])
  list.show(false)
  first.listener?.event({} as never)
  expect(first.asked).toEqual([])
  list.show(true)
  expect(shown()).toEqual(['a'])
  // One more change while it is asked is one more request after it.
  first.listener?.event({} as never)
  first.listener?.event({} as never)
  expect(first.asked).toHaveLength(1)
  await first.next().answer([recorded('b', 60), recorded('a', 50)])
  expect(shown()).toEqual(['b', 'a'])
  expect(first.asked).toHaveLength(1)
  close()
  expect(first.listener).toBeNull()
  await first.next().answer([])
  first.state.set(online())
  expect(first.asked).toEqual([])
})

test('what was said is read from the record of the session it was run in', () => {
  const host = new FakeHost('juniper')
  const subscribe = vi.fn(() => ({ unsubscribe }))
  const unsubscribe = vi.fn()
  const conversation = {} as Conversation
  const past = pastOf({ ...recorded('a', 5), hostSessionId: 12 }, 'juniper', 0)
  const leave = vi.fn()
  const stop = readPast({ ...host, subscribe, show: () => leave } as unknown as HostRuntime, past, conversation)
  expect(subscribe).toHaveBeenCalledWith('session:conversation', { hostSessionId: 12 }, conversation)
  expect(host.asked).toEqual([])
  stop()
  expect(unsubscribe).toHaveBeenCalled()
  expect(leave).toHaveBeenCalled()
})

test('one that Floti did not run is read from what the host kept of it, again on the next connection', async () => {
  const host = new FakeHost('juniper')
  const conversation = new Conversation({ clock: new FakeClock(), before: () => new Promise(() => {}) })
  readPast(host as unknown as HostRuntime, pastOf(recorded('a', 5), 'juniper', 0), conversation)
  await host.next().fail(offline())
  expect(host.asked).toEqual([])
  host.state.set(online())
  const message = (uuid: string, role: string, more = {}) => ({ uuid, role, at: 1, text: uuid, ...more })
  await host.next().reply({ sessionId: 'a', messages: [message('u', 'user'), message('t', 'assistant', { thinking: true }), message('r', 'assistant')] })
  const { phase, rows } = conversation.view.get()
  expect(phase).toBe('ready')
  expect(rows.map(({ key }) => key)).toEqual(['u', 't', 'r'])
  host.state.set(online())
  expect(host.asked).toEqual([])
})

test.each([
  ['nothing kept', (host: FakeHost) => host.next().reply(null)],
  ['a refusal', (host: FakeHost) => host.next().fail(refused())]
])('%s is not shown as nothing said', async (_, answer) => {
  const host = new FakeHost('juniper')
  const conversation = new Conversation({ clock: new FakeClock(), before: () => new Promise(() => {}) })
  readPast(host as unknown as HostRuntime, pastOf(recorded('a', 5), 'juniper', 0), conversation)
  await answer(host)
  expect(conversation.view.get().phase).toBe('unknown')
})

test('a session is called by the user’s name for it, then its agent’s, then what was typed', () => {
  const named = (more: Partial<HistorySession>) => pastOf(recorded('a', 5, more), 'juniper', 0).name
  expect(named({ label: 'Mine', agentTitle: 'Its own' })).toBe('Mine')
  expect(named({ agentTitle: 'Its own' })).toBe('Its own')
  expect(named({})).toBe('Session a')
})

test('sessions stand under their day, with the year for another year’s', () => {
  const now = new Date(2027, 0, 1, 9).getTime()
  const at = (year: number, month: number, day: number, hour = 12) => new Date(year, month, day, hour).getTime()
  expect(dayOf(at(2027, 0, 1, 1), now)).toBe('Today')
  expect(dayOf(now + 5_000, now)).toBe('Today')
  expect(dayOf(at(2026, 11, 31, 23), now)).toBe('Yesterday')
  expect(dayOf(at(2026, 11, 24), now)).toBe('December 24, 2026')
  expect(dayOf(at(2026, 11, 24), at(2026, 11, 26))).toBe('December 24')
  const days = byDay([at(2027, 0, 1, 8), at(2027, 0, 1, 7), at(2026, 11, 31)].map((when) => ({ at: when }) as PastSession), now)
  expect(days.map(({ title, data }) => [title, data.length])).toEqual([['Today', 2], ['Yesterday', 1]])
  expect([agoOf(now, now), agoOf(now - 18 * 60_000, now)]).toEqual(['now', '18m ago'])
})

test('a found line is cut to shortly before its word, with every word found apart', () => {
  const said = (line: string, typed: string) => piecesOf(line, typed).map(({ text, found }) => (found ? `[${text}]` : text)).join('')
  expect(said('After a timeout we send a fresh key.', 'timeout')).toBe('After a [timeout] we send a fresh key.')
  expect(said('Use cached tiles after a network timeout.', 'timeout')).toBe('Use cached tiles after a network [timeout].')
  expect(said('One line\nand another, and then we wait for the Timeout to end', 'timeout end')).toBe('…another, and then we wait for the [Timeout] to [end]')
  // A word is found by its start, and inside another only when there is no such place.
  expect(said('a retimeout and a timeouts', 'timeout')).toBe('a retimeout and a [timeout]s')
  expect(said('a retimeout', 'timeout')).toBe('a re[timeout]')
  expect(said('nothing of it', 'c++ (x')).toBe('nothing of it')
  expect(said('nothing of it', '...')).toBe('nothing of it')
})
