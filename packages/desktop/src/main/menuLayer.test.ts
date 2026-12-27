import { describe, expect, it, vi } from 'vitest'
import type { BrowserWindow, WebContentsView } from 'electron'
import { DEFAULT_SETTINGS, openBrowserHistory, openStore, type AppSettings } from '@floti/core'
import { FakeBrowserWindow, FakeWebContentsView, type FakeWebContents } from '../../test/browser-electron'
import { createBrowserHost } from './browser'
import { TITLEBAR_HEIGHT } from './chrome'
import { createMenuLayer, createMenuLayers, layerBounds, type MenuLayer } from './menuLayer'
import type { BrowserLayerEvent, BrowserLayerLook, BrowserLayerMenu, BrowserLayerRequest } from '../shared/ipc'

vi.mock('electron', async () => ({
  ...(await import('../../test/electron')).electronFake(),
  ...(await import('../../test/browser-electron')).browserElectronFake()
}))

/**
 * The browser's menu layer, against a fake Electron: where it goes, what it
 * draws, that it stays above the pages, and how it closes. The layer page's
 * side (`renderer/src/layer/LayerRoot.tsx`) is played by the test through
 * `report`, as the window's is through `request`.
 */

const MENU: BrowserLayerMenu = {
  kind: 'menu',
  label: 'Browser',
  role: 'menu',
  stayOpen: false,
  entries: [
    { kind: 'item', id: 'zoom-in', label: 'Zoom in' },
    { kind: 'item', id: 'devtools', label: 'Open DevTools' }
  ]
}
const LOOK: BrowserLayerLook = { vars: { '--floti-bg': '#101010' }, kind: 'dark', data: { theme: 'night' } }
const RECT = { x: 600, y: 80, width: 220, height: 300 }

interface Rig {
  layer: MenuLayer
  window: FakeBrowserWindow
  /** The layer's view, once it has been made. */
  view: () => FakeWebContentsView
  contents: () => FakeWebContents
  events: BrowserLayerEvent[]
  loaded: number
}

function rig(): Rig {
  const window = new FakeBrowserWindow()
  const events: BrowserLayerEvent[] = []
  let made: FakeWebContentsView | null = null
  const state = { loaded: 0 }
  const layer = createMenuLayer({
    window: () => window as unknown as BrowserWindow,
    createView: () => {
      made = new FakeWebContentsView()
      return made as unknown as WebContentsView
    },
    load: () => {
      state.loaded += 1
    },
    onEvent: (event) => events.push(event)
  })
  return {
    layer,
    window,
    view: () => {
      if (made === null) throw new Error('no layer view yet')
      return made
    },
    contents: () => rigContents(made),
    events,
    get loaded() {
      return state.loaded
    }
  }
}

function rigContents(view: FakeWebContentsView | null): FakeWebContents {
  const contents = view?.webContents
  if (contents === undefined) throw new Error('no layer contents')
  return contents
}

/** After the callbacks already queued for the loop's next turn (`setImmediate`) have run. */
const nextTurn = (): Promise<void> => new Promise((resolve) => setImmediate(resolve))

const open = (turn: number, rect = RECT, content: BrowserLayerMenu = MENU): BrowserLayerRequest => ({
  open: { turn, rect, content, look: LOOK }
})

/** The browser's pages in the rig's window, wired to its layer as `index.ts` wires them. */
function browsersBeside(r: Rig): { browsers: ReturnType<typeof createBrowserHost>; store: ReturnType<typeof openStore> } {
  let settings: AppSettings = { ...DEFAULT_SETTINGS, browserProjectUrls: {} }
  const store = openStore({ file: ':memory:' })
  const browsers = createBrowserHost({
    history: openBrowserHistory(store),
    onFavicon: () => undefined,
    platform: 'win32',
    window: () => r.window as unknown as BrowserWindow,
    settings: () => settings,
    writeSettings: (next) => {
      settings = { ...settings, ...next }
    },
    onChanged: () => undefined,
    onOpened: () => undefined,
    onClosed: () => undefined,
    onCommand: () => undefined,
    onLogged: () => undefined,
    sessionOpener: () => null,
    shareTargets: () => [],
    onViewRaised: () => r.layer.raise(),
    onPagePress: () => r.layer.pagePressed()
  })
  return { browsers, store }
}

/** What the layer page has been told to draw, in order. */
const shown = (r: Rig): unknown[] =>
  r.contents().sent.filter((m) => m.channel === 'browser:layer-show').map((m) => m.payload)

describe('layerBounds - the window measures in CSS pixels; the layer is placed in DIPs', () => {
  it('converts each edge with the zoom factor', () => {
    expect(layerBounds({ x: 100, y: 100, width: 200, height: 100 }, 1.25, { width: 2000, height: 1200 })).toEqual({
      x: 125,
      y: 125,
      width: 250,
      height: 125
    })
  })

  it('lands its edges where the window would have, rounding the edges rather than the size', () => {
    // 10.4 -> 10.4*1.5 = 15.6 -> 16; right edge 10.4+20.4 = 30.8 -> 46.2 -> 46: 30 wide, not round(30.6) = 31.
    expect(layerBounds({ x: 10.4, y: 50, width: 20.4, height: 10 }, 1.5, { width: 500, height: 500 })).toMatchObject({
      x: 16,
      width: 30
    })
  })

  it('stays inside the window and below the title bar, where the window controls are', () => {
    expect(layerBounds({ x: -20, y: 0, width: 300, height: 100 }, 1, { width: 250, height: 80 })).toEqual({
      x: 0,
      y: TITLEBAR_HEIGHT,
      width: 250,
      height: 80 - TITLEBAR_HEIGHT
    })
  })

  it('is nothing when none of it is left', () => {
    expect(layerBounds({ x: 10, y: 0, width: 50, height: 20 }, 1, { width: 500, height: 500 })).toBeNull()
  })
})

describe('the menu layer - above every page', () => {
  it('is made with the first page, hidden and clear, and loads its own page', () => {
    const r = rig()
    r.layer.raise()
    expect(r.view().visible).toBe(false)
    expect(r.view().background).toBe('#00000000')
    expect(r.loaded).toBe(1)
    expect(r.window.children.at(-1)).toBe(r.view())
  })

  it('is raised above each page the browser adds, and above a page that goes fullscreen', () => {
    const r = rig()
    const { browsers, store } = browsersBeside(r)
    const first = browsers.open({ url: 'http://localhost:3000/' }).state!
    const firstView = FakeWebContentsView.created.find((view) => view !== r.view() && r.window.children.includes(view))
    expect(r.window.children.at(-1)).toBe(r.view())
    browsers.open({ url: 'http://localhost:3001/' })
    expect(r.window.children.at(-1)).toBe(r.view())
    expect(r.window.children).toHaveLength(3)

    // The first page asks for the whole screen: it is raised over the second, and the layer over it.
    browsers.bounds({ id: first.id, ...RECT, radius: 0, visible: true })
    firstView!.webContents!.enterFullscreen()
    expect(r.window.children.at(-2)).toBe(firstView)
    expect(r.window.children.at(-1)).toBe(r.view())
    browsers.shutdown()
    store.close()
  })

  it('makes one layer per window, and a new one for a new window', () => {
    let current = new FakeBrowserWindow()
    const made: FakeWebContentsView[] = []
    const layer = createMenuLayer({
      window: () => current as unknown as BrowserWindow,
      createView: () => {
        const view = new FakeWebContentsView()
        made.push(view)
        return view as unknown as WebContentsView
      },
      load: () => undefined,
      onEvent: () => undefined
    })
    layer.raise()
    layer.raise()
    expect(made).toHaveLength(1)
    // The window closed (macOS keeps the app), and a new one opened.
    current.destroy()
    expect(made[0]!.webContents!.isDestroyed()).toBe(true)
    current = new FakeBrowserWindow()
    layer.raise()
    expect(made).toHaveLength(2)
    expect(current.children).toEqual([made[1]])
  })
})

describe('the menu layer - opening', () => {
  it('draws the menu in its rectangle at the window zoom, and shows it and gives it the keys only once its page listens', () => {
    const r = rig()
    r.window.webContents.zoomFactor = 1.25
    r.layer.request(open(1))
    expect(r.view().getBounds()).toEqual({ x: 750, y: 100, width: 275, height: 375 })
    expect(r.contents().zoomFactor).toBe(1.25)
    // Not listening yet: nothing is shown that would take a click.
    expect(shown(r)).toEqual([])
    expect(r.view().visible).toBe(false)
    expect(r.contents().focused).toBe(0)

    r.layer.report({ ready: true })
    expect(shown(r)).toEqual([{ turn: 1, content: MENU, look: LOOK }])
    expect(r.view().visible).toBe(true)
    expect(r.contents().focused).toBe(1)
  })

  it('hides while its page loads again, and comes back when it listens', () => {
    const r = rig()
    r.layer.raise()
    r.layer.report({ ready: true })
    r.layer.request(open(1))
    r.contents().startNavigation('http://localhost:5173/layer.html')
    expect(r.view().visible).toBe(false)
    r.layer.request(open(1, { ...RECT, x: 500 }))
    expect(r.view().visible).toBe(false)
    r.layer.report({ ready: true })
    expect(r.view().visible).toBe(true)
    expect(r.view().getBounds().x).toBe(500)
  })

  it('takes new content or a new place for the open menu without taking the keys again', () => {
    const r = rig()
    r.layer.report({ ready: true })
    r.layer.raise()
    r.layer.report({ ready: true })
    r.layer.request(open(1))
    const moved = { ...RECT, x: 500 }
    r.layer.request(open(1, moved))
    expect(r.view().getBounds().x).toBe(500)
    expect(r.contents().focused).toBe(1)
    expect(shown(r)).toHaveLength(2)
  })

  it('is raised to the top as it opens', () => {
    const r = rig()
    r.layer.raise()
    const page = new FakeWebContentsView()
    r.window.contentView.addChildView(page)
    r.layer.request(open(1))
    expect(r.window.children.at(-1)).toBe(r.view())
  })

  it('shows nothing for a rectangle with nothing left of it', () => {
    const r = rig()
    r.layer.request(open(1, { x: 10, y: 0, width: 40, height: 20 }))
    expect(r.view().visible).toBe(false)
  })
})

describe('the menu layer - closing', () => {
  const opened = (): Rig => {
    const r = rig()
    r.layer.raise()
    r.layer.report({ ready: true })
    r.layer.request(open(1))
    // Chromium gave the layer the keys main asked for.
    r.contents().hasFocus = true
    return r
  }

  it('passes a pick on, then closes on the pick: hidden, cleared, and the keys back to the window', () => {
    const r = opened()
    r.layer.report({ turn: 1, pick: 'devtools' })
    r.layer.report({ turn: 1, closed: 'pick' })
    expect(r.events).toEqual([
      { turn: 1, pick: 'devtools' },
      { turn: 1, closed: 'pick' }
    ])
    expect(r.view().visible).toBe(false)
    expect(shown(r).at(-1)).toBeNull()
    expect(r.window.webContents.focused).toBe(1)
  })

  it('closes on Escape, giving the keys back to the window', () => {
    const r = opened()
    r.layer.report({ turn: 1, closed: 'escape' })
    expect(r.events).toEqual([{ turn: 1, closed: 'escape' }])
    expect(r.view().visible).toBe(false)
    expect(r.window.webContents.focused).toBe(1)
  })

  it('closes when a click outside the window takes the keys, and leaves them where the click put them', async () => {
    const r = opened()
    r.contents().hasFocus = false
    r.contents().emit('blur')
    // Where the keyboard went is read once Chromium has placed it.
    expect(r.events).toEqual([])
    await nextTurn()
    expect(r.events).toEqual([{ turn: 1, closed: 'blur' }])
    expect(r.view().visible).toBe(false)
    expect(r.window.webContents.focused).toBe(0)
  })

  it("says a press on Floti's own window took the keys, so the window waits for that press", async () => {
    const r = opened()
    r.contents().hasFocus = false
    r.window.webContents.hasFocus = true
    r.contents().emit('blur')
    r.window.webContents.emit('before-mouse-event', {}, { type: 'mouseDown', x: 150, y: 700 })
    await nextTurn()
    expect(r.events).toEqual([{ turn: 1, closed: 'window' }])
  })

  it('closes at once when the window took the keys with no press on its page, such as the title bar', async () => {
    const r = opened()
    r.contents().hasFocus = false
    r.window.webContents.hasFocus = true
    // A press before the menu opened, or a move, is not this one.
    r.window.webContents.emit('before-mouse-event', {}, { type: 'mouseMove', x: 150, y: 700 })
    r.contents().emit('blur')
    await nextTurn()
    expect(r.events).toEqual([{ turn: 1, closed: 'blur' }])
  })

  it('reports no blur for a menu the window closed before Chromium placed the keyboard', async () => {
    const r = opened()
    r.contents().emit('blur')
    r.layer.request({ close: { turn: 1 } })
    await nextTurn()
    expect(r.events).toEqual([])
  })

  it('closes when the window asks, without telling it, and ignores a close for a turn that is over', async () => {
    const r = opened()
    r.layer.request({ close: { turn: 0 } })
    expect(r.view().visible).toBe(true)
    r.layer.request({ close: { turn: 1 } })
    expect(r.view().visible).toBe(false)
    expect(r.events).toEqual([])
    // Hidden, the blur that follows is no close.
    r.contents().emit('blur')
    await nextTurn()
    expect(r.events).toEqual([])
  })

  it('draws nothing more for a turn it closed, though the window sends that turn new content before it hears', async () => {
    const r = opened()
    // More > Open console: the pick, then the close, while the window,
    // acting on the pick, relabels the row and sends the menu again.
    r.layer.report({ turn: 1, pick: 'devtools' })
    r.layer.report({ turn: 1, closed: 'pick' })
    r.contents().hasFocus = false
    const relabelled: BrowserLayerMenu = {
      ...MENU,
      entries: [MENU.entries[0]!, { kind: 'item', id: 'devtools', label: 'Close DevTools' }]
    }
    r.layer.request(open(1, RECT, relabelled))
    expect(r.view().visible).toBe(false)
    expect(shown(r).at(-1)).toBeNull()
    expect(r.contents().focused).toBe(1)
    // Its blur is no second close.
    r.contents().emit('blur')
    await nextTurn()
    expect(r.events).toEqual([
      { turn: 1, pick: 'devtools' },
      { turn: 1, closed: 'pick' }
    ])
    // The next menu opens.
    r.layer.request(open(2))
    expect(r.view().visible).toBe(true)
    expect(shown(r).at(-1)).toEqual({ turn: 2, content: MENU, look: LOOK })
  })

  it('opens a turn again after the window loads again and counts its turns from the start', () => {
    const r = opened()
    r.layer.report({ turn: 1, closed: 'escape' })
    r.window.webContents.emit('did-start-navigation', { isMainFrame: true, isSameDocument: false })
    r.layer.request(open(1))
    expect(r.view().visible).toBe(true)
  })

  it('forgets the turn it closed when the window closes', () => {
    const r = opened()
    r.layer.report({ turn: 1, closed: 'escape' })
    r.window.emit('closed')
    // A layer made for the window there is next draws that window's turn 1.
    r.layer.raise()
    r.layer.report({ ready: true })
    r.layer.request(open(1))
    expect(r.view().visible).toBe(true)
  })

  it("ignores what the page says about a turn that is not the open one's", () => {
    const r = opened()
    r.layer.request(open(2))
    r.layer.report({ turn: 1, pick: 'zoom-in' })
    r.layer.report({ turn: 1, closed: 'escape' })
    expect(r.events).toEqual([])
    expect(r.view().visible).toBe(true)
  })

  it('closes when its page dies, and draws the next menu in a new layer once that one listens', () => {
    const r = opened()
    const dead = r.view()
    r.contents().emit('render-process-gone', {}, { reason: 'crashed' })
    expect(r.events).toEqual([{ turn: 1, closed: 'blur' }])
    expect(dead.visible).toBe(false)
    // A ready from the dead page is nothing.
    r.layer.report({ ready: true })

    r.layer.request(open(2))
    const fresh = r.view()
    expect(fresh).not.toBe(dead)
    expect(r.loaded).toBe(2)
    expect(dead.webContents!.isDestroyed()).toBe(true)
    expect(r.window.children).not.toContain(dead)
    expect(r.window.children.at(-1)).toBe(fresh)
    // Never shown, focused or clickable until the new page listens.
    expect(fresh.visible).toBe(false)
    expect(r.contents().focused).toBe(0)
    r.layer.report({ ready: true })
    expect(fresh.visible).toBe(true)
    expect(r.contents().focused).toBe(1)
    expect(shown(r)).toEqual([{ turn: 2, content: MENU, look: LOOK }])
    expect(r.layer.isLayer(fresh.webContents!.id)).toBe(true)
  })

  it('knows its own page from any other', () => {
    const r = opened()
    expect(r.layer.isLayer(r.contents().id)).toBe(true)
    expect(r.layer.isLayer(r.window.webContents.id)).toBe(false)
    r.layer.destroy()
    expect(r.layer.isLayer(r.contents().id)).toBe(false)
  })
})

describe('the menu layer - the address suggestions', () => {
  const SUGGESTIONS = {
    kind: 'suggestions' as const,
    rows: [
      { kind: 'search' as const, text: 'docs', engine: 'Google' },
      { kind: 'page' as const, url: 'http://localhost:3000/docs', title: 'Docs' }
    ],
    highlighted: -1
  }
  const suggesting = (): Rig => {
    const r = rig()
    r.layer.raise()
    r.layer.report({ ready: true })
    r.layer.request({ open: { turn: 3, rect: RECT, content: SUGGESTIONS, look: LOOK } })
    return r
  }

  it('draws them over the page and leaves the keyboard in the bar', () => {
    const r = suggesting()
    expect(r.view().visible).toBe(true)
    expect(r.contents().focused).toBe(0)
    expect(shown(r).at(-1)).toEqual({ turn: 3, content: SUGGESTIONS, look: LOOK })
  })

  it('leaves the keyboard where it is for the panels’ keys, a press on them too, and keeps them through a press in the page', async () => {
    const r = suggesting()
    r.layer.request({ open: { turn: 4, rect: RECT, content: { kind: 'keys', panelKey: 'Ctrl+Space', panel: 'Clip editor' }, look: LOOK } })
    r.contents().emit('focus')
    await nextTurn()
    expect([r.contents().focused, r.window.webContents.focused]).toEqual([0, 1])
    r.layer.pagePressed()
    expect(r.view().visible).toBe(true)
  })

  it("passes on the pointer's pick and hover, by row", () => {
    const r = suggesting()
    r.layer.report({ turn: 3, hover: 1 })
    r.layer.report({ turn: 3, row: 1 })
    expect(r.events).toEqual([
      { turn: 3, hover: 1 },
      { turn: 3, row: 1 }
    ])
  })

  it('hands the keyboard straight back to the window when a press on the list takes it, and that blur is no close', async () => {
    const r = suggesting()
    r.contents().emit('focus')
    // On the next turn of the loop, once Chromium has placed the press's focus.
    expect(r.window.webContents.focused).toBe(0)
    await nextTurn()
    // The layer losing the keys again is nothing to the suggestions.
    r.contents().emit('blur')
    // The bar's blur is reported before the window has the keyboard again.
    r.window.webContents.hasFocus = false
    r.layer.request({ blurred: { turn: 3 } })
    expect(r.view().visible).toBe(true)
    // Then it has, and a blur reported now is answered by where the keyboard is.
    r.window.webContents.hasFocus = true
    r.window.webContents.emit('focus')
    r.layer.request({ blurred: { turn: 3 } })
    expect(r.view().visible).toBe(true)
    expect(r.events).toEqual([])

    // The keyboard went to the page.
    r.window.webContents.hasFocus = false
    r.layer.request({ blurred: { turn: 3 } })
    expect(r.events).toEqual([{ turn: 3, closed: 'blur' }])
  })

  it('closes them when the bar loses the keyboard to anything but the list, and ignores a blur for a turn that is over', () => {
    const r = suggesting()
    r.window.webContents.hasFocus = false
    r.layer.request({ blurred: { turn: 2 } })
    expect(r.view().visible).toBe(true)
    r.layer.request({ blurred: { turn: 3 } })
    expect(r.view().visible).toBe(false)
    expect(r.events).toEqual([{ turn: 3, closed: 'blur' }])
  })

  it('draws no more of them once closed, though the bar sends that turn new rows before it hears', () => {
    const r = suggesting()
    r.window.webContents.hasFocus = false
    r.layer.request({ blurred: { turn: 3 } })
    r.layer.request({ open: { turn: 3, rect: RECT, content: { ...SUGGESTIONS, highlighted: 1 }, look: LOOK } })
    expect(r.view().visible).toBe(false)
    expect(shown(r).at(-1)).toBeNull()
  })

  it('closes them on a press in a page, though the bar keeps the keyboard', () => {
    const r = rig()
    const { browsers, store } = browsersBeside(r)
    browsers.open({ url: 'http://localhost:3000/' })
    const page = FakeWebContentsView.created.find((view) => view !== r.view() && r.window.children.includes(view))!
    r.layer.report({ ready: true })
    r.layer.request({ open: { turn: 3, rect: RECT, content: SUGGESTIONS, look: LOOK } })
    page.webContents!.emit('before-mouse-event', {}, { type: 'mouseMove', x: 10, y: 10 })
    page.webContents!.emit('before-mouse-event', {}, { type: 'mouseUp', x: 10, y: 10 })
    expect(r.view().visible).toBe(true)
    page.webContents!.emit('before-mouse-event', {}, { type: 'mouseDown', x: 10, y: 10 })
    expect(r.view().visible).toBe(false)
    expect(r.events).toEqual([{ turn: 3, closed: 'blur' }])
    // The keyboard stays where it was: in the bar, or wherever the press puts it.
    expect(r.window.webContents.focused).toBe(0)
    browsers.shutdown()
    store.close()
  })

  it("leaves them open when an agent clicks in a page: only a person's press closes them", () => {
    const r = rig()
    const { browsers, store } = browsersBeside(r)
    const tab = browsers.open({ url: 'http://localhost:3000/' }).state!
    const page = FakeWebContentsView.created.find((view) => view !== r.view() && r.window.children.includes(view))!
    r.layer.report({ ready: true })
    r.layer.request({ open: { turn: 3, rect: RECT, content: SUGGESTIONS, look: LOOK } })
    // The click is delivered before `pointer` first waits.
    void browsers.pointer(tab.id, 10, 10)
    expect(page.webContents!.inputs.map((input) => input.type)).toEqual(['mouseMove', 'mouseDown', 'mouseUp'])
    expect(r.view().visible).toBe(true)
    expect(r.events).toEqual([])
    // The person's own press, after it, still closes them.
    page.webContents!.emit('before-mouse-event', {}, { type: 'mouseDown', x: 10, y: 10 })
    expect(r.events).toEqual([{ turn: 3, closed: 'blur' }])
    browsers.shutdown()
    store.close()
  })

  it('leaves a menu to its own blur on a press in a page', () => {
    const r = rig()
    r.layer.raise()
    r.layer.report({ ready: true })
    r.layer.request(open(1))
    r.contents().hasFocus = true
    r.layer.pagePressed()
    expect(r.view().visible).toBe(true)
    expect(r.events).toEqual([])
  })

  it('takes no blur report for a menu, which closes on its own blur', async () => {
    const r = rig()
    r.layer.raise()
    r.layer.report({ ready: true })
    r.layer.request(open(1))
    r.layer.request({ blurred: { turn: 1 } })
    expect(r.view().visible).toBe(true)
    r.contents().emit('focus')
    await nextTurn()
    expect(r.window.webContents.focused).toBe(0)
  })
})

describe('createMenuLayers - a layer over each window', () => {
  function windows() {
    const [floti, panel] = [new FakeBrowserWindow(), new FakeBrowserWindow()]
    const views: FakeWebContentsView[] = []
    const events: BrowserLayerEvent[] = []
    const layers = createMenuLayers({
      window: (name) => (name === null ? floti : name === 'panel' ? panel : null) as unknown as BrowserWindow | null,
      createView: () => {
        const view = new FakeWebContentsView()
        views.push(view)
        return view as unknown as WebContentsView
      },
      load: () => undefined,
      onEvent: (event) => events.push(event)
    })
    return { floti, panel, views, events, layers }
  }
  const openIn = (window: string, turn: number): BrowserLayerRequest => {
    const request = open(turn)
    return 'open' in request ? { open: { ...request.open, window } } : request
  }

  it('draws a menu over the window it was asked for in, and takes down the one open in another', () => {
    const { views, events, layers } = windows()
    layers.request(open(1))
    layers.request(openIn('panel', 2))
    expect(views).toHaveLength(2)
    const [flotis, panels] = views as [FakeWebContentsView, FakeWebContentsView]
    layers.report(flotis.webContents!.id, { ready: true })
    layers.report(panels.webContents!.id, { ready: true })
    const shownIn = (view: FakeWebContentsView) => view.webContents!.sent.filter((m) => m.channel === 'browser:layer-show')
    expect(shownIn(flotis)).toHaveLength(0)
    expect(shownIn(panels)).toHaveLength(1)
    // The window that asked for the second knows the first is gone.
    expect(events).toEqual([])
  })

  it('opens nothing over a window that is gone', () => {
    const { views, layers } = windows()
    layers.request(openIn('gone', 1))
    layers.raise('gone')
    expect(views).toHaveLength(0)
  })
})
