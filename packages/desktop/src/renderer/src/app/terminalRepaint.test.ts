import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { EventChannel, EventPayload } from '../../../shared/ipc'
import { createTerminal, repaintTerminals, TERMINAL_DEFAULTS, type TerminalHost } from '../terminal'
import { FakeResizeObserver, layout, Terminal, WebglAddon } from './terminal.testkit'
import { watchForRepaint } from './terminalRepaint'

vi.mock('@xterm/xterm', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-fit', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-unicode11', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-webgl', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-serialize', () => import('./terminal.testkit'))
vi.mock('@xterm/addon-web-links', () => import('./terminal.testkit'))

/**
 * A spoiled WebGL glyph atlas, which sleep or a GPU change can leave without
 * losing the GL context: every terminal in the window is drawn again with a
 * fresh one when the computer wakes or unlocks, when the page comes back from
 * hidden, and when the user asks.
 */

/** Main's side of the bridge, as far as an event goes. */
function fakeBridge(): {
  on: <K extends EventChannel>(channel: K, listener: (payload: EventPayload<K>) => void) => () => void
  emit: <K extends EventChannel>(channel: K, payload: EventPayload<K>) => void
} {
  const listeners = new Map<string, Set<(payload: unknown) => void>>()
  return {
    on: (channel, listener) => {
      const set = listeners.get(channel) ?? new Set()
      set.add(listener as (payload: unknown) => void)
      listeners.set(channel, set)
      return () => set.delete(listener as (payload: unknown) => void)
    },
    emit: (channel, payload) => {
      for (const listener of listeners.get(channel) ?? []) listener(payload)
    }
  }
}

const hosts: TerminalHost[] = []

function terminal(rows = 24): TerminalHost {
  const box = document.createElement('div')
  document.body.appendChild(box)
  const host = createTerminal(
    box,
    { cols: 80, rows, fit: false },
    {
      onInput: () => undefined,
      onResize: () => undefined,
      readClipboard: () => Promise.resolve({ text: '' }),
      writeClipboard: () => Promise.resolve('copied' as const),
      openLink: () => undefined
    },
    TERMINAL_DEFAULTS
  )
  hosts.push(host)
  return host
}

const termOf = (host: TerminalHost): Terminal => host.term as unknown as Terminal
const webglOf = (host: TerminalHost): WebglAddon => {
  const index = hosts.indexOf(host)
  const addon = WebglAddon.instances[index]
  if (addon === undefined) throw new Error('no WebGL renderer was made for it')
  return addon
}

/** Whether `host` was drawn again with a fresh atlas: cleared, then every row refreshed. */
const repainted = (host: TerminalHost, times = 1): void => {
  expect(webglOf(host).atlasClears).toBe(times)
  const full = termOf(host).refreshed.filter(([start, end]) => start === 0 && end === host.term.rows - 1)
  expect(full.length).toBeGreaterThanOrEqual(times)
}

let visibility: DocumentVisibilityState = 'visible'

beforeEach(() => {
  layout.install()
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  Terminal.instances = []
  WebglAddon.instances = []
  WebglAddon.failingLoads = 0
  visibility = 'visible'
  vi.spyOn(document, 'visibilityState', 'get').mockImplementation(() => visibility)
})

afterEach(() => {
  for (const host of hosts.splice(0)) host.dispose()
  document.body.replaceChildren()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

const becomes = (state: DocumentVisibilityState): void => {
  visibility = state
  document.dispatchEvent(new Event('visibilitychange'))
}

describe('repainting the terminals', () => {
  it('draws every terminal in the window again with a fresh atlas when the computer wakes', () => {
    const first = terminal(24)
    const second = terminal(40)
    const bridge = fakeBridge()
    const stop = watchForRepaint(bridge)

    bridge.emit('power:resumed', null)

    repainted(first)
    repainted(second)
    stop()
  })

  it('repaints when the page comes back after being hidden, and not on a visible page saying so again', () => {
    const host = terminal()
    const stop = watchForRepaint(fakeBridge())

    becomes('visible')
    expect(webglOf(host).atlasClears).toBe(0)

    becomes('hidden')
    expect(webglOf(host).atlasClears).toBe(0)
    becomes('visible')
    repainted(host)
    stop()
  })

  it('stops repainting once told to stop watching', () => {
    const host = terminal()
    const bridge = fakeBridge()
    watchForRepaint(bridge)()

    bridge.emit('power:resumed', null)
    becomes('hidden')
    becomes('visible')

    expect(webglOf(host).atlasClears).toBe(0)
  })

  it('the Redraw terminal command repaints every terminal there is, and none disposed', () => {
    const kept = terminal()
    const closed = terminal()
    const closedWebgl = webglOf(closed)
    closed.dispose()

    repaintTerminals()

    repainted(kept)
    expect(closedWebgl.atlasClears).toBe(0)
  })

  it('leaves a terminal on the DOM renderer alone: it keeps no atlas', () => {
    WebglAddon.failingLoads = 1
    const host = terminal()
    expect(host.rendererKind).toBe('dom')
    const before = termOf(host).refreshed.length

    repaintTerminals()

    expect(termOf(host).refreshed.length).toBe(before)
  })
})
