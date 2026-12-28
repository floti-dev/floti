import { createElement } from 'react'
import { act, render, renderHook, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Overlay, overlayMounted, overlayOpen } from '@floti/ui'
import { addPanelWindow } from './panels/flotiWindows'
import type { BrowserBounds, BrowserState } from '../../../shared/ipc'
import { bridge } from './bridge.testkit'
import { useBrowsers } from './useBrowsers'

vi.mock('./bridge', () => import('./bridge.testkit'))

const RECT = { x: 16, y: 120, width: 900, height: 600, radius: 11 }

const view = (id: number): BrowserState => ({
  id,
  url: 'http://localhost:3000/',
  pendingUrl: null,
  refusedUrl: null,
  title: 'Dev server',
  host: 'localhost:3000',
  canGoBack: false,
  canGoForward: false,
  loading: false,
  problem: null,
  retryingUntil: null,
  zoomLevel: 0,
  width: 'full',
  errors: 0,
  devtoolsOpen: false,
  find: null,
  project: null,
  openedBy: null,
  openerSession: null,
  openerRunning: false,
  held: false,
  sharedWith: null
})

/** A page main made, as `browser:opened` says it. */
const opened = (id: number, after: number | null = null, background = false) => ({
  state: view(id),
  after,
  background
})

/** Every `browser:bounds` the hook has sent since the last clear. */
const bounds = (): BrowserBounds[] => bridge.sent('browser:bounds')

/** What main's `capturePage` hands back for page `id`. */
const still = (id: number): string => `data:image/png;base64,${String(id)}`

beforeEach(() => {
  bridge.reset()
  // Main holds no views and has logged nothing, and every page captures.
  bridge.answer('browser:state', () => [])
  bridge.answer('browser:console', () => [])
  bridge.answer('browser:snapshot', ({ id }) => still(id))
})

describe('useBrowsers - whether the native view paints', () => {
  it('reports where the placeholder is and that the view should paint', () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => result.current.sendBounds(3, RECT, true))
    expect(bounds()).toEqual([{ id: 3, ...RECT, visible: true }])
  })

  it('stands every view down behind a still of itself while a dialog is up, subscribed once however often it renders', async () => {
    const { result, rerender } = renderHook(() => useBrowsers())
    act(() => {
      result.current.sendBounds(3, RECT, true)
      result.current.sendBounds(4, { ...RECT, x: 940 }, true)
    })
    rerender()
    rerender()
    bridge.clearRecords()

    // A real dialog, through the one component every dialog is drawn with.
    const dialog = render(createElement(Overlay, { onDismiss: () => undefined, children: 'A dialog' }))
    // The pages are captured once each, and stay up until their stills are.
    expect(bridge.invoked('browser:snapshot').map((call) => call.id)).toEqual([3, 4])
    expect(bounds()).toEqual([])
    await waitFor(() =>
      expect(bounds()).toEqual([
        { id: 3, ...RECT, visible: false },
        { id: 4, ...RECT, x: 940, visible: false }
      ])
    )
    expect([...result.current.stills]).toEqual([
      [3, still(3)],
      [4, still(4)]
    ])

    bridge.clearRecords()
    dialog.unmount()
    // Back at once; the stills stay under them a moment longer.
    expect(bounds()).toEqual([
      { id: 3, ...RECT, visible: true },
      { id: 4, ...RECT, x: 940, visible: true }
    ])
    expect(result.current.stills.size).toBe(2)
    await waitFor(() => expect(result.current.stills.size).toBe(0))
  })

  it('stands down for a notice, which is no overlay and leaves the keys alone', async () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => result.current.sendBounds(3, RECT, true))
    bridge.clearRecords()
    act(() => result.current.setSuppressed('notice', true))
    await waitFor(() => expect(bounds()).toEqual([{ id: 3, ...RECT, visible: false }]))
    expect(overlayOpen()).toBe(false)
  })

  it('stands a view down without a still when the page will not be captured in time', async () => {
    vi.useFakeTimers()
    try {
      bridge.answer('browser:snapshot', () => new Promise<string | null>(() => undefined))
      const { result } = renderHook(() => useBrowsers())
      act(() => result.current.sendBounds(3, RECT, true))
      bridge.clearRecords()
      act(() => result.current.setSuppressed('panel-drag', true))
      expect(bounds()).toEqual([])
      await act(() => vi.advanceTimersByTimeAsync(250))
      expect(bounds()).toEqual([{ id: 3, ...RECT, visible: false }])
      expect(result.current.stills.size).toBe(0)
    } finally {
      vi.useRealTimers()
    }
  })

  it('leaves no timer behind when it goes away with a cover pending', () => {
    vi.useFakeTimers()
    try {
      bridge.answer('browser:snapshot', () => new Promise<string | null>(() => undefined))
      const { result, unmount } = renderHook(() => useBrowsers())
      act(() => result.current.sendBounds(3, RECT, true))
      // Covered and uncovered: one timer to stand down, one to take the still away.
      act(() => result.current.setSuppressed('panel-drag', true))
      act(() => result.current.setSuppressed('panel-drag', false))
      expect(vi.getTimerCount()).toBeGreaterThan(0)
      unmount()
      expect(vi.getTimerCount()).toBe(0)
    } finally {
      vi.useRealTimers()
    }
  })

  it('leaves the view up when what covered it is gone before the still arrives', async () => {
    vi.useFakeTimers()
    try {
      let answer: (url: string | null) => void = () => undefined
      bridge.answer('browser:snapshot', () => new Promise<string | null>((resolve) => (answer = resolve)))
      const { result } = renderHook(() => useBrowsers())
      act(() => result.current.sendBounds(3, RECT, true))
      bridge.clearRecords()
      act(() => result.current.setSuppressed('notice', true))
      act(() => result.current.setSuppressed('notice', false))
      await act(async () => {
        answer(still(3))
        // The still's whole chain, and every timer either cover set.
        await vi.runAllTimersAsync()
      })
      expect(vi.getTimerCount()).toBe(0)
      expect(bounds().map((sent) => sent['visible'])).toEqual([true])
      expect(result.current.stills.size).toBe(0)
    } finally {
      vi.useRealTimers()
    }
  })

  it('stands a view down when its tab goes behind another, and puts it back where it was', () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => result.current.sendBounds(3, RECT, true))
    bridge.clearRecords()

    act(() => result.current.setShowing(3, false))
    expect(bounds()).toEqual([{ id: 3, ...RECT, visible: false }])
    act(() => result.current.setShowing(3, false))
    expect(bounds()).toHaveLength(1)
    act(() => result.current.setShowing(3, true))
    expect(bounds().at(-1)).toEqual({ id: 3, ...RECT, visible: true })

    // A view that never reported a rectangle has nowhere to be put back to.
    act(() => result.current.setShowing(9, true))
    expect(bounds().map((sent) => sent['id'])).not.toContain(9)
  })

  it('takes every view off the screen for a tab drag, and back after', async () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => {
      result.current.sendBounds(3, RECT, true)
      result.current.sendBounds(4, RECT, true)
    })
    bridge.clearRecords()

    act(() => result.current.setSuppressed('panel-drag', true))
    await waitFor(() => expect(bounds().map((sent) => sent['visible'])).toEqual([false, false]))
    // A resize mid-drag still reports the view hidden.
    act(() => result.current.sendBounds(3, { ...RECT, width: 800 }, true))
    expect(bounds().at(-1)).toEqual({ id: 3, ...RECT, width: 800, visible: false })

    bridge.clearRecords()
    act(() => result.current.setSuppressed('panel-drag', false))
    expect(bounds()).toEqual([
      { id: 3, ...RECT, width: 800, visible: true },
      { id: 4, ...RECT, visible: true }
    ])
  })

  it('holds each reason on its own, so a notice going does not end a panel drag', async () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => result.current.sendBounds(3, RECT, true))
    act(() => result.current.setSuppressed('panel-drag', true))
    await waitFor(() => expect(bounds().at(-1)?.visible).toBe(false))
    act(() => result.current.setSuppressed('notice', true))
    bridge.clearRecords()

    // The notice gone: the panel drag still holds the view down.
    act(() => result.current.setSuppressed('notice', false))
    expect(bounds()).toEqual([])
    act(() => result.current.setSuppressed('panel-drag', false))
    expect(bounds().map((sent) => sent['visible'])).toEqual([true])
  })

  it('keeps a page up at each size a divider drag gives it, and tells main the divider is held', () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => result.current.sendBounds(3, RECT, true))
    bridge.clearRecords()
    act(() => result.current.setDividerHeld(true))
    act(() => result.current.sendBounds(3, { ...RECT, width: 500 }, true))
    act(() => result.current.setDividerHeld(false))
    expect(bounds()).toEqual([{ id: 3, ...RECT, width: 500, visible: true }])
    expect(bridge.sent('browser:dividerHeld')).toEqual([{ held: true }, { held: false }])
    expect(bridge.invoked('browser:snapshot')).toEqual([])
  })
})

describe('useBrowsers - the mirror of what main holds', () => {
  it('adds a tab main opened and drops one main closed, rectangle and all', () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => bridge.emit('browser:opened', opened(5)))
    expect([...result.current.views.keys()]).toEqual([5])
    act(() => result.current.sendBounds(5, RECT, true))

    act(() => bridge.emit('browser:closed', { id: 5 }))
    expect(result.current.views.size).toBe(0)
    bridge.clearRecords()
    act(() => result.current.setShowing(5, false))
    expect(bounds()).toEqual([])
  })

  it('puts a failed call on the tab problem line rather than nowhere', async () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => bridge.emit('browser:opened', opened(5)))
    bridge.answer('browser:navigate', () => {
      throw new Error('the main process said no')
    })
    // Settles once the failure is on the tab: what the address bar waits on.
    await act(() => result.current.navigate(5, 'localhost:3000'))
    expect(result.current.views.get(5)?.problem).toBe('Floti could not navigate this page: the main process said no')
  })
})

describe("useBrowsers - each page's icon", () => {
  const ICON = 'data:image/png;base64,aWNvbg=='

  it('holds the icon main sent for a page, until it changes, clears or the page closes', () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => {
      bridge.emit('browser:opened', opened(5))
      bridge.emit('browser:opened', opened(6))
    })
    expect(result.current.icons.size).toBe(0)

    act(() => bridge.emit('browser:favicon', { id: 5, icon: ICON }))
    expect(result.current.icons.get(5)).toBe(ICON)
    expect(result.current.icons.has(6)).toBe(false)

    act(() => bridge.emit('browser:favicon', { id: 5, icon: null }))
    expect(result.current.icons.has(5)).toBe(false)

    act(() => {
      bridge.emit('browser:favicon', { id: 5, icon: ICON })
      bridge.emit('browser:favicon', { id: 6, icon: ICON })
    })
    // Closed by main, and closed from the window.
    act(() => bridge.emit('browser:closed', { id: 5 }))
    act(() => result.current.close(6))
    expect(result.current.icons.size).toBe(0)
  })
})

describe('useBrowsers - the pages', () => {
  it('says which page opened a page and whether the keyboard stays, until that page closes', () => {
    const { result } = renderHook(() => useBrowsers())
    act(() => {
      bridge.emit('browser:opened', opened(1))
      bridge.emit('browser:opened', opened(3, 1))
      bridge.emit('browser:opened', opened(4, 1, true))
    })
    expect([...result.current.openings]).toEqual([
      [1, { from: null, background: false }],
      [3, { from: 1, background: false }],
      [4, { from: 1, background: true }]
    ])
    act(() => bridge.emit('browser:closed', { id: 3 }))
    act(() => result.current.close(4))
    expect([...result.current.openings.keys()]).toEqual([1])
  })

  it('brings back the last page the window closed, and never one that closed itself', async () => {
    let next = 20
    bridge.answer('browser:open', ({ url }) => ({ state: { ...view(next++), url: url ?? '' }, problem: null }))
    const { result } = renderHook(() => useBrowsers())
    act(() => {
      bridge.emit('browser:opened', opened(1))
      bridge.emit('browser:opened', { ...opened(2), state: { ...view(2), url: 'http://localhost:3000/two' } })
      bridge.emit('browser:opened', opened(3))
      bridge.emit('browser:opened', { ...opened(4), state: { ...view(4), url: '' } })
    })

    act(() => result.current.close(2))
    // A page that never went anywhere, and one main closed, are not offered back.
    act(() => result.current.close(4))
    act(() => bridge.emit('browser:closed', { id: 3 }))
    expect([...result.current.views.keys()]).toEqual([1])

    let back: BrowserState | null = null
    await act(async () => {
      back = await result.current.reopen()
    })
    expect(bridge.invoked('browser:open').at(-1)).toEqual({ url: 'http://localhost:3000/two', project: null })
    expect(back).toMatchObject({ id: 20 })
    expect([...result.current.views.keys()]).toEqual([1, 20])

    await act(async () => {
      back = await result.current.reopen()
    })
    expect(back).toBeNull()
  })

  it('brings back a page that was held to an agent’s reach held to it', async () => {
    bridge.answer('browser:open', () => ({ state: view(20), problem: null }))
    const { result } = renderHook(() => useBrowsers())
    act(() => bridge.emit('browser:opened', { ...opened(1), state: { ...view(1), url: 'http://localhost:3000/', held: true } }))
    act(() => result.current.close(1))
    await act(async () => void (await result.current.reopen()))
    expect(bridge.invoked('browser:open')).toEqual([{ url: 'http://localhost:3000/', project: null, forAgent: true }])
  })

  it('adopts what main holds after a reload', async () => {
    bridge.answer('browser:state', () => [view(7), view(8)])
    const { result } = renderHook(() => useBrowsers())
    await waitFor(() => expect([...result.current.views.keys()]).toEqual([7, 8]))
  })
})

describe('useBrowsers - a page in a panel’s window', () => {
  it('names the window, and leaves the page up under what is drawn over Floti’s', () => {
    const apart = document.body.appendChild(document.createElement('iframe')).contentWindow!
    const gone = addPanelWindow(apart as never, 'panel')
    const { result } = renderHook(() => useBrowsers())
    act(() => result.current.sendBounds(3, RECT, true, apart))
    expect(bounds()).toEqual([{ id: 3, ...RECT, visible: true, window: 'panel' }])
    bridge.clearRecords()
    act(() => result.current.setSuppressed('panel-drag', true))
    const over = [overlayMounted()]
    expect(bridge.invoked('browser:snapshot')).toEqual([])
    expect(bounds()).toEqual([])
    // What is drawn over it in its own window does stand it down.
    over.push(overlayMounted(apart))
    expect(bridge.invoked('browser:snapshot')).toHaveLength(1)
    act(() => over.forEach((close) => close()))
    gone()
    apart.frameElement?.remove()
  })

  it('opens its menus over that window', () => {
    const { result } = renderHook(() => useBrowsers())
    const content = { kind: 'menu' as const, label: 'More', role: 'menu' as const, stayOpen: false, entries: [] }
    const does = { closed: vi.fn() } as never
    act(() => {
      result.current.menuLayerIn('panel').open(content, RECT, does)
      result.current.menuLayer.open(content, RECT, does)
    })
    const windows = bridge.sent('browser:layer').flatMap((sent) => ('open' in sent ? [sent.open.window] : []))
    expect(windows).toEqual(['panel', undefined])
  })
})
