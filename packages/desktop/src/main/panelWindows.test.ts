import type { BrowserWindow, WebContents } from 'electron'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FakeBrowserWindow } from '../../test/browser-electron'
import type { PanelWindowPlace, WindowBounds } from '../shared/panelWindows'
import { CASCADE, createPanelWindows, MOVED_MS, onScreen, TAKE_BACK_MS, type PanelWindows } from './panelWindows'

const LEFT: WindowBounds = { x: -1920, y: 200, width: 1920, height: 1040 }
const MAIN: WindowBounds = { x: 0, y: 0, width: 2560, height: 1400 }
const PLACE: PanelWindowPlace = { bounds: { x: -1800, y: 300, width: 800, height: 600 }, state: 'normal' }

/** A window with a place on the screens, as Electron's has. */
class PlacedWindow extends FakeBrowserWindow {
  bounds: WindowBounds = { x: 0, y: 0, width: 1, height: 1 }
  /** What it comes out as the first time it is put somewhere, on a screen of another scale. */
  first: WindowBounds | null = null
  visible = false
  maximized = false
  setBounds(bounds: WindowBounds): void {
    this.bounds = this.first ?? bounds
    this.first = null
  }
  getBounds = (): WindowBounds => this.bounds
  getNormalBounds = (): WindowBounds => this.bounds
  full = false
  minimized = false
  /** How it came on screen, in order. */
  came: string[] = []
  show(): void {
    this.visible = true
    this.came.push('show')
  }
  showInactive(): void {
    this.visible = true
    this.came.push('quiet')
  }
  override focus(): void {
    this.came.push('focus')
  }
  isMinimized = (): boolean => this.minimized
  restore(): void {
    this.minimized = false
  }
  maximize(): void {
    this.maximized = true
  }
  unmaximize(): void {
    this.maximized = false
  }
  override isFullScreen = (): boolean => this.full
  override setFullScreen(on: boolean): void {
    this.full = on
  }
  isMaximized = (): boolean => this.maximized
  /** Its close button. True when it was held. */
  pressClose(): boolean {
    let isHeld = false
    this.emit('close', { preventDefault: () => (isHeld = true) })
    if (!isHeld) this.destroy()
    return isHeld
  }
}

let main: PlacedWindow
let children: PlacedWindow[]
let windows: PanelWindows
let told: string[]
let throttled: boolean[]

beforeEach(() => {
  vi.useFakeTimers()
  main = new PlacedWindow()
  children = []
  told = []
  throttled = []
  Object.assign(main.webContents, { setBackgroundThrottling: (on: boolean) => throttled.push(on) })
  windows = createPanelWindows({
    window: () => main as unknown as BrowserWindow,
    look: () => ({ backgroundColor: '#101010' }),
    screens: () => ({ all: [LEFT, MAIN], home: MAIN }),
    windowOf: (contents) => ([main, ...children].find((each) => (each.webContents as unknown) === contents) ?? null) as unknown as BrowserWindow | null,
    onMade: () => undefined,
    onLeaving: () => told.push('leaving'),
    onClosing: () => told.push('closing'),
    onClosed: () => told.push('closed'),
    onMoved: ({ bounds, state }) => told.push(`${state} at ${String(bounds.x)}`)
  })
  windows.follow(main as unknown as BrowserWindow)
})
afterEach(() => vi.useRealTimers())

const own = (): number => main.webContents.id
const named = (place = PLACE): string => windows.give(own(), place)!
const asks = (frameName: string, { url = 'about:blank', from = own() } = {}) => windows.windowOpen(from, { url, frameName })

/** What Electron does: asks the guard, then makes the window. */
function opened(place = PLACE, child = new PlacedWindow()): { name: string; child: PlacedWindow } {
  children.push(child)
  const name = named(place)
  expect(asks(name)?.action).toBe('allow')
  main.webContents.emit('did-create-window', child, { frameName: name })
  return { name, child }
}

describe('which windows may be opened', () => {
  it('opens about:blank by a name it gave, hidden, going with Floti’s window', () => {
    expect(asks(named())).toMatchObject({
      action: 'allow',
      outlivesOpener: false,
      overrideBrowserWindowOptions: { ...PLACE.bounds, show: false, backgroundColor: '#101010' }
    })
  })

  it('refuses a name it did not give', () => {
    named()
    for (const name of ['', '_blank', 'floti-panel-1']) expect(asks(name)).toBeNull()
  })

  it('refuses a name used twice, while its window is open and after', () => {
    const { name } = opened()
    expect(asks(name)).toBeNull()
    windows.close(name)
    expect(asks(name)).toBeNull()
  })

  it('refuses another address, and the name is spent', () => {
    for (const url of ['https://example.com/', 'file:///C:/page.html', '', 'about:blank#x', 'javascript:1']) {
      const name = named()
      expect(asks(name, { url })).toBeNull()
      expect(asks(name)).toBeNull()
    }
  })

  it('gives another page no name, and refuses it one it got hold of', () => {
    const { child } = opened()
    for (const page of [own() + 1000, child.webContents.id]) {
      expect(windows.give(page, PLACE)).toBeNull()
      expect(asks(named(), { from: page })).toBeNull()
    }
  })

  it('forgets the names it gave a page that went', () => {
    const name = named()
    main.webContents.emit('did-navigate')
    expect(asks(name)).toBeNull()
  })

  it('ends a window it gave no name for', () => {
    const child = new PlacedWindow()
    main.webContents.emit('did-create-window', child, { frameName: 'other' })
    expect(child.isDestroyed()).toBe(true)
    expect(windows.all()).toEqual([])
  })
})

describe('where a window goes', () => {
  it.each<[string, WindowBounds | null, WindowBounds]>([
    ['where it was', PLACE.bounds, PLACE.bounds!],
    ['to the middle of Floti’s screen, unasked', null, { x: 830, y: 380, width: 900, height: 640 }],
    ['to the middle, from a screen that is gone', { x: 5000, y: 0, width: 800, height: 600 }, { x: 880, y: 400, width: 800, height: 600 }],
    ['down onto a screen its strip is partly over the top of', { x: -1500, y: 176, width: 800, height: 600 }, { x: -1500, y: 200, width: 800, height: 600 }],
    ['to the middle, with its strip off every screen', { x: 10, y: -40, width: 800, height: 600 }, { x: 880, y: 400, width: 800, height: 600 }],
    ['no larger than the screen it is put on', { x: 9000, y: 0, width: 5000, height: 4000 }, { x: 0, y: 0, width: 2560, height: 1400 }],
    ['no smaller than a panel can be read', { x: 10, y: 10, width: 5, height: 5 }, { x: 10, y: 10, width: 320, height: 240 }]
  ])('%s', (_, asked, goes) => {
    expect(onScreen(asked, [LEFT, MAIN], MAIN)).toEqual(goes)
  })

  it('asks again for the size a window did not come out with', () => {
    const child = new PlacedWindow()
    child.first = { x: -1800, y: 300, width: 533, height: 400 }
    opened(PLACE, child)
    expect(child.bounds).toEqual(PLACE.bounds)
  })

  it('sets one with no place off from another that stands there', () => {
    const [first, second] = [1, 2].map(() => opened({ bounds: null, state: 'normal' }).child.bounds)
    expect([second!.x - first!.x, second!.y - first!.y]).toEqual([CASCADE, CASCADE])
  })

  it('takes no place that is not one', () => {
    const bounds = { x: 'left', y: 0, width: Infinity, height: 10 } as unknown as WindowBounds
    expect(asks(named({ bounds, state: 'normal' }))).toMatchObject({ overrideBrowserWindowOptions: { x: 830, width: 900 } })
  })
})

it('comes on screen only once it is drawn, as large as it was', () => {
  const { name, child } = opened({ ...PLACE, state: 'maximized' })
  expect([child.visible, child.maximized]).toEqual([false, false])
  windows.show(name)
  expect([child.visible, child.maximized]).toEqual([true, true])
})

it('comes to the front when it is shown again, as Floti’s does, and quietly without the keyboard', () => {
  const { name, child } = opened()
  windows.show(name, true)
  expect(child.came).toEqual(['quiet'])
  child.minimized = true
  windows.show(name)
  expect([child.came.at(-1), child.minimized]).toEqual(['focus', false])
  windows.show(null)
  expect(main.came).toEqual(['show', 'focus'])
})

it('is told as maximized still when it is minimized', () => {
  vi.useFakeTimers()
  const { name, child } = opened({ ...PLACE, state: 'maximized' })
  windows.show(name)
  child.minimized = true
  child.maximized = false
  child.emit('move')
  vi.advanceTimersByTime(MOVED_MS)
  expect(told.at(-1)).toBe('maximized at -1800')
})

it('fills the screen, and gets its size back', () => {
  const { name, child } = opened()
  windows.zoom(name)
  expect(child.maximized).toBe(true)
  windows.zoom(name)
  expect(child.maximized).toBe(false)
  child.full = true
  windows.zoom(name)
  expect([child.full, child.maximized]).toEqual([false, false])
})

it('says which window web contents are in, and none for Floti’s', () => {
  const { name, child } = opened()
  expect(windows.nameOf(child.webContents as unknown as WebContents)).toBe(name)
  expect(windows.nameOf(main.webContents as unknown as WebContents)).toBeNull()
})

it('says once where a window opened, and where it came to rest', () => {
  const { name, child } = opened()
  child.emit('move')
  vi.advanceTimersByTime(MOVED_MS)
  expect(told).toEqual([])
  windows.show(name)
  vi.advanceTimersByTime(MOVED_MS)
  expect(told.splice(0)).toEqual(['normal at -1800'])
  child.bounds = { ...PLACE.bounds!, x: -1700 }
  child.emit('move')
  child.emit('resize')
  vi.advanceTimersByTime(MOVED_MS)
  expect(told).toEqual(['normal at -1700'])
})

it('keeps Floti’s window at full pace while a panel window is open', () => {
  const [one, two] = [opened(), opened()]
  windows.close(one.name)
  expect(throttled.at(-1)).toBe(false)
  windows.close(two.name)
  expect(throttled.at(-1)).toBe(true)
})

describe('closing one', () => {
  it('holds it until its panel is out, and takes its web pages back first', () => {
    const { name, child } = opened()
    expect(child.pressClose()).toBe(true)
    expect(child.pressClose()).toBe(true)
    expect(told).toEqual(['closing'])
    windows.close(name)
    expect(child.isDestroyed()).toBe(true)
    expect(told).toEqual(['closing', 'leaving', 'closed'])
    vi.advanceTimersByTime(TAKE_BACK_MS)
    expect(told).toHaveLength(3)
    expect(windows.find(name)).toBeNull()
  })

  it('ends it unanswered after a while', () => {
    const { child } = opened()
    child.pressClose()
    vi.advanceTimersByTime(TAKE_BACK_MS - 1)
    expect(child.isDestroyed()).toBe(false)
    vi.advanceTimersByTime(1)
    expect(child.isDestroyed()).toBe(true)
  })

  it('holds nothing while the app quits, and says no panel came back', () => {
    const { child } = opened()
    windows.quit()
    expect(child.pressClose()).toBe(false)
    expect(told).toEqual([])
    expect(windows.give(own(), PLACE)).toBeNull()
  })

  it.each(['did-navigate', 'render-process-gone'])('ends every one with the page that draws them: %s', (gone) => {
    const { child } = opened()
    main.webContents.emit(gone)
    expect(child.isDestroyed()).toBe(true)
  })

  it('leaves them where they are while a navigation may still be refused', () => {
    const { child } = opened()
    main.webContents.emit('did-start-navigation', { isMainFrame: true, isSameDocument: false })
    expect(child.isDestroyed()).toBe(false)
  })
})
