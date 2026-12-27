import { randomUUID } from 'node:crypto'
import type { BrowserWindow, BrowserWindowConstructorOptions, WebContents, WindowOpenHandlerResponse } from 'electron'
import type { PanelWindowMoved, PanelWindowPlace, PanelWindowState, WindowBounds } from '../shared/panelWindows'

/**
 * The windows that hold a panel each.
 *
 * Floti's window draws them: it asks main for a name, opens `about:blank`
 * under it, and draws into that document from its own renderer. So a panel
 * window runs no page of its own, has no `window.desktop` and no connection to
 * a host. Main says which windows may be opened (`windowOpen`), where they
 * stand, and when they go.
 *
 * A name is random, given only to Floti's window and used once. The guard on
 * every web contents asks here first and refuses what is not in this registry.
 */

/** The least a panel is readable at, under its window's own strip. */
const LEAST = { width: 320, height: 240 } as const
const USUAL = { width: 900, height: 640 } as const
/** How much of a window's top edge has to be on a screen for it to be taken hold of. */
const HOLD = { width: 100, height: 36 } as const
/** How far a window with no place of its own is set off from one that stands there. */
export const CASCADE = 32
/** How long Floti's window has to take a panel back before its window goes anyway. */
export const TAKE_BACK_MS = 2000
/** How long a window rests before where it is is told. */
export const MOVED_MS = 200

/**
 * Where a window goes: where it was asked for if it can be taken hold of there,
 * brought down when its strip is partly over the top of that screen, else the
 * middle of `home`.
 */
export function onScreen(asked: WindowBounds | null, screens: readonly WindowBounds[], home: WindowBounds): WindowBounds {
  const width = Math.max(LEAST.width, asked?.width ?? USUAL.width)
  const height = Math.max(LEAST.height, asked?.height ?? USUAL.height)
  const holds = (screen: WindowBounds): boolean =>
    asked !== null &&
    Math.min(asked.x + width, screen.x + screen.width) - Math.max(asked.x, screen.x) >= HOLD.width &&
    asked.y > screen.y - HOLD.height &&
    asked.y + HOLD.height <= screen.y + screen.height
  const on = screens.filter(holds)
  if (asked !== null && on.length > 0) return { x: asked.x, y: Math.max(asked.y, Math.min(...on.map(({ y }) => y))), width, height }
  const [fitsWidth, fitsHeight] = [Math.min(width, home.width), Math.min(height, home.height)]
  return {
    x: Math.round(home.x + (home.width - fitsWidth) / 2),
    y: Math.round(home.y + (home.height - fitsHeight) / 2),
    width: fitsWidth,
    height: fitsHeight
  }
}

const isSame = (a: WindowBounds, b: WindowBounds): boolean =>
  a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height

/** What the window asked for, or a plain place for anything that is not one. */
function placeOf(asked: PanelWindowPlace): PanelWindowPlace {
  const { bounds, state } = asked
  const isWhole =
    bounds !== null && [bounds.x, bounds.y, bounds.width, bounds.height].every((each) => Number.isFinite(each))
  return {
    bounds: isWhole
      ? { x: Math.round(bounds.x), y: Math.round(bounds.y), width: Math.round(bounds.width), height: Math.round(bounds.height) }
      : null,
    state: state === 'maximized' || state === 'fullscreen' ? state : 'normal'
  }
}

export interface PanelWindowsDeps {
  /** Floti's window, the only one whose page may open these. */
  window: () => BrowserWindow | null
  /** How a Floti window looks before anything is drawn in it: its chrome, ground and icon. */
  look: () => BrowserWindowConstructorOptions
  /** The window these web contents are in, a web page's too. */
  windowOf: (contents: WebContents) => BrowserWindow | null
  /** Each screen's room for windows, and that of the screen Floti's window is on. */
  screens: () => { all: readonly WindowBounds[]; home: WindowBounds }
  /** One was made, and has not been shown. */
  onMade: (window: BrowserWindow, name: string) => void
  /** One is about to go: the web pages in it go back to Floti's window. */
  onLeaving: (name: string) => void
  /** Somebody closed one. Floti's window takes its panel back and says so with `close`. */
  onClosing: (name: string) => void
  /** One is gone, whoever closed it. */
  onClosed: (name: string) => void
  onMoved: (moved: PanelWindowMoved) => void
}

export interface PanelWindows {
  /** A name to open one window by, or null for a page other than Floti's window. */
  give(contentsId: number, place: PanelWindowPlace): string | null
  /** The guard's question: may this page open this window? Null when it is none of these. */
  windowOpen(contentsId: number, details: { url: string; frameName: string }): WindowOpenHandlerResponse | null
  /** Follows Floti's window, as it is made: what its page opens, and when the page goes. */
  follow(window: BrowserWindow): void
  /** What is in it is drawn: it comes on screen, or to the front. Null is Floti's window. A `quiet` one takes no keyboard. */
  show(name: string | null, quiet?: boolean): void
  /** Fills its screen with it, or gives it its size back. */
  zoom(name: string): void
  /** Its panel is out of it: it goes. */
  close(name: string): void
  /** The app is quitting: a window that closes now is not held for its panel. */
  quit(): void
  find(name: string): BrowserWindow | null
  /** The name of the one these web contents are in, a web page's too, or null for none. */
  nameOf(contents: WebContents): string | null
  /** Whether these web contents are one of these windows'. */
  has(contentsId: number): boolean
  all(): BrowserWindow[]
}

interface Held {
  window: BrowserWindow
  /** As it was last, minimized or not. */
  state: PanelWindowState
  shown: boolean
  /** Set while Floti's window is taking the panel back. */
  leaving: ReturnType<typeof setTimeout> | null
  moved: ReturnType<typeof setTimeout> | null
}

export function createPanelWindows(deps: PanelWindowsDeps): PanelWindows {
  /** Names given out that no window has been opened by. */
  const given = new Map<string, PanelWindowPlace>()
  /** Names a window is being made for, between the guard's yes and the window. */
  const opening = new Map<string, PanelWindowPlace>()
  const held = new Map<string, Held>()
  let isQuitting = false

  const own = (contentsId: number): BrowserWindow | null => {
    const window = deps.window()
    return window !== null && !window.isDestroyed() && window.webContents.id === contentsId ? window : null
  }

  /**
   * Every timer and frame of the panels is Floti's window's, which Chromium
   * slows to about one a second once that window is minimized or covered.
   */
  const keepPace = (): void => {
    const window = deps.window()
    if (window !== null && !window.isDestroyed()) window.webContents.setBackgroundThrottling(held.size === 0)
  }

  const boundsNow = (window: BrowserWindow): WindowBounds => {
    const { x, y, width, height } = window.getNormalBounds()
    return { x, y, width, height }
  }

  /** Minimized, a window says it is neither maximized nor full screen: it comes back as it was. */
  const noteState = (one: Held): void => {
    const { window } = one
    if (window.isMinimized()) return
    one.state = window.isFullScreen() ? 'fullscreen' : window.isMaximized() ? 'maximized' : 'normal'
  }

  const tellMoved = (name: string, one: Held): void => {
    if (one.moved !== null) clearTimeout(one.moved)
    one.moved = null
    if (one.window.isDestroyed()) return
    noteState(one)
    deps.onMoved({ name, bounds: boundsNow(one.window), state: one.state })
  }

  const end = (name: string, one: Held): void => {
    if (one.leaving !== null) clearTimeout(one.leaving)
    if (one.window.isDestroyed()) return
    deps.onLeaving(name)
    one.window.destroy()
  }

  /** Where a window goes, clear of the top corner of any other when it asks for no place. */
  const placed = (asked: WindowBounds | null): WindowBounds => {
    const { all, home } = deps.screens()
    const at = onScreen(asked, all, home)
    if (asked !== null) return at
    const taken = [...held.values()].flatMap(({ window }) => (window.isDestroyed() ? [] : [window.getBounds()]))
    while (taken.some(({ x, y }) => x === at.x && y === at.y)) {
      at.x += CASCADE
      at.y += CASCADE
    }
    return at
  }

  /** The page that draws them is going, and nothing could draw them again. */
  const endAll = (): void => {
    given.clear()
    opening.clear()
    for (const [name, one] of [...held]) end(name, one)
  }

  const made = (window: BrowserWindow, name: string): void => {
    const place = opening.get(name)
    opening.delete(name)
    if (place === undefined) {
      window.destroy()
      return
    }
    const bounds = placed(place.bounds)
    const one: Held = { window, state: place.state, shown: false, leaving: null, moved: null }
    held.set(name, one)
    keepPace()

    // Put on a screen of another scale, a window can come out another size: it is asked again once it is there.
    window.setBounds(bounds)
    if (!isSame(window.getBounds(), bounds)) window.setBounds(bounds)

    const rests = (): void => {
      if (!one.shown || one.leaving !== null) return
      noteState(one)
      if (one.moved !== null) clearTimeout(one.moved)
      one.moved = setTimeout(() => tellMoved(name, one), MOVED_MS)
    }
    window.on('move', rests)
    window.on('resize', rests)
    window.on('maximize', rests)
    window.on('unmaximize', rests)
    window.on('enter-full-screen', rests)
    window.on('leave-full-screen', rests)

    window.on('close', (event) => {
      if (isQuitting) return
      event.preventDefault()
      if (one.leaving !== null) return
      if (one.moved !== null) tellMoved(name, one)
      one.leaving = setTimeout(() => end(name, one), TAKE_BACK_MS)
      deps.onClosing(name)
    })
    window.on('closed', () => {
      if (one.leaving !== null) clearTimeout(one.leaving)
      if (one.moved !== null) clearTimeout(one.moved)
      held.delete(name)
      keepPace()
      // Its panel is out in a window still, and is again at the next start.
      if (!isQuitting) deps.onClosed(name)
    })
    deps.onMade(window, name)
  }

  return {
    give(contentsId, place) {
      if (own(contentsId) === null || isQuitting) return null
      const name = `floti-panel-${randomUUID()}`
      given.set(name, placeOf(place))
      return name
    },

    windowOpen(contentsId, { url, frameName }) {
      if (own(contentsId) === null) return null
      const place = given.get(frameName)
      if (place === undefined) return null
      // Spent, whatever comes of it.
      given.delete(frameName)
      if (url !== 'about:blank') return null
      opening.set(frameName, place)
      return {
        action: 'allow',
        outlivesOpener: false,
        overrideBrowserWindowOptions: {
          ...deps.look(),
          ...placed(place.bounds),
          minWidth: LEAST.width,
          minHeight: LEAST.height,
          // It has a place of its own in the taskbar and behind Alt+Tab, so it names no parent.
          show: false
        }
      }
    },

    follow(window) {
      window.webContents.on('did-create-window', (child, { frameName }) => made(child, frameName))
      // Once the page has gone: one that is refused (`will-navigate`) leaves it, and its panels, where they are.
      window.webContents.on('did-navigate', endAll)
      window.webContents.on('render-process-gone', endAll)
    },

    show(name, quiet = false) {
      const one = name === null ? undefined : held.get(name)
      const window = name === null ? deps.window() : one?.window
      if (window == null || window.isDestroyed()) return
      if (window.isMinimized()) window.restore()
      if (quiet) window.showInactive()
      else window.show()
      if (name === null || one === undefined || one.shown) {
        if (!quiet) window.focus()
        return
      }
      one.shown = true
      if (one.state === 'maximized') window.maximize()
      if (one.state === 'fullscreen') window.setFullScreen(true)
      // Told once for where it opened, which may be where nobody asked for.
      if (one.moved === null) one.moved = setTimeout(() => tellMoved(name, one), MOVED_MS)
    },

    zoom(name) {
      const window = held.get(name)?.window
      if (window === undefined || window.isDestroyed()) return
      if (window.isFullScreen()) window.setFullScreen(false)
      else if (window.isMaximized()) window.unmaximize()
      else window.maximize()
    },

    close(name) {
      given.delete(name)
      const one = held.get(name)
      if (one !== undefined) end(name, one)
    },

    quit() {
      isQuitting = true
    },

    find(name) {
      const window = held.get(name)?.window
      return window === undefined || window.isDestroyed() ? null : window
    },

    nameOf(contents) {
      const window = deps.windowOf(contents)
      return [...held].find(([, one]) => one.window === window)?.[0] ?? null
    },

    has: (contentsId) =>
      [...held.values()].some(({ window }) => !window.isDestroyed() && window.webContents.id === contentsId),

    all: () => [...held.values()].flatMap(({ window }) => (window.isDestroyed() ? [] : [window]))
  }
}
