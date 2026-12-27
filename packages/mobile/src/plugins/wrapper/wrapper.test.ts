// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { BRIDGE } from '../runtime.generated'
import { fromBuffer, toBuffer } from './buffer'
import type { FromWrapper, ToWrapper } from './messages'
import { type AppPort, CONNECT, CRASH_GRACE_MS, HELLO, installWrapper, LOAD_GRACE_MS, SHOWN_BY_MS } from './wrapper'

const ORIGIN = 'https://tasks.h1.floti-plugin.invalid'
const OPEN: ToWrapper = {
  t: 'open',
  url: `${ORIGIN}/a.html`,
  title: 'Tasks',
  context: { plugin: 'tasks', surface: 'panel', name: 'main', params: {} },
  theme: { kind: 'dark' },
  visible: true
}

/** A message port the test holds the page's end of. */
class FakePort {
  onmessage: ((event: { data: unknown }) => void) | null = null
  readonly sent: unknown[] = []
  readonly closers: (() => void)[] = []
  closed = false
  postMessage = (message: unknown) => void this.sent.push(message)
  addEventListener = (_type: string, listener: () => void) => void this.closers.push(listener)
  close = () => void (this.closed = true)
}

function wrapper() {
  const said: FromWrapper[] = []
  const app: AppPort = { postMessage: (message) => void said.push(fromBuffer(message) as FromWrapper), onmessage: null }
  // Each test's page is a window of its own to the wrapper.
  const listeners: ((event: MessageEvent) => void)[] = []
  const win = Object.create(window, {
    addEventListener: { value: (_type: string, listener: (event: MessageEvent) => void) => listeners.push(listener) },
    navigator: { value: { userActivation: { isActive: false } } },
    document: { value: document },
    setTimeout: { value: (act: () => void, ms: number) => setTimeout(act, ms) },
    clearTimeout: { value: (timer: ReturnType<typeof setTimeout>) => clearTimeout(timer) }
  }) as Window
  installWrapper(win, app)
  const send = (message: ToWrapper) => app.onmessage?.({ data: toBuffer(message) })
  const ports: FakePort[] = []
  vi.stubGlobal(
    'MessageChannel',
    class {
      port1 = new FakePort()
      port2 = {}
      constructor() {
        ports.push(this.port1)
      }
    }
  )
  const frame = () => {
    const found = document.querySelector('iframe')
    if (!found?.contentWindow) throw new Error('there is no frame')
    return found
  }
  const greeted: unknown[] = []
  const hello = (from: { origin?: string; source?: unknown; data?: unknown; ports?: unknown[] } = {}) => {
    const source = frame().contentWindow as Window
    const ports = [{ postMessage: (message: unknown) => void greeted.push(message) }]
    for (const listener of listeners) listener({ source, origin: ORIGIN, data: { type: HELLO }, ports, ...from } as unknown as MessageEvent)
  }
  const page = () => {
    const port = ports.at(-1)
    if (!port) throw new Error('the page has no port')
    return { port, say: (data: unknown) => port.onmessage?.({ data }) }
  }
  const touch = (isActive: boolean) => void ((win.navigator.userActivation as { isActive: boolean }).isActive = isActive)
  const load = () => frame().dispatchEvent(new Event('load'))
  return { said, send, frame, hello, greeted, page, ports, touch, load }
}

beforeEach(() => vi.useFakeTimers())
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  document.body.replaceChildren()
})

describe('the wrapper page', () => {
  it('holds the page in a sandbox, once', () => {
    const { said, send, frame } = wrapper()
    expect(said).toEqual([{ t: 'ready' }])
    send(OPEN)
    send({ ...OPEN, url: 'https://other.h1.floti-plugin.invalid/' } as ToWrapper)
    expect(document.querySelectorAll('iframe')).toHaveLength(1)
    expect(frame().src).toBe(`${ORIGIN}/a.html`)
    expect(frame().getAttribute('sandbox')).toBe('allow-scripts allow-same-origin allow-forms')
    expect(frame().getAttribute('allow')).toBe('clipboard-write')
  })

  it("answers its own frame's origin alone", () => {
    const { send, hello, greeted } = wrapper()
    send(OPEN)
    hello({ origin: 'https://other.h1.floti-plugin.invalid' })
    hello({ source: window })
    hello({ data: { type: 'other' } })
    hello({ data: null })
    hello({ ports: [] })
    expect(greeted).toHaveLength(0)
    hello()
    expect(greeted).toMatchObject([{ type: CONNECT, context: { plugin: 'tasks' }, theme: { kind: 'dark' }, visible: true }])
  })

  it("connects a page that has the app's own bridge", async () => {
    const { MessageChannel } = globalThis
    const { said, send, hello } = wrapper()
    const channels: MessageChannel[] = []
    vi.stubGlobal(
      'MessageChannel',
      class extends MessageChannel {
        constructor() {
          super()
          channels.push(this)
        }
      }
    )
    send({ ...OPEN, theme: { kind: 'dark', tokens: { fg: '#fff' }, radius: 3, density: 'comfortable' } } as ToWrapper)
    const page = {
      name: '',
      location: { hostname: 'tasks' },
      document: document.implementation.createHTMLDocument(),
      addEventListener: () => undefined,
      parent: { postMessage: (data: unknown, _to: string, ports: unknown[]) => hello({ data, ports }) },
      floti: null as null | { settings: { get(): Promise<unknown> } }
    }
    new Function('window', BRIDGE)(page)
    const settings = page.floti?.settings.get()
    await vi.waitFor(() => expect(said).toContainEqual(expect.objectContaining({ t: 'call', id: 1, method: 'settings.get' })))
    send({ t: 'result', id: 1, ok: true, value: { a: 1 } })
    await expect(settings).resolves.toEqual({ a: 1 })
    for (const { port1, port2 } of channels) [port1, port2].forEach((port) => port.close())
  })

  it("passes on a call with the browser's word on the user's touch, under an id of its own", () => {
    const { said, send, hello, page, touch } = wrapper()
    send(OPEN)
    hello()
    vi.setSystemTime(5000)
    page().say({ t: 'call', id: 7, method: 'open', args: ['x'], active: true, at: 1, plugin: 'other' })
    touch(true)
    vi.setSystemTime(5700)
    page().say({ t: 'call', id: 8, method: 'open', args: ['y'] })
    expect(said.filter(({ t }) => t === 'call')).toEqual([
      { t: 'call', id: 1, method: 'open', args: ['x'], active: false, at: 5000 },
      { t: 'call', id: 2, method: 'open', args: ['y'], active: true, at: 5700 }
    ])
    send({ t: 'result', id: 2, ok: true, value: 'done' })
    send({ t: 'result', id: 2, ok: true, value: 'again' })
    expect(page().port.sent).toEqual([{ t: 'result', id: 8, ok: true, value: 'done' }])
  })

  it('passes on nothing that is not a message of the bridge', () => {
    const { said, send, hello, page } = wrapper()
    send(OPEN)
    hello()
    const before = said.length
    for (const message of [
      null,
      'call',
      { t: 'call', id: 0, method: 'a', args: [] },
      { t: 'call', id: 1.5, method: 'a', args: [] },
      { t: 'call', id: 1, method: 'a'.repeat(65), args: [] },
      { t: 'call', id: 1, method: 'a', args: {} },
      { t: 'cancel', id: 9 },
      { t: 'ready' },
      { t: 'page', state: 'ended' },
      { t: 'title', title: ' ' }
    ]) {
      page().say(message)
    }
    expect(said).toHaveLength(before)
  })

  it('calls off what a page asked that has gone, and gives the next one a port of its own', () => {
    const { said, send, hello, page, ports } = wrapper()
    send(OPEN)
    hello()
    page().say({ t: 'call', id: 1, method: 'fetch', args: [] })
    hello()
    expect(said.at(-1)).toEqual({ t: 'cancel', id: 1 })
    expect(ports[0]?.closed).toBe(true)
    send({ t: 'result', id: 1, ok: true, value: 'late' })
    expect(page().port.sent).toEqual([])
  })

  it('says when the page is shown, did not load, or ended', () => {
    const shown = wrapper()
    shown.send(OPEN)
    shown.hello()
    vi.advanceTimersByTime(SHOWN_BY_MS)
    expect(shown.said.at(-1)).toEqual({ t: 'page', state: 'shown' })
    for (const close of shown.page().port.closers) close()
    vi.advanceTimersByTime(CRASH_GRACE_MS)
    expect(shown.said.at(-1)).toEqual({ t: 'page', state: 'ended' })
    document.body.replaceChildren()

    const silent = wrapper()
    silent.send(OPEN)
    silent.load()
    vi.advanceTimersByTime(LOAD_GRACE_MS)
    expect(silent.said.at(-1)).toEqual({ t: 'page', state: 'notLoaded' })
  })

  it('keeps events for a page that has not connected', () => {
    const { send, hello, page } = wrapper()
    send(OPEN)
    send({ t: 'event', name: 'action', data: { id: 'add' } })
    hello()
    expect(page().port.sent).toEqual([{ t: 'event', name: 'action', data: { id: 'add' } }])
  })
})
