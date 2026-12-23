import { describe, expect, it } from 'vitest'
import type { PluginInfo } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../runtime/store'
import { FakeClock, HOST, settle, WELCOME } from '../runtime/testkit'
import { type HostState, RequestFailed } from '../runtime/types'
import { PageCalls, type PageOpening } from './calls'
import type { Touch } from './taps'
import type { CallAnswer } from './wrapper/messages'

const PLUGIN = {
  id: 'tasks',
  tabs: {
    view: { title: 'Item', url: 'floti-plugin://tasks/view.html', mobile: true },
    board: { title: 'Board', url: 'floti-plugin://tasks/board.html' }
  }
} as unknown as PluginInfo

const tapped = (when: number, at = when): Touch => ({ active: true, at, tapped: when })
const NO_TAP: Touch = { active: false, at: 0, tapped: 0 }

function page(plugin: PluginInfo | null = PLUGIN) {
  const state = new Cell<HostState>({ state: 'online', welcome: WELCOME })
  const clock = new FakeClock()
  const asked: { channel: string; payload: unknown; answer: (a: unknown) => void; fail: (e: Error) => void }[] = []
  const answers = new Map<number, CallAnswer>()
  const opened: PageOpening[] = []
  const links: string[] = []
  const offline = { times: 0 }
  const phone = { inFront: true, refusedAt: null as number | null }
  const calls = new PageCalls({
    host: {
      state,
      host: new Cell(HOST),
      request: ((channel: string, payload: unknown) =>
        new Promise((answer, fail) => asked.push({ channel, payload, answer, fail }))) as never
    },
    page: { hostId: HOST.id, plugin: 'tasks', surface: 'tab', name: 'view' },
    clock,
    plugin: () => plugin,
    openPage: (opening) => opened.push(opening),
    openLink: (url) => links.push(url),
    answer: (id, answer) => void answers.set(id, answer),
    offline: () => void offline.times++,
    inFront: () => phone.inFront,
    secretRefusedAt: () => phone.refusedAt,
    secretAskedAgain: () => void (phone.refusedAt = null)
  })
  return { calls, state, clock, asked, answers, opened, links, offline, phone }
}

const code = (answer: CallAnswer | undefined) => (answer && !answer.ok ? answer.code : 'ok')

describe("a page's calls", () => {
  it('go to its host under the plugin and page the app opened', async () => {
    const { calls, asked, answers } = page()
    calls.call(1, 'fetch', [{ plugin: 'other' }], NO_TAP)
    await settle()
    expect(asked[0]).toMatchObject({
      channel: 'plugins:call',
      payload: { plugin: 'tasks', surface: 'tab', method: 'fetch', args: [{ plugin: 'other' }] }
    })
    asked[0]?.answer({ ok: true, value: 7 })
    await settle()
    expect(answers.get(1)).toEqual({ ok: true, value: 7 })
  })

  it('have ids no other page’s calls have', async () => {
    const [one, two] = [page(), page()]
    one.calls.call(1, 'fetch', [], NO_TAP)
    two.calls.call(1, 'fetch', [], NO_TAP)
    await settle()
    const idOf = ({ asked }: typeof one) => (asked[0]?.payload as { callId: string }).callId
    expect(idOf(one)).not.toBe(idOf(two))
  })

  it('that are called off, or whose page is gone, are cancelled at the host and answered no more', async () => {
    const { calls, asked, answers } = page()
    calls.call(1, 'fetch', [], NO_TAP)
    calls.call(2, 'exec', [], NO_TAP)
    await settle()
    calls.cancel(1)
    calls.end()
    const ids = asked.slice(0, 2).map(({ payload }) => (payload as { callId: string }).callId)
    expect(asked.slice(2).map(({ channel, payload }) => [channel, payload])).toEqual(
      ids.map((callId) => ['plugins:cancel', { callId }])
    )
    asked[0]?.answer({ ok: true, value: 7 })
    await settle()
    expect(answers.size).toBe(0)
  })

  it('wait while the host is being reached, and say so when it is away', async () => {
    const { calls, state, asked, answers, offline } = page()
    state.set({ state: 'connecting', step: 'reaching', after: null })
    calls.call(1, 'fetch', [], NO_TAP)
    await settle()
    expect(asked).toHaveLength(0)
    state.set({ state: 'offline', problem: { kind: 'noNetwork' }, retries: true } as HostState)
    await settle()
    asked[0]?.fail(new RequestFailed('offline', null, 'the host is not connected'))
    await settle()
    expect(answers.get(1)).toEqual({ ok: false, code: 'unavailable', message: 'Not connected to studio' })
    expect(offline.times).toBe(1)
  })
})

describe('what needs a tap', () => {
  it('is refused without one, and never reaches the host', async () => {
    const { calls, asked, answers, links } = page()
    calls.call(1, 'sessions.start', [{}], NO_TAP)
    calls.call(2, 'open', ['https://example.com'], NO_TAP)
    await settle()
    expect([code(answers.get(1)), code(answers.get(2))]).toEqual(['not-allowed', 'not-allowed'])
    expect(asked).toHaveLength(0)
    expect(links).toHaveLength(0)
  })

  it('takes the tap, whichever of the two it is and even when it is refused', async () => {
    const { calls, asked, answers } = page()
    calls.call(1, 'open', ['http://example.com'], tapped(1))
    calls.call(2, 'sessions.start', [{}], tapped(1, 100))
    await settle()
    expect([code(answers.get(1)), code(answers.get(2))]).toEqual(['invalid', 'not-allowed'])
    calls.call(3, 'sessions.start', [{}], tapped(2, 200))
    await settle()
    expect(asked.map(({ channel }) => channel)).toEqual(['plugins:call'])
    expect(calls.waitsFor('sessions.start')).toBe(true)
  })

  it('is let through again by a key press later, which is no tap', async () => {
    const { calls, asked } = page()
    calls.call(1, 'sessions.start', [{}], tapped(0, 1))
    calls.call(2, 'sessions.start', [{}], tapped(0, 5001))
    calls.call(3, 'sessions.start', [{}], tapped(0, 5002))
    await settle()
    expect(asked).toHaveLength(2)
  })

  it('goes by when the page asked, however late that is heard', async () => {
    const { calls, asked } = page()
    calls.call(1, 'sessions.start', [{}], tapped(100, 110))
    // Asked in the same act, and heard after the next tap.
    calls.call(2, 'sessions.start', [{}], { active: true, at: 120, tapped: 9000 })
    await settle()
    expect(asked).toHaveLength(1)
    calls.call(3, 'sessions.start', [{}], tapped(9000, 9010))
    await settle()
    expect(asked).toHaveLength(2)
  })
})

describe('what puts something before the user', () => {
  it.each([
    ['tabs.open', ['view']],
    ['open', ['https://example.com']],
    ['sessions.start', [{}]],
    ['secrets.request', ['token']]
  ])('is refused to a page that is not in front: %s', async (method, args) => {
    const { calls, asked, answers, opened, links, phone } = page()
    phone.inFront = false
    calls.call(1, method, args, tapped(1))
    await settle()
    expect(code(answers.get(1))).toBe('not-allowed')
    expect([asked, opened, links]).toEqual([[], [], []])
    phone.inFront = true
    calls.call(2, method, args, tapped(2))
    await settle()
    expect(answers.get(2)?.ok ?? asked.length === 1).toBe(true)
  })

  it('asks for a secret unasked once, and after a no only for a new tap', async () => {
    const { calls, asked, answers, phone } = page()
    calls.call(1, 'secrets.request', ['token'], NO_TAP)
    await settle()
    expect(asked).toHaveLength(1)
    phone.refusedAt = 1000
    calls.call(2, 'secrets.request', ['token'], NO_TAP)
    calls.call(3, 'secrets.request', ['token'], tapped(900, 1100))
    expect([code(answers.get(2)), code(answers.get(3))]).toEqual(['not-allowed', 'not-allowed'])
    calls.call(4, 'secrets.request', ['token'], tapped(1200))
    await settle()
    expect(asked).toHaveLength(2)
    expect(phone.refusedAt).toBeNull()
  })
})

describe('a link', () => {
  it('opens for an https address, one a second', () => {
    const { calls, clock, answers, links } = page()
    calls.call(1, 'open', ['https://example.com/a b'], tapped(1))
    calls.call(2, 'open', ['https://example.com/2'], tapped(2))
    expect(code(answers.get(2))).toBe('busy')
    void clock.step(1000)
    calls.call(3, 'open', ['https://example.com/3'], tapped(3))
    expect(links).toEqual(['https://example.com/a%20b', 'https://example.com/3'])
  })

  it.each(['http://example.com', 'intent://x#Intent;end', 'javascript:1', 'floti://plugin/a', 'https://me:pw@example.com', 'nothing', 7, `https://example.com/${'a'.repeat(2048)}`])(
    'does not open for %s',
    (address) => {
      const { calls, answers, links } = page()
      calls.call(1, 'open', [address], tapped(1))
      expect(code(answers.get(1))).toBe('invalid')
      expect(links).toHaveLength(0)
    }
  )
})

describe('tabs.open', () => {
  it('opens a page the plugin marks for a phone, over this one', () => {
    const { calls, answers, opened } = page()
    calls.call(1, 'tabs.open', ['view', { uid: 'a', n: 1 }, { title: ' One ', preview: true }], NO_TAP)
    calls.call(2, 'tabs.open', ['view'], NO_TAP)
    expect([...answers.values()].every(({ ok }) => ok)).toBe(true)
    expect(opened).toEqual([
      { name: 'view', params: { uid: 'a', n: 1 }, title: 'One' },
      { name: 'view', params: {}, title: null }
    ])
  })

  it('refuses one it does not mark, with a sentence', () => {
    const { calls, answers, opened } = page()
    calls.call(1, 'tabs.open', ['board'], NO_TAP)
    expect(answers.get(1)).toEqual({ ok: false, code: 'not-allowed', message: 'Board doesn’t open on a phone' })
    expect(opened).toHaveLength(0)
  })

  it.each([
    ['not-declared', ['nowhere']],
    ['not-declared', ['toString']],
    ['not-declared', ['__proto__']],
    ['invalid', ['view', []]],
    ['invalid', ['view', { 'a b': 1 }]],
    ['invalid', ['view', { a: {} }]],
    ['invalid', ['view', { a: Infinity }]],
    ['invalid', ['view', { a: 'x'.repeat(513) }]],
    ['invalid', ['view', Object.fromEntries(Array.from({ length: 17 }, (_, n) => [`k${n}`, 1]))]],
    ['invalid', ['view', {}, { title: '' }]],
    ['invalid', ['view', {}, { preview: 'yes' }]]
  ])('refuses as %s: %j', (why, args) => {
    const { calls, answers, opened } = page()
    calls.call(1, 'tabs.open', args, NO_TAP)
    expect(code(answers.get(1))).toBe(why)
    expect(opened).toHaveLength(0)
  })

  it('is refused for a plugin that is not on', () => {
    const { calls, answers } = page(null)
    calls.call(1, 'tabs.open', ['view'], NO_TAP)
    expect(code(answers.get(1))).toBe('unavailable')
  })
})
