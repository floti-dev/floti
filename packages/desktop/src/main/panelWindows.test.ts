import type { BrowserWindow } from 'electron'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FakeBrowserWindow } from '../../test/browser-electron'
import type { PanelWindowPlace, WindowBounds } from '../shared/panelWindows'
import { createPanelWindows, MOVED_MS, onScreen, TAKE_BACK_MS, type PanelWindows } from './panelWindows'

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
  show(): void {
    this.visible = true
  }
  maximize(): void {
    this.maximized = true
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
let windows: PanelWindows
let told: string[]
let throttled: boolean[]

beforeEach(() => {
  vi.useFakeTimers()
  main = new PlacedWindow()
  told = []
  throttled = []
  Object.assign(main.webContents, { setBackgroundThrottling: (on: boolean) => throttled.push(on) })
  windows = createPanelWindows({
    window: () => main as unknown as BrowserWindow,
    look: () => ({ backgroundColor: '#101010' }),
    screens: () => ({ all: [LEFT, MAIN], home: MAIN }),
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
    ['to the middle, with its top edge over the screen’s', { x: 10, y: -30, width: 800, height: 600 }, { x: 880, y: 400, width: 800, height: 600 }],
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

it('says once where a window came to rest', () => {
  const { name, child } = opened()
  child.emit('move')
  vi.advanceTimersByTime(MOVED_MS)
  expect(told).toEqual([])
  windows.show(name)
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

  it('holds nothing while the app quits', () => {
    const { child } = opened()
    windows.quit()
    expect(child.pressClose()).toBe(false)
    expect(told).toEqual(['closed'])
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
